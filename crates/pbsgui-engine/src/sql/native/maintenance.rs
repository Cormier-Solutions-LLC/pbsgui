//! Exact-operation staging maintenance. Destination backups and recovery evidence survive.
use super::*;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Task {
    version: u32,
    created: i64,
    mode: String,
    job_id: String,
    run_id: Option<String>,
    retain_incomplete: bool,
    keep_finished: bool,
    replacement: Option<Journal>,
    #[serde(default)]
    last_attempt: i64,
    #[serde(default)]
    done: Vec<String>,
    #[serde(default)]
    bytes_removed: u64,
    #[serde(default)]
    notes: Vec<String>,
    #[serde(default)]
    complete: bool,
}
fn queue() -> PathBuf {
    crate::config::config_dir().join("staging-maintenance")
}
fn task(
    mode: &str,
    job: &str,
    run: Option<String>,
    retain: bool,
    keep: bool,
    replacement: Option<Journal>,
) -> anyhow::Result<()> {
    let task = Task {
        version: 1,
        created: crate::config::unix_now(),
        mode: mode.into(),
        job_id: job.into(),
        run_id: run,
        retain_incomplete: retain,
        keep_finished: keep,
        replacement,
        last_attempt: 0,
        done: Vec::new(),
        bytes_removed: 0,
        notes: Vec::new(),
        complete: false,
    };
    let name = if mode == "delete" {
        format!("delete-{}.json", key(job, "deletion"))
    } else {
        format!("{}.json", uuid::Uuid::new_v4())
    };
    save(&queue().join(name), &task)
}
pub(crate) fn cancelled(
    job: &str,
    run: Option<String>,
    retain: bool,
    keep: bool,
) -> anyhow::Result<()> {
    ensure!(run.is_some()||retain&&keep,"This run has no exact recovery identifier; keep its staging files and use job-wide cleanup after it stops");
    if let Some(run_id) = &run {
        save(
            &queue()
                .join("cancelled-runs")
                .join(format!("{}.json", key(job, run_id))),
            &json!({"job_id":job,"run_id":run_id,"at":crate::config::unix_now()}),
        )?;
    }
    task("cancel", job, run, retain, keep, None)
}
pub(crate) fn deleted(job: &str) -> anyhow::Result<()> {
    let name = format!("delete-{}.json", key(job, "deletion"));
    for path in [queue().join(&name), queue().join("audit").join(&name)] {
        if let Some(existing) = load::<Task>(&path)? {
            ensure!(
                existing.mode == "delete" && existing.job_id == job,
                "Deletion cleanup identity changed"
            );
            return Ok(());
        }
    }
    task("delete", job, None, false, false, None)
}
pub(super) fn after_full(j: &Journal) -> anyhow::Result<()> {
    if j.kind == SqlBackupType::Full
        && j.uploaded
        && j.meta.is_some()
        && crate::connstore::sql_connections()
            .get(&j.connection_id)
            .is_some_and(|c| c.recovery_policy.cleanup_after_full)
    {
        task("after_full", &j.job_id, None, false, false, Some(j.clone()))?;
    }
    Ok(())
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn after_vdi_full(
    connection: &SqlConnection,
    database: &str,
    job: &str,
    operation: &str,
    snapshot_time: i64,
    server: Option<&str>,
    backup_id: &str,
    output_file: Option<String>,
    meta: Value,
    bytes: u64,
) -> anyhow::Result<()> {
    if !connection.recovery_policy.cleanup_after_full {
        return Ok(());
    }
    let receipt = Journal {
        version: 1,
        operation: operation.into(),
        connection_id: connection.id.clone(),
        job_id: job.into(),
        database: database.into(),
        source: SqlReplica {
            server: connection.server.clone(),
            port: connection.port,
            relay_agent: connection.relay_agent.clone(),
            trust_server_certificate: connection.trust_server_certificate.clone(),
        },
        sql_file: String::new(),
        read_file: String::new(),
        relay_agent: connection.relay_agent.clone(),
        kind: SqlBackupType::Full,
        copy_only: false,
        snapshot_time,
        pbs_server: server.map(str::to_owned),
        backup_id: backup_id.into(),
        output_file,
        meta: Some(meta),
        bytes,
        sha256: String::new(),
        uploaded: true,
        known_failed: false,
        run_id: None,
        cancelled: false,
        origin: "vdi".into(),
    };
    after_full(&receipt)
}
pub(super) fn retain(j: &Journal) -> anyhow::Result<()> {
    let active = journal_path(&j.connection_id, &j.database);
    let original = std::fs::read(&active)?;
    reconciliation::retain_record(
        &active,
        &checkpoint_path(&j.connection_id, &j.database),
        &root()
            .join("retained")
            .join(format!("{}.pending.json", j.operation)),
        &original,
        j,
    )
}
#[derive(Clone)]
struct Item {
    journal: Journal,
    active: bool,
}
fn inventory() -> anyhow::Result<Vec<Item>> {
    let mut items = Vec::new();
    let mut seen = std::collections::HashMap::<String, usize>::new();
    for directory in [
        root(),
        crate::config::config_dir().join("job-resets/archive"),
    ] {
        if !directory.exists() {
            continue;
        }
        no_reparse(&directory)?;
        for entry in walkdir::WalkDir::new(directory)
            .max_depth(6)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| no_reparse(e.path()).is_ok())
            .take(4096)
        {
            let entry = entry?;
            if !entry.file_type().is_file()
                || !entry
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".pending.json")
            {
                continue;
            }
            if let Some(j) = load::<Journal>(entry.path())? {
                if j.version != 1 || uuid::Uuid::parse_str(&j.operation).is_err() {
                    continue;
                }
                let key = format!("{}:{}:{}", j.connection_id, j.database, j.operation);
                let active = entry.path() == journal_path(&j.connection_id, &j.database);
                if let Some(index) = seen.get(&key) {
                    if active {
                        items[*index] = Item { journal: j, active };
                    }
                    continue;
                }
                seen.insert(key, items.len());
                items.push(Item { journal: j, active });
            }
        }
    }
    Ok(items)
}
fn valid_source(connection: &SqlConnection, j: &Journal) -> anyhow::Result<()> {
    validate_refresh_source(connection, &j.source)?;
    let stage = connection
        .staging
        .as_ref()
        .context("Current staging configuration is unavailable")?;
    ensure!(
        stage.databases.contains(&j.database),
        "Database is outside the approved staging scope"
    );
    let filename = operation_file(j);
    if let Some(agent) = &j.relay_agent {
        ensure!(
            j.source
                .relay_agent
                .as_ref()
                .or(connection.relay_agent.as_ref())
                == Some(agent),
            "SQL-host service changed"
        );
        ensure!(
            j.read_file == format!("relay://{agent}/{filename}"),
            "Relay operation filename changed"
        );
    } else {
        let path = confined(Path::new(&stage.read_path), &filename)?;
        ensure!(
            staged_file(j)? == path,
            "Staging path no longer matches this connection"
        );
        ensure!(
            j.sql_file
                == format!(
                    "{}\\{filename}",
                    stage.sql_path.trim_end_matches(['\\', '/'])
                ),
            "SQL-visible staging path changed"
        );
    }
    Ok(())
}
fn was_cancelled(j: &Journal) -> bool {
    if j.cancelled {
        return true;
    }
    let Some(run) = &j.run_id else {
        return false;
    };
    load::<Value>(
        &queue()
            .join("cancelled-runs")
            .join(format!("{}.json", key(&j.job_id, run))),
    )
    .ok()
    .flatten()
    .is_some_and(|v| v["job_id"] == j.job_id && v["run_id"] == *run)
}
fn selected(task: &Task, j: &Journal, connection: &SqlConnection) -> bool {
    if task.job_id != j.job_id {
        return false;
    }
    match task.mode.as_str() {
        "delete" => true,
        "cancel" => task.run_id.is_some() && task.run_id == j.run_id,
        "after_full" => {
            let Some(new) = task.replacement.as_ref() else {
                return false;
            };
            let p = &connection.recovery_policy;
            p.cleanup_after_full
                && new.connection_id == j.connection_id
                && new.database == j.database
                && new.operation != j.operation
                && new.snapshot_time > j.snapshot_time
                && new.pbs_server == j.pbs_server
                && new.backup_id == j.backup_id
                && new.output_file.as_ref().and_then(|p| Path::new(p).parent())
                    == j.output_file.as_ref().and_then(|p| Path::new(p).parent())
                && if was_cancelled(j) {
                    p.cleanup_cancelled
                } else if j.known_failed {
                    p.cleanup_failed
                } else {
                    p.cleanup_retained
                }
        }
        _ => false,
    }
}
async fn stopped(connection: &SqlConnection, j: &Journal) -> anyhow::Result<bool> {
    let password = crate::secrets::get(&crate::connstore::sql_secret_key(&connection.id))?;
    let result = async {
        let target = recovery_target(connection, &j.source);
        let mut client = connect_target(connection, password.as_deref(), &target).await?;
        let (first, active) = read_meta(&mut client, j).await?;
        ensure!(!active, "SQL BACKUP is still active");
        let (second, active) = read_meta(&mut client, j).await?;
        ensure!(!active, "SQL BACKUP became active");
        Ok(first.is_some() || second.is_some() || j.meta.is_some() || j.uploaded)
    }
    .await;
    result.map_err(|e| provision::redact(e, password.as_deref()))
}
async fn replacement_present(j: &Journal, store: &crate::jobstore::JobStore) -> anyhow::Result<()> {
    ensure!(
        j.kind == SqlBackupType::Full && j.uploaded && j.meta.is_some(),
        "Replacement full was not committed"
    );
    if let Some(server) = &j.pbs_server {
        let job = store
            .get(&j.job_id)
            .context("Replacement job is unavailable")?;
        let crypt = crate::enckey::for_job(&job)?;
        let (group, _) = crate::backup::sql_group_and_archive(&j.backup_id, &j.database, j.kind);
        let params = crate::backup::pbs_session_params(server, &group, "host", j.snapshot_time)?;
        let mut reader = pbs_client::ReaderClient::connect(&params).await?;
        let bytes = reader
            .download_blob(super::super::backupmeta::META_BLOB_NAME, crypt.as_ref())
            .await?;
        let meta: Value = serde_json::from_slice(&bytes)?;
        ensure!(
            meta["operation_id"] == j.operation
                && if j.origin == "vdi" {
                    Some(&meta) == j.meta.as_ref()
                } else {
                    meta["staging_sha256"] == j.sha256
                },
            "Replacement destination identity could not be verified"
        );
    } else {
        let path = Path::new(
            j.output_file
                .as_ref()
                .context("Replacement destination missing")?,
        );
        no_reparse(path)?;
        ensure!(
            path.metadata()?.len() == j.bytes,
            "Replacement destination changed"
        );
        let meta: Value =
            serde_json::from_slice(&std::fs::read(format!("{}.meta.json", path.display()))?)?;
        ensure!(
            meta["operation_id"] == j.operation,
            "Replacement destination metadata changed"
        );
    }
    Ok(())
}
fn remove_local(path: PathBuf) -> anyhow::Result<u64> {
    no_reparse(&path)?;
    let meta = match path.metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e.into()),
    };
    ensure!(meta.is_file(), "Staging payload is not a regular file");
    let size = meta.len();
    std::fs::remove_file(path)?;
    Ok(size)
}
async fn remove_payload(j: &Journal) -> anyhow::Result<u64> {
    if j.relay_agent.is_some() {
        let (bytes, _) = source_info(j).await?;
        remove_source(j).await?;
        Ok(bytes)
    } else {
        static IO: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
        let permit = IO
            .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(2)))
            .clone()
            .try_acquire_owned()
            .context("Staging filesystem is busy")?;
        let path = staged_file(j)?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            remove_local(path)
        })
        .await?
    }
}
async fn process(task: &mut Task, store: &crate::jobstore::JobStore) -> anyhow::Result<()> {
    ensure!(task.version == 1, "Unsupported staging task version");
    ensure!(
        !crate::backup::is_running(&task.job_id),
        "Job is still running; staging cleanup is deferred"
    );
    if task.mode == "delete" {
        ensure!(
            store.get(&task.job_id).is_none(),
            "Job deletion has not completed"
        );
    }
    if task.mode == "after_full" {
        if crate::config::unix_now() - task.created > 3600 {
            task.complete = true;
            task.notes=vec!["Replacement verification window expired; files preserved until the next successful full backup".into()];
            return Ok(());
        }
        replacement_present(
            task.replacement
                .as_ref()
                .context("Replacement receipt missing")?,
            store,
        )
        .await?;
    }
    let mut skipped = Vec::new();
    for item in inventory()? {
        let j = &item.journal;
        if task.done.contains(&j.operation) {
            continue;
        }
        let Some(connection) = crate::connstore::sql_connections().get(&j.connection_id) else {
            if task.job_id == j.job_id {
                skipped.push(format!(
                    "{}: SQL connection unavailable; files preserved",
                    j.operation
                ));
            }
            continue;
        };
        if !selected(task, j, &connection) {
            if task.mode == "cancel" && j.job_id == task.job_id && j.run_id.is_none() {
                skipped.push(format!(
                    "{}: legacy record has no exact run identifier; preserved",
                    j.operation
                ));
            }
            continue;
        }
        let result = async {
            let gate = lock_for(&j.connection_id, &j.database);
            let _guard = gate.try_lock().context("SQL backup or repair is active")?;
            ensure!(
                !crate::backup::is_running(&task.job_id),
                "Job started again; cleanup deferred"
            );
            valid_source(&connection, j)?;
            let complete = stopped(&connection, j).await?;
            if task.mode == "cancel"
                && if complete {
                    task.keep_finished
                } else {
                    task.retain_incomplete
                }
            {
                return Ok(None);
            }
            if item.active {
                retain(j)?;
            }
            let bytes = remove_payload(j).await?;
            Ok::<_, anyhow::Error>(Some(bytes))
        }
        .await;
        match result {
            Ok(Some(bytes)) => {
                task.bytes_removed = task.bytes_removed.saturating_add(bytes);
                task.done.push(j.operation.clone());
            }
            Ok(None) => {
                task.done.push(j.operation.clone());
            }
            Err(error) => skipped.push(format!("{}: {error:#}; files preserved", j.operation)),
        };
    }
    task.complete = skipped.is_empty();
    task.notes = skipped.into_iter().take(100).collect();
    Ok(())
}
pub(crate) fn start(store: Arc<crate::jobstore::JobStore>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(30));
        loop {
            tick.tick().await;
            let entries = match std::fs::read_dir(queue()) {
                Ok(e) => e,
                Err(_) => continue,
            };
            for entry in entries.take(256).flatten() {
                let path = entry.path();
                if path.extension().and_then(|p| p.to_str()) != Some("json") {
                    continue;
                }
                let Ok(Some(mut task)) = load::<Task>(&path) else {
                    continue;
                };
                if task.complete || crate::config::unix_now() - task.last_attempt < 60 {
                    continue;
                }
                if crate::updates::installing() {
                    continue;
                }
                let Ok(_activity) = crate::updates::ACTIVITY.try_read() else {
                    continue;
                };
                task.last_attempt = crate::config::unix_now();
                match tokio::time::timeout(std::time::Duration::from_secs(20),process(&mut task,&store)).await{Ok(Ok(()))=>{},Ok(Err(error))=>task.notes=vec![format!("{error:#}")],Err(_)=>task.notes=vec!["Cleanup inspection timed out; unknown files and recovery records were preserved".into()]};
                if save(&path, &task).is_ok() && task.complete {
                    let archive = queue().join("audit").join(path.file_name().unwrap());
                    if no_reparse(&archive).is_ok() && !archive.exists() {
                        let _ = std::fs::create_dir_all(archive.parent().unwrap());
                        let _ = std::fs::rename(&path, archive);
                    }
                }
                drop(_activity);
                crate::updates::jobs_completed();
                // Leave a quiet interval for queued updates and interactive work.
                break;
            }
        }
    });
}
fn manual_audit(journal: &Journal) -> PathBuf {
    queue()
        .join("audit")
        .join(format!("manual-{}.json", journal.operation))
}

