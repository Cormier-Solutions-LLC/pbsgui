//! Explicit VDI streaming. Native staging remains the default; neither path falls back.
use super::{
    plan::{self, PlanKind},
    probe,
};
use anyhow::{ensure, Context};
use pbs_client::{BackupStats, CryptConfig};
use pbsgui_ipc::{Reply, SqlBackupMethod, SqlBackupType};
use std::io::Read;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

struct VerifiedReader {
    source: Box<dyn Read + Send>,
    verdict: std::sync::mpsc::Receiver<bool>,
    finished: bool,
}
impl Read for VerifiedReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        if self.finished {
            return Ok(0);
        }
        let count = self.source.read(out)?;
        if count == 0 {
            if !self.verdict.recv().unwrap_or(false) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "VDI BACKUP or exact history metadata failed; refusing a partial backup",
                ));
            }
            self.finished = true;
        }
        Ok(count)
    }
}
fn statement(
    database: &str,
    operation: &str,
    kind: SqlBackupType,
    copy: bool,
) -> anyhow::Result<String> {
    uuid::Uuid::parse_str(operation).context("Invalid VDI operation ID")?;
    ensure!(!database.is_empty(), "Select a database");
    let db = database.replace(']', "]]");
    let action = match kind {
        SqlBackupType::Full => format!("DATABASE [{db}]"),
        SqlBackupType::Log => format!("LOG [{db}]"),
        _ => anyhow::bail!("VDI differential backups are not supported"),
    };
    Ok(format!("BACKUP {action} TO VIRTUAL_DEVICE = 'pbsgui-{operation}' WITH NAME = N'pbsgui-{operation}', STATS = {}{}",crate::logging::capture().sql_stats_percent,if copy&&kind==SqlBackupType::Full{", COPY_ONLY"}else{""}))
}

