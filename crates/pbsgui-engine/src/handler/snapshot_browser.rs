//! PBS snapshot browsing uses the configured repository and its ACLs directly.
use super::*;
use anyhow::{ensure, Context};
use pbs_client::api::Snapshot;
use pbsgui_ipc::{Job, JobDestination, JobSource, PbsSnapshotRef};
use serde_json::{json, Value};
use std::time::Duration;

fn namespace_allowed(root: &str, namespace: &str) -> bool {
    (namespace.is_empty()
        || namespace
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != ".."))
        && (root.is_empty()
            || root == namespace
            || namespace
                .strip_prefix(root)
                .is_some_and(|suffix| suffix.starts_with('/')))
}

fn repository(id: &str) -> anyhow::Result<(Repository, String, String)> {
    let server = connstore::pbs_servers()
        .get(id)
        .context("The PBS repository is no longer configured")?;
    let secret = secrets::get(&connstore::pbs_secret_key(id))?
        .context("No saved token secret for this PBS repository")?;
    Ok((server.repository.parse()?, secret, server.fingerprint))
}

fn matching_job<'a>(
    jobs: &'a [Job],
    reference: &PbsSnapshotRef,
    root: &str,
) -> Option<(&'a Job, Option<&'a str>, bool)> {
    if root != reference.namespace || reference.backup_type != BACKUP_TYPE {
        return None;
    }
    let mut matches = jobs.iter().filter_map(|job| {
        let JobDestination::Pbs {
            server_id,
            backup_id,
        } = &job.destination
        else {
            return None;
        };
        if server_id != &reference.server_id {
            return None;
        }
        match &job.source {
            JobSource::Files { .. } | JobSource::Configuration
                if backup_id == &reference.backup_id =>
            {
                Some((job, None, false))
            }
            JobSource::Sql { databases, .. } => databases.iter().find_map(|database| {
                let matches = |kind| {
                    backup::sql_group_and_archive(backup_id, database, kind).0
                        == reference.backup_id
                };
                if matches(SqlBackupType::Full) {
                    Some((job, Some(database.as_str()), false))
                } else if matches(SqlBackupType::Log) {
                    Some((job, Some(database.as_str()), true))
                } else {
                    None
                }
            }),
            _ => None,
        }
    });
    let matched = matches.next();
    if matches.next().is_some() {
        None
    } else {
        matched
    }
}

fn category(snapshot: &Snapshot, matched_sql: bool) -> &'static str {
    if snapshot.backup_type != BACKUP_TYPE {
        return "pbs";
    }
    if matched_sql
        || snapshot
            .files
            .iter()
            .any(|file| file.filename == crate::sql::backupmeta::META_BLOB_NAME)
    {
        return "sql";
    }
    if snapshot
        .files
        .iter()
        .any(|file| file.filename == ARCHIVE_NAME)
    {
        "files"
    } else {
        "pbs"
    }
}