fn manually_cleaned(journal: &Journal) -> bool {
    load::<Task>(&manual_audit(journal))
        .ok()
        .flatten()
        .is_some_and(|task| {
            task.mode == "manual"
                && task.complete
                && task.job_id == journal.job_id
                && task.done.contains(&journal.operation)
        })
}

fn payload_missing(journal: &Journal) -> anyhow::Result<bool> {
    if journal.relay_agent.is_some() {
        return Ok(false);
    }
    let path = Path::new(&journal.read_file);
    ensure!(
        path.is_absolute()
            && path.file_name().and_then(|name| name.to_str()) == Some(&operation_file(journal)),
        "Recorded staging filename is not valid for this operation"
    );
    no_reparse(path)?;
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => {
            ensure!(metadata.is_file(), "Staged payload is not a regular file");
            Ok(false)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let root = path
                .ancestors()
                .last()
                .context("Staging volume is unknown")?;
            ensure!(
                root.metadata().is_ok_and(|info| info.is_dir()),
                "The recorded staging volume is unavailable"
            );
            Ok(true)
        }
        Err(error) => Err(error.into()),
    }
}

pub(crate) async fn cleanup_inventory() -> anyhow::Result<Value> {
    let mut report = inventory_report().await?;
    if let Some(operations) = report["operations"].as_array_mut() {
        for row in operations {
            if row["bytes"].is_null()
                && row["relay"].is_string()
                && row["record_bytes"].as_u64().is_some_and(|value| value > 0)
            {
                row["bytes"] = row["record_bytes"].clone();
                row["size_recorded"] = json!(true);
            }
        }
    }
    Ok(report)
}