async fn finish_streams<A, B, T>(
    producer: A,
    destination: B,
    cancel: &CancellationToken,
) -> anyhow::Result<T>
where
    A: std::future::Future<Output = anyhow::Result<()>>,
    B: std::future::Future<Output = anyhow::Result<T>>,
{
    match tokio::try_join!(producer, destination) {
        Ok(((), value)) => Ok(value),
        Err(error) => {
            cancel.cancel();
            Err(error)
        }
    }
}
async fn metadata(
    client: &mut probe::SqlClient,
    database: &str,
    operation: &str,
    kind: SqlBackupType,
) -> anyhow::Result<Vec<u8>> {
    let db = database.replace('\'', "''");
    let name = format!("pbsgui-{operation}");
    let query=format!("SELECT CONVERT(varchar(40),first_lsn) AS first_lsn, CONVERT(varchar(40),last_lsn) AS last_lsn, CONVERT(varchar(40),database_backup_lsn) AS db_lsn, [type] AS kind, DATEDIFF_BIG(SECOND,'1970-01-01',backup_finish_date)-(DATEDIFF(MINUTE,GETUTCDATE(),GETDATE())*60) AS finished, CONVERT(varchar(36),last_recovery_fork_guid) AS fork_guid, CONVERT(varchar(36),family_guid) AS family_guid FROM msdb.dbo.backupset WHERE database_name=N'{db}' AND name=N'{name}' AND backup_finish_date IS NOT NULL");
    let rows = client
        .simple_query(query)
        .await?
        .into_first_result()
        .await?;
    ensure!(
        rows.len() == 1,
        "VDI history must identify exactly one completed operation"
    );
    let row = &rows[0];
    ensure!(
        row.get::<&str, _>("kind") == Some(if kind == SqlBackupType::Log { "L" } else { "D" }),
        "VDI history backup type does not match the operation"
    );
    let mut meta = super::backupmeta::SqlBackupMeta {
        kind: if kind == SqlBackupType::Log {
            "log"
        } else {
            "full"
        }
        .into(),
        backup_time: row
            .get::<i64, _>("finished")
            .context("VDI finish time missing")?,
        first_lsn: row.get::<&str, _>("first_lsn").unwrap_or_default().into(),
        last_lsn: row.get::<&str, _>("last_lsn").unwrap_or_default().into(),
        database_backup_lsn: row.get::<&str, _>("db_lsn").unwrap_or_default().into(),
        recovery_fork_guid: row.get::<&str, _>("fork_guid").unwrap_or_default().into(),
        family_guid: row.get::<&str, _>("family_guid").unwrap_or_default().into(),
        files: Vec::new(),
    };
    ensure!(
        !meta.first_lsn.is_empty() && !meta.last_lsn.is_empty(),
        "VDI history LSNs are missing"
    );
    let rows=client.simple_query(format!("SELECT name,physical_name,type_desc FROM sys.master_files WHERE database_id=DB_ID(N'{db}')")).await?.into_first_result().await?;
    meta.files = rows
        .into_iter()
        .map(|r| super::backupmeta::SqlBackupFile {
            logical: r.get::<&str, _>("name").unwrap_or_default().into(),
            physical: r.get::<&str, _>("physical_name").unwrap_or_default().into(),
            is_log: r.get::<&str, _>("type_desc") == Some("LOG"),
        })
        .collect();
    Ok(serde_json::to_vec(&meta)?)
}
async fn device(
    connection: &pbsgui_ipc::SqlConnection,
    operation: &str,
    cancel: &CancellationToken,
) -> anyhow::Result<Box<dyn Read + Send>> {
    let name = format!("pbsgui-{operation}");
    let instance = super::vdi::instance_of(&connection.server).map(str::to_owned);
    if let Some(agent) = &connection.relay_agent {
        return Ok(Box::new(
            crate::relay::server::global()
                .context("Start the configured SQL-host service controller")?
                .backup_stream(agent, instance, &name)
                .await?,
        ));
    }
    let (tx, rx) = tokio::sync::mpsc::channel(16);
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let token = cancel.clone();
    tokio::task::spawn_blocking(move || {
        use crate::relay::agent::DeviceRunner;
        let result = crate::relay::agent::VdiDeviceRunner.run_backup(
            instance.as_deref(),
            &name,
            ready_tx,
            tx,
            &token,
        );
        let _ = done_tx.send(result.is_ok());
    });
    tokio::time::timeout(std::time::Duration::from_secs(30), ready_rx)
        .await
        .context("VDI device startup timed out")?
        .context("VDI device stopped before startup")??;
    Ok(Box::new(crate::relay::server::RelayRead::from_device(
        rx, done_rx,
    )))
}
type Outcome = (String, Option<BackupStats>, bool);
async fn attempt_with_fallback<V, F, S>(
    vdi: V,
    staging: F,
    enabled: bool,
    cancel: &CancellationToken,
) -> anyhow::Result<Outcome>
where
    V: std::future::Future<Output = anyhow::Result<Outcome>>,
    F: FnOnce(String) -> S,
    S: std::future::Future<Output = anyhow::Result<Outcome>>,
{
    match vdi.await {
        Ok(result) => Ok(result),
        Err(error) if enabled && !cancel.is_cancelled() && !crate::jobpause::is_paused(&error) => {
            let (message, stats, _) = staging(format!("{error:#}")).await?;
            ensure!(
                stats.is_some(),
                "SQL staging fallback produced no backup: {message}"
            );
            Ok((
                format!("VDI failed; SQL staging fallback: {message}"),
                stats,
                true,
            ))
        }
        Err(error) => Err(error),
    }
}
#[allow(clippy::too_many_arguments)]
pub async fn backup_job(
    connection_id: &str,
    databases: &[String],
    plan: PlanKind,
    run: crate::backup::SqlRun,
    server: Option<&str>,
    backup_id: &str,
    job: &str,
    folder: Option<&str>,
    crypt: Option<CryptConfig>,
    compress: bool,
    events: &Sender<Reply>,
    cancel: &CancellationToken,
) -> anyhow::Result<Outcome> {
    let first = backup_attempt(
        connection_id,
        databases,
        plan,
        run,
        server,
        backup_id,
        job,
        folder,
        crypt.clone(),
        compress,
        events,
        cancel,
    )
    .await;
    let connection = crate::connstore::sql_connections()
        .get(connection_id)
        .context("Saved SQL connection not found")?;
    let Err(error) = first else { return first };
    if !connection.recovery_policy.retry_full_after_failure
        || cancel.is_cancelled()
        || crate::jobpause::is_paused(&error)
        || crate::jobpause::pauses().requested(job)?
    {
        return Err(error);
    }
    // A completed staged operation belongs to its existing resume path. Never replace it with VDI.
    if super::native::pending()?.iter().any(|p| {
        p["connection_id"] == connection_id && databases.iter().any(|d| p["database"] == *d)
    }) {
        return Err(error);
    }
    let password = crate::secrets::get(&crate::connstore::sql_secret_key(connection_id))?;
    let verify=async{let mut client=probe::connect(&connection.server,connection.port,&connection.auth,password.as_deref(),connection.trust_server_certificate.as_ref()).await?;
      for database in databases {let query=format!("SELECT COUNT_BIG(*) AS active FROM sys.dm_exec_requests WHERE command LIKE 'BACKUP%' AND database_id=DB_ID({})",super::provision::literal(database));for _ in 0..2{let row=client.simple_query(&query).await?.into_row().await?.context("Cannot verify SQL backup activity")?;ensure!(row.get::<i64,_>("active")==Some(0),"SQL BACKUP is still active; fresh full retry is blocked");}}
      Ok::<_,anyhow::Error>(())}.await.map_err(|e|super::provision::redact(e,password.as_deref()));
    verify.with_context(|| format!("Original backup failed: {error:#}. Cannot safely retry"))?;
    let _=events.send(Reply::Log{line:format!("Warning: backup attempt failed: {error:#}. Prior SQL activity was confirmed stopped; retrying once with a fresh full backup.")}).await;
    crate::jobpause::pauses().note_warning(job)?;
    crate::joblog::logs().recovery_full(job);
    let (message, stats, _) = backup_attempt(
        connection_id,
        databases,
        plan,
        crate::backup::SqlRun::Full,
        server,
        backup_id,
        job,
        folder,
        crypt,
        compress,
        events,
        cancel,
    )
    .await?;
    Ok((
        format!("Fresh full recovery after failure: {message}"),
        stats,
        true,
    ))
}
fn retained_database(pending: &[serde_json::Value], connection: &str, database: &str) -> bool {
    pending
        .iter()
        .any(|p| p["connection_id"] == connection && p["database"] == database)
}
#[allow(clippy::too_many_arguments)]
async fn backup_attempt(
    connection_id: &str,
    databases: &[String],
    plan: PlanKind,
    run: crate::backup::SqlRun,
    server: Option<&str>,
    backup_id: &str,
    job: &str,
    folder: Option<&str>,
    crypt: Option<CryptConfig>,
    compress: bool,
    events: &Sender<Reply>,
    cancel: &CancellationToken,
) -> anyhow::Result<Outcome> {
    ensure!(!databases.is_empty(), "Select backup databases");
    let c = crate::connstore::sql_connections()
        .get(connection_id)
        .context("Saved SQL connection not found")?;
    let retained = super::native::pending()?;
    if !c.fallback_to_staging {
        ensure!(!databases.iter().any(|d|retained_database(&retained,connection_id,d)),"A retained staging operation must be resumed or reconciled before starting VDI; review SQL staging recovery for this connection");
        return vdi_job(
            connection_id,
            databases,
            plan,
            run,
            server,
            backup_id,
            job,
            folder,
            crypt,
            compress,
            events,
            cancel,
        )
        .await;
    }
    ensure!(
        c.staging.as_ref().is_some_and(|s| !s.sql_path.is_empty()
            && !s.read_path.is_empty()
            && databases.iter().all(|db| s.databases.contains(db))),
        "Configure SQL staging and approve every backup database before enabling fallback"
    );
    let mut total = BackupStats::default();
    let mut completed = 0;
    let mut warning = false;
    let mut failures = Vec::new();
    let mut messages = Vec::new();
    for database in databases {
        ensure!(!cancel.is_cancelled(), "Cancelled");
        let selected = vec![database.clone()];
        let fallback_databases = &selected;
        let fallback_crypt = crypt.clone();
        let result = if retained_database(&retained, connection_id, database) {
            let _=events.send(Reply::Log{line:format!("[{database}]: resuming retained SQL staging before considering a new backup")}).await;
            super::native::backup_job(
                connection_id,
                &selected,
                plan,
                run,
                server,
                backup_id,
                job,
                folder,
                crypt.clone(),
                compress,
                events,
                cancel,
            )
            .await
        } else {
            attempt_with_fallback(vdi_job(connection_id,&selected,plan,run,server,backup_id,job,folder,crypt.clone(),compress,events,cancel),|reason|async move {
            let _=events.send(Reply::Log{line:format!("[{database}]: VDI failed ({reason}); retrying with configured SQL staging")}).await;
            let fallback_run=if matches!(run,crate::backup::SqlRun::Log){let _=events.send(Reply::Log{line:format!("[{database}]: taking a new full through SQL staging after the failed VDI log stream")}).await;crate::backup::SqlRun::Full}else{run};
            let result=super::native::backup_job(connection_id,fallback_databases,plan,fallback_run,server,backup_id,job,folder,fallback_crypt,compress,events,cancel).await?;
            if matches!(fallback_run,crate::backup::SqlRun::Full)&&result.1.is_some(){crate::sqlsched::record_full(job,crate::config::unix_now());}Ok(result)
        },true,cancel).await
        };
        match result {
            Ok((message, stats, warn)) => {
                if warn {
                    crate::jobpause::pauses().note_warning(job)?;
                }
                messages.push(message);
                warning |= warn;
                if let Some(s) = stats {
                    completed += 1;
                    total.bytes += s.bytes;
                    total.chunks += s.chunks;
                    total.uploaded += s.uploaded;
                    total.reused += s.reused;
                    total.uploaded_bytes += s.uploaded_bytes;
                    total.stored_bytes += s.stored_bytes;
                }
            }
            Err(e) => {
                if crate::jobpause::is_paused(&e) {
                    return Err(e);
                }
                let message = format!("ERROR [{database}]: {e:#}");
                let _ = events
                    .send(Reply::Log {
                        line: message.clone(),
                    })
                    .await;
                failures.push(message);
            }
        }
    }
    ensure!(
        failures.is_empty(),
        "Created/uploaded {completed} backup(s); remaining databases need attention: {}",
        failures.join("; ")
    );
    Ok((
        messages.join("; "),
        if completed > 0 { Some(total) } else { None },
        warning,
    ))
}
#[allow(clippy::too_many_arguments)]
async fn vdi_job(
    connection_id: &str,
    databases: &[String],
    plan: PlanKind,
    run: crate::backup::SqlRun,
    server: Option<&str>,
    backup_id: &str,
    job: &str,
    folder: Option<&str>,
    crypt: Option<CryptConfig>,
    compress: bool,
    events: &Sender<Reply>,
    cancel: &CancellationToken,
) -> anyhow::Result<(String, Option<BackupStats>, bool)> {
    let connection = crate::connstore::sql_connections()
        .get(connection_id)
        .context("Saved SQL connection not found")?;
    ensure!(
        connection.backup_method == SqlBackupMethod::Vdi,
        "VDI requires an explicitly selected connection method"
    );
    ensure!(!databases.is_empty(), "Select backup databases");
    let password = crate::secrets::get(&crate::connstore::sql_secret_key(connection_id))?;
    let mut client = probe::connect(
        &connection.server,
        connection.port,
        &connection.auth,
        password.as_deref(),
        connection.trust_server_certificate.as_ref(),
    )
    .await?;
    let row=client.simple_query("SELECT CAST(IS_SRVROLEMEMBER('sysadmin') AS int) AS allowed, CONVERT(nvarchar(256),SERVERPROPERTY('MachineName')) AS machine").await?.into_row().await?.context("Cannot verify VDI identity")?;
    ensure!(row.get::<i32,_>("allowed")==Some(1),"VDI streaming requires an existing SQL sysadmin identity. Use SQL staging for scoped backup permissions; PBSGui never grants sysadmin.");
    if let Some(agent) = &connection.relay_agent {
        let host = crate::relay::server::global()
            .context("SQL-host service controller is unavailable")?
            .agents()
            .into_iter()
            .find(|a| a.name == *agent)
            .context("Selected SQL-host service is offline")?
            .host;
        ensure!(
            super::provision::same_server(row.get::<&str, _>("machine").unwrap_or_default(), &host),
            "The selected SQL-host service must run on the SQL machine"
        );
    } else {
        let machine = row.get::<&str, _>("machine").unwrap_or_default();
        let local = std::env::var("COMPUTERNAME").unwrap_or_default();
        ensure!(!local.is_empty()&&super::provision::same_server(machine,&local),"VDI requires PBSGui or a selected SQL-host service on the SQL machine. Use SQL UNC staging for agent-free remote SQL.");
    }
    let mut total = BackupStats::default();
    let mut completed = 0;
    let mut skipped = Vec::new();
    let mut failures = Vec::new();
    for database in databases {
        ensure!(!cancel.is_cancelled(), "Cancelled");
        let result = crate::jobpause::pauses().database(job,database,async {
            let mut client = probe::connect(
                &connection.server,
                connection.port,
                &connection.auth,
                password.as_deref(),
                connection.trust_server_certificate.as_ref(),
            )
            .await?;
            let state = probe::db_state(&mut client, database).await?;
            let run = if super::native::recovery_requires_full(connection_id, database)? {
                let _ = events.send(Reply::Log { line: format!("[{database}]: interrupted-operation recovery requires a fresh full backup before more log backups") }).await;
                crate::backup::SqlRun::Full
            } else { run };
            let (kind, copy) = if folder.is_some() {
                (SqlBackupType::Full, true)
            } else {
                match plan::decide(plan, run, &state, crate::sqlsched::last_full(job).is_some()) {
                    plan::Action::Skip(_reason) => return Ok::<_, anyhow::Error>(None),
                    plan::Action::Backup {
                        kind, copy_only, ..
                    } => (kind, copy_only),
                }
            };
            let operation = uuid::Uuid::new_v4().to_string();
            let snapshot_time=crate::config::unix_now();
            let committed_metadata=std::sync::Mutex::new(None::<serde_json::Value>);
            let output_file=folder.map(|root|std::path::Path::new(root).join(format!("{}-{snapshot_time}-{operation}.bak",crate::backup::sanitize(database))));
            let token = cancel.child_token();
            let _abort = token.clone().drop_guard();
            let source = device(&connection, &operation, &token).await?;
            let (verdict_tx, verdict_rx) = std::sync::mpsc::channel();
            let reader = VerifiedReader {
                source,
                verdict: verdict_rx,
                finished: false,
            };
            let (meta_tx, meta_rx) = tokio::sync::oneshot::channel();
            crate::backup::report_sql_phase(events,job,database,"backup",format!("SQL VDI backup and upload of [{database}] on {} (operation {operation})",connection.server)).await;
            let sql = statement(database, &operation, kind, copy)?;
            let timeout = super::settings::timeout(connection.backup_timeout_seconds)?;
            let monitor=super::progress::Monitor::new(job,database,events);
            client.set_info_handler(monitor.handler());
            let backup = async {
                let verdict_tx = verdict_tx;
                let result=monitor.during(async {client.simple_query_with_timeout(sql, timeout).await.map(|_|())}).await;
                client.clear_info_handler();result?;
                crate::backup::report_sql_phase(events,job,database,"verify",format!("Verifying VDI completion metadata for [{database}]")).await;
                let meta = metadata(&mut client, database, &operation, kind).await?;
                *committed_metadata.lock().unwrap()=Some(serde_json::from_slice(&meta)?);
                if meta_tx
                    .send((super::backupmeta::META_BLOB_NAME.to_owned(), meta))
                    .is_err()
                {
                    anyhow::bail!("VDI destination stopped before metadata commit");
                }
                crate::backup::report_sql_phase(events,job,database,"commit",format!("Committing VDI destination for [{database}]")).await;
                let _ = verdict_tx.send(true);
                Ok::<_, anyhow::Error>(())
            };
            let upload = async {
                if let Some(folder) = folder {
                    let root = std::path::Path::new(folder);
                    ensure!(root.is_absolute(), "Choose an absolute output folder");
                    std::fs::create_dir_all(root)?;
                    let final_path=output_file.clone().context("Folder destination missing")?;
                    let partial = final_path.with_extension("bak.partial");
                    let saved = final_path.clone();
                    let task = tokio::task::spawn_blocking(move || {
                        let mut input = reader;
                        let mut output = std::fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(&partial)?;
                        let bytes = std::io::copy(&mut input, &mut output)?;
                        output.sync_all()?;
                        drop(output);
                        std::fs::rename(partial, final_path)?;
                        Ok::<_, anyhow::Error>(bytes)
                    });
                    let bytes = task.await??;
                    let (_, meta) = meta_rx.await.context("VDI metadata missing")?;
                    crate::signed::write_atomic(&saved.with_extension("bak.meta.json"), &meta)?;
                    Ok(BackupStats {bytes,stored_bytes:bytes,uploaded_bytes:bytes,..Default::default()})
                } else {
                    let (group, archive) =
                        crate::backup::sql_group_and_archive(backup_id, database, kind);
                    let params = crate::backup::pbs_session_params(
                        server.context("PBS destination missing")?,
                        &group,
                        "host",
                        snapshot_time,
                    )?;
                    Ok(pbs_client::backup_dynamic_reader(
                        &params,
                        &archive,
                        true,
                        compress,
                        reader,
                        0,
                        Some(meta_rx),
                        crypt.clone(),
                        crate::backup::progress_reporter(events.clone(), job.to_owned()),
                    )
                    .await?)
                }
            };
            let stats = finish_streams(backup, upload, &token).await?;
            if kind == SqlBackupType::Full {
                if let Some(meta)=committed_metadata.into_inner().unwrap(){super::native::maintenance::after_vdi_full(&connection,database,job,&operation,snapshot_time,server,backup_id,output_file.map(|p|p.display().to_string()),meta,stats.bytes)?;}
                super::native::recovery_full_committed(connection_id, database)?;
                crate::sqlsched::record_full(job, crate::config::unix_now());
            }
            Ok(Some(stats))
        }).await;
        match result {
            Ok(Some(s)) => {
                completed += 1;
                total.bytes += s.bytes;
                total.chunks += s.chunks;
                total.uploaded += s.uploaded;
                total.reused += s.reused;
                total.uploaded_bytes += s.uploaded_bytes;
                total.stored_bytes += s.stored_bytes;
            }
            Ok(None) => skipped.push(database.clone()),
            Err(e) => {
                if crate::jobpause::is_paused(&e) {
                    return Err(e);
                }
                let message = format!("ERROR [{database}]: {e:#}");
                let _ = events
                    .send(Reply::Log {
                        line: message.clone(),
                    })
                    .await;
                failures.push(message);
            }
        }
    }
    ensure!(
        failures.is_empty(),
        "Created/uploaded {completed} VDI backup(s); remaining databases need attention: {}",
        failures.join("; ")
    );
    Ok((format!("Created/uploaded {completed} VDI backup(s); skipped {} database(s) according to the backup plan",skipped.len()),if completed>0{Some(total)}else{None},false))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retained_staging_takes_precedence_only_for_the_exact_connection_and_database() {
        let pending =
            vec![serde_json::json!({"connection_id":"sql","database":"db","completed":true})];
        assert!(retained_database(&pending, "sql", "db"));
        assert!(!retained_database(&pending, "other", "db"));
        assert!(!retained_database(&pending, "sql", "other"));
    }
    #[tokio::test]
    async fn either_transfer_failure_drops_the_waiting_peer_and_aborts_only_the_operation() {
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        };
        struct Dropped(Arc<AtomicBool>);
        impl Drop for Dropped {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let job = CancellationToken::new();
        let operation = job.child_token();
        let dropped = Arc::new(AtomicBool::new(false));
        let guard = Dropped(dropped.clone());
        let destination = async move {
            let _guard = guard;
            std::future::pending::<anyhow::Result<u64>>().await
        };
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            finish_streams(
                async { anyhow::bail!("SQL rejected BACKUP before attaching") },
                destination,
                &operation,
            ),
        )
        .await
        .unwrap();
        assert!(result.is_err());
        assert!(dropped.load(Ordering::SeqCst));
        assert!(operation.is_cancelled());
        assert!(
            !job.is_cancelled(),
            "The job must remain eligible for staging fallback"
        );
        let operation = job.child_token();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            finish_streams(
                std::future::pending::<anyhow::Result<()>>(),
                async { Err::<u64, _>(anyhow::anyhow!("destination rejected upload")) },
                &operation,
            ),
        )
        .await
        .unwrap();
        assert!(result.is_err());
        assert!(operation.is_cancelled());
    }
    #[tokio::test]
    async fn fallback_runs_only_after_failure_and_never_after_cancel_or_success() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        let calls = Arc::new(AtomicUsize::new(0));
        let token = CancellationToken::new();
        for (failed, enabled, cancelled, expected) in [
            (false, true, false, 0),
            (true, false, false, 0),
            (true, true, true, 0),
            (true, true, false, 1),
        ] {
            let token = token.child_token();
            if cancelled {
                token.cancel();
            }
            let count = calls.clone();
            let before = calls.load(Ordering::SeqCst);
            let result = attempt_with_fallback(
                async {
                    if failed {
                        anyhow::bail!("fixture VDI failure");
                    }
                    Ok(("VDI completed".into(), Some(BackupStats::default()), false))
                },
                move |_| async move {
                    count.fetch_add(1, Ordering::SeqCst);
                    Ok((
                        "staging completed".into(),
                        Some(BackupStats::default()),
                        false,
                    ))
                },
                enabled,
                &token,
            )
            .await;
            assert_eq!(calls.load(Ordering::SeqCst) - before, expected);
            if expected == 1 {
                let (message, _, warning) = result.unwrap();
                assert!(warning);
                assert!(message.contains("SQL staging fallback"));
            } else {
                assert_eq!(result.is_ok(), !failed);
            }
        }
    }
    #[test]
    fn streaming_never_commits_without_the_sql_and_metadata_verdict() {
        for verdict in [Some(false), None] {
            let (tx, rx) = std::sync::mpsc::channel();
            if let Some(v) = verdict {
                tx.send(v).unwrap();
            }
            drop(tx);
            let mut reader = VerifiedReader {
                source: Box::new(std::io::Cursor::new(b"partial")),
                verdict: rx,
                finished: false,
            };
            let mut data = Vec::new();
            assert!(reader.read_to_end(&mut data).is_err());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(true).unwrap();
        let mut reader = VerifiedReader {
            source: Box::new(std::io::Cursor::new(b"complete")),
            verdict: rx,
            finished: false,
        };
        let mut data = Vec::new();
        reader.read_to_end(&mut data).unwrap();
        assert_eq!(data, b"complete");
    }
    #[test]
    fn operations_are_unique_and_database_names_are_quoted() {
        let operation = uuid::Uuid::new_v4().to_string();
        let sql = statement("db]name", &operation, SqlBackupType::Full, true).unwrap();
        assert!(sql.contains("[db]]name]"));
        assert!(sql.contains(&format!("NAME = N'pbsgui-{operation}'")));
        assert!(sql.ends_with(", COPY_ONLY"));
        assert!(statement("db", "injected'", SqlBackupType::Full, true).is_err());
    }
}