pub(super) async fn browse(store: &JobStore, server_id: &str) -> anyhow::Result<Value> {
    let (repo, secret, fingerprint) = repository(server_id)?;
    let api = ApiClient::from_repository(&repo, secret, fingerprint)?;
    let root = repo.namespace.as_deref().unwrap_or_default();
    let mut namespaces = vec![root.to_owned()];
    if let Ok(Ok(visible)) = tokio::time::timeout(
        Duration::from_secs(12),
        api.list_namespaces(&repo.datastore),
    )
    .await
    {
        namespaces.extend(
            visible
                .into_iter()
                .filter(|ns| ns != root && namespace_allowed(root, ns)),
        );
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(75);
    let jobs = store.list();
    let hosts: std::collections::HashMap<_, _> = connstore::sql_connections()
        .list()
        .into_iter()
        .map(|connection| (connection.id, connection.server))
        .collect();
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for namespace in namespaces {
        if tokio::time::Instant::now() >= deadline {
            errors.push(
                "The repository took too long to inventory. Some namespaces were not loaded."
                    .to_owned(),
            );
            break;
        }
        let snapshots = match tokio::time::timeout_at(
            deadline,
            api.browse_snapshots(&repo.datastore, &namespace),
        )
        .await
        {
            Ok(Ok(snapshots)) => snapshots,
            Ok(Err(error)) => {
                errors.push(format!(
                    "{}: {error}",
                    if namespace.is_empty() {
                        "(root)"
                    } else {
                        &namespace
                    }
                ));
                continue;
            }
            Err(_) => {
                errors.push(format!("Namespace {namespace} timed out."));
                break;
            }
        };
        for snapshot in snapshots {
            let reference = PbsSnapshotRef {
                server_id: server_id.into(),
                namespace: namespace.clone(),
                backup_type: snapshot.backup_type.clone(),
                backup_id: snapshot.backup_id.clone(),
                backup_time: snapshot.backup_time,
            };
            let matched = matching_job(&jobs, &reference, root);
            let db = matched.and_then(|(_, db, _)| db);
            let source = matched.and_then(|(job, _, _)| match &job.source {
                JobSource::Sql { connection_id, .. } => {
                    hosts.get(connection_id).map(String::as_str)
                }
                _ => None,
            });
            rows.push(json!({
                "snapshot": reference,
                "job_id": matched.map(|(job, _, _)| job.id.as_str()),
                "job_name": matched.map(|(job, _, _)| job.name.as_str()),
                "database": db,
                "sql_host": source,
                "log": matched.is_some_and(|(_, _, log)| log),
                "category": category(&snapshot, db.is_some()),
                "size": snapshot.size,
                "archives": snapshot.files.iter().map(|file| file.filename.as_str()).collect::<Vec<_>>(),
            }));
        }
    }
    rows.sort_unstable_by_key(|row| std::cmp::Reverse(row["snapshot"]["backup_time"].as_i64()));
    Ok(
        json!({"rows": rows, "errors": errors, "host": repo.host, "port": repo.port(), "datastore": repo.datastore}),
    )
}

async fn resolve(
    store: &JobStore,
    reference: &PbsSnapshotRef,
    recovery_key: Option<&str>,
) -> anyhow::Result<(PbsContext, Snapshot, &'static str)> {
    let (mut repo, secret, fingerprint) = repository(&reference.server_id)?;
    let root = repo.namespace.as_deref().unwrap_or_default();
    ensure!(
        namespace_allowed(root, &reference.namespace),
        "Snapshot namespace is outside this configured repository"
    );
    let jobs = store.list();
    let matched = matching_job(&jobs, reference, root);
    let crypt = match recovery_key {
        Some(key) => Some(CryptConfig::new(enckey::decode_key(key)?)),
        None => matched
            .map(|(job, _, _)| enckey::load_config(&job.id))
            .transpose()?
            .flatten(),
    };
    repo.namespace = (!reference.namespace.is_empty()).then(|| reference.namespace.clone());
    let api = ApiClient::from_repository(&repo, secret.clone(), &fingerprint)?;
    let snapshot = api
        .list_snapshots(
            &repo.datastore,
            repo.namespace.as_deref(),
            &reference.backup_type,
            &reference.backup_id,
        )
        .await?
        .into_iter()
        .find(|snapshot| {
            snapshot.backup_time == reference.backup_time
                && snapshot.backup_type == reference.backup_type
                && snapshot.backup_id == reference.backup_id
        })
        .context("The selected snapshot is no longer visible in PBS")?;
    let category = category(&snapshot, matched.is_some_and(|(_, db, _)| db.is_some()));
    Ok((
        PbsContext {
            repo,
            secret,
            fingerprint,
            backup_id: reference.backup_id.clone(),
            crypt,
        },
        snapshot,
        category,
    ))
}

fn read_params(ctx: &PbsContext, reference: &PbsSnapshotRef) -> anyhow::Result<SessionParams> {
    Ok(SessionParams::from_repository(
        &ctx.repo,
        ctx.secret.clone(),
        &ctx.fingerprint,
        &reference.backup_type,
        &reference.backup_id,
        reference.backup_time,
    )?)
}

pub(super) async fn files(
    store: &JobStore,
    reference: &PbsSnapshotRef,
    key: Option<&str>,
) -> anyhow::Result<Vec<FileInfo>> {
    let (ctx, _, category) = resolve(store, reference, key).await?;
    ensure!(
        category == "files",
        "This snapshot uses PBS-native restore tools or SQL backup export"
    );
    list_snapshot_tar(&ctx, reference.backup_time).await
}

pub(super) async fn restore(
    store: &JobStore,
    reference: &PbsSnapshotRef,
    key: Option<&str>,
    files: Option<Vec<String>>,
    destination: &str,
    creds: Option<&pbsgui_ipc::DestCredentials>,
    responder: &mut Responder,
) -> anyhow::Result<String> {
    let (ctx, snapshot, category) = resolve(store, reference, key).await?;
    if category == "files" {
        return run_restore(
            &ctx,
            reference.backup_time,
            files,
            destination,
            creds,
            responder,
        )
        .await;
    }
    ensure!(
        category == "sql" && files.is_none(),
        "Use the native PBS restore tool for this snapshot format"
    );
    let archive = snapshot
        .files
        .iter()
        .find(|file| file.filename.ends_with(".didx"))
        .context("SQL backup archive is missing")?;
    let params = read_params(&ctx, reference)?;
    let mut reader = ReaderClient::connect(&params).await?;
    let is_log = if snapshot
        .files
        .iter()
        .any(|file| file.filename == crate::sql::backupmeta::META_BLOB_NAME)
    {
        let meta = reader
            .download_blob(crate::sql::backupmeta::META_BLOB_NAME, ctx.crypt.as_ref())
            .await?;
        serde_json::from_slice::<crate::sql::backupmeta::SqlBackupMeta>(&meta)?.is_log()
    } else {
        matching_job(
            &store.list(),
            reference,
            ctx.repo.namespace.as_deref().unwrap_or_default(),
        )
        .is_some_and(|(_, _, is_log)| is_log)
    };
    drop(reader);
    let _share = netdest::prepare_destination(destination, creds)?;
    let name = format!(
        "{}-{}.{}",
        sanitize_filename(&reference.backup_id),
        file_stamp(reference.backup_time),
        if is_log { "trn" } else { "bak" }
    );
    let path = std::path::Path::new(destination).join(&name);
    let size = stream_sql_image(&params, ctx.crypt.as_ref(), &archive.filename, &path).await?;
    Ok(format!(
        "Saved {name} ({}) in {destination}",
        human_size(size)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_namespace_never_escapes_the_configured_repository() {
        assert!(namespace_allowed("team/sql", "team/sql"));
        assert!(namespace_allowed("team/sql", "team/sql/archive"));
        assert!(namespace_allowed("", ""));
        assert!(!namespace_allowed("team/sql", "team/sql2"));
        assert!(!namespace_allowed("team/sql", ""));
        assert!(!namespace_allowed("team/sql", "team/sql/../private"));
    }

    #[test]
    fn a_snapshot_can_be_classified_without_a_saved_job() {
        let sql: Snapshot = serde_json::from_value(json!({
            "backup-id":"an-older-sql-backup","backup-type":"host","backup-time":1,
            "files":[{"filename":"meta.json.blob"},{"filename":"orders.didx"}]
        }))
        .unwrap();
        assert_eq!(category(&sql, false), "sql");
        let files: Snapshot = serde_json::from_value(json!({
            "backup-id":"formerly-configured-host","backup-type":"host","backup-time":1,
            "files":[{"filename":"files.didx"}]
        }))
        .unwrap();
        assert_eq!(category(&files, false), "files");
    }
}