pub(crate) async fn manual_cleanup(operation: &str, confirmation: &str) -> anyhow::Result<Value> {
    ensure!(confirmation == "delete", "Type delete to confirm cleanup");
    ensure!(
        uuid::Uuid::parse_str(operation).is_ok(),
        "Invalid staging operation ID"
    );
    let mut matches = inventory()?
        .into_iter()
        .filter(|item| item.journal.operation == operation);
    let item = matches
        .next()
        .context("The staging operation was not found")?;
    ensure!(
        matches.next().is_none(),
        "The staging operation matches more than one recovery record"
    );
    let j = item.journal;
    let gate = lock_for(&j.connection_id, &j.database);
    let _guard = gate.try_lock().context("SQL backup or repair is active")?;
    if manually_cleaned(&j) {
        return Ok(json!({"message": "This staging operation was already cleaned up."}));
    }
    ensure!(
        !item.active && !crate::backup::is_running(&j.job_id),
        "An active or pending backup must finish or be reconciled before cleanup"
    );
    if let Some(active) = load::<Journal>(&journal_path(&j.connection_id, &j.database))? {
        ensure!(
            active.operation != j.operation,
            "The staging operation became active"
        );
    }
    let bytes_removed = if payload_missing(&j)? {
        0
    } else {
        let connection = crate::connstore::sql_connections()
            .get(&j.connection_id)
            .context("SQL connection unavailable; the staged payload was preserved")?;
        valid_source(&connection, &j)?;
        stopped(&connection, &j)
            .await
            .context("Could not verify that SQL has stopped writing")?;
        remove_payload(&j).await?
    };
    let now = crate::config::unix_now();
    save(
        &manual_audit(&j),
        &Task {
            version: 1,
            created: now,
            mode: "manual".to_owned(),
            job_id: j.job_id.clone(),
            run_id: j.run_id.clone(),
            retain_incomplete: false,
            keep_finished: false,
            replacement: None,
            last_attempt: now,
            done: vec![j.operation],
            bytes_removed,
            notes: vec!["Operator confirmed staging cleanup. Recovery evidence retained.".into()],
            complete: true,
        },
    )?;
    Ok(
        json!({"message": if bytes_removed == 0 { "Removed the missing payload entry from the cleanup list. Recovery evidence is retained." } else { "Deleted the staged payload and retained the recovery evidence." }, "bytes_removed":bytes_removed}),
    )
}

fn inventory_report_inner() -> anyhow::Result<Value> {
    let mut rows = Vec::new();
    for item in inventory()? {
        let j = item.journal;
        if !item.active && manually_cleaned(&j) {
            continue;
        }
        let bytes = if j.relay_agent.is_some() {
            None
        } else {
            staged_file(&j)
                .ok()
                .and_then(|p| std::fs::metadata(p).ok())
                .filter(|m| m.is_file())
                .map(|m| m.len())
        };
        rows.push(json!({"job_id":j.job_id,"database":j.database,"operation":j.operation,"source":j.source.server,"path":j.read_file,"bytes":bytes,"state":if item.active{if j.meta.is_some(){"awaiting destination commit"}else{"pending SQL reconciliation"}}else if was_cancelled(&j){"cancelled"}else if j.known_failed{"failed"}else{"retained"},"record_bytes":j.bytes,"recorded_at":j.snapshot_time,"active":item.active,"relay":j.relay_agent}));
    }
    let mut actions = Vec::new();
    for directory in [queue(), queue().join("audit")] {
        if let Ok(entries) = std::fs::read_dir(directory) {
            for entry in entries.take(10_000).flatten() {
                if entry.path().extension().and_then(|v| v.to_str()) != Some("json") {
                    continue;
                }
                if let Ok(Some(task)) = load::<Task>(&entry.path()) {
                    actions.push(json!({"job_id":task.job_id,"mode":task.mode,"complete":task.complete,"bytes_removed":task.bytes_removed,"operations_processed":task.done.len(),"notes":task.notes,"last_attempt":task.last_attempt}));
                }
            }
        }
    }
    actions.sort_by_key(|v| std::cmp::Reverse(v["last_attempt"].as_i64().unwrap_or(0)));
    actions.truncate(256);
    Ok(
        json!({"operations":rows,"cleanup":actions,"note":"Unknown size means the recorded source is unavailable or managed by a SQL-host service. Recovery records are small audit files; staged payloads consume backup space."}),
    )
}
#[cfg(test)]
mod tests;

pub(crate) async fn inventory_report() -> anyhow::Result<Value> {
    static IO: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
    let permit = IO
        .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(2)))
        .clone()
        .try_acquire_owned()
        .context("Staging inventory is still busy")?;
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            inventory_report_inner()
        }),
    )
    .await
    .context("Staging inventory timed out; no files changed")??
}
