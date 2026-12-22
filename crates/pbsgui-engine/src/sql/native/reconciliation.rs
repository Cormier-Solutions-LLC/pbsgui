//! Explicitly retain interrupted operations without discarding possible backup data.
use super::*;
use pbsgui_ipc::{SqlAuth, SqlTemporaryCredentials};

pub async fn reconcile(
    connection_id: &str,
    operation: &str,
    provision: Option<SqlTemporaryCredentials>,
    preview_token: Option<&str>,
    confirmed: bool,
) -> anyhow::Result<Reply> {
    let parsed = uuid::Uuid::parse_str(operation).context("Invalid SQL operation identifier")?;
    ensure!(
        parsed.to_string() == operation,
        "Use the exact operation identifier from the pending-operation list"
    );
    let mut connection = crate::connstore::sql_connections()
        .get(connection_id)
        .context("SQL connection not found")?;
    let password = match provision {
        Some(creds) => {
            ensure!(
                !matches!(creds.auth, SqlAuth::Integrated),
                "Choose explicit one-time SQL or Windows credentials"
            );
            connection.auth = creds.auth;
            creds.password
        }
        None => crate::secrets::get(&crate::connstore::sql_secret_key(connection_id))?,
    };
    reconcile_inner(
        &connection,
        password.as_deref(),
        operation,
        preview_token,
        confirmed,
    )
    .await
    .map_err(|error| provision::redact(error, password.as_deref()))
}

async fn reconcile_inner(
    connection: &SqlConnection,
    password: Option<&str>,
    operation: &str,
    token: Option<&str>,
    confirmed: bool,
) -> anyhow::Result<Reply> {
    let archived = root()
        .join("retained")
        .join(format!("{operation}.pending.json"));
    let item = pending()?
        .into_iter()
        .find(|item| item["connection_id"] == connection.id && item["operation"] == operation);
    let Some(item) = item else {
        if let Some(retained) = load::<Journal>(&archived)? {
            ensure!(
                retained.connection_id == connection.id && retained.operation == operation,
                "Retained operation belongs to another connection"
            );
            return Ok(Reply::Finished {success:true,message:format!("Operation {operation} is already retained at {}. Its staging files were left untouched. Retry its job to take a fresh full backup.",archived.display())});
        }
        anyhow::bail!("Pending operation not found; refresh the pending-operation list");
    };
    let database = item["database"]
        .as_str()
        .context("Missing pending database")?;
    let gate = lock_for(&connection.id, database);
    let _guard = gate.try_lock().map_err(|_| {
        anyhow::anyhow!(
            "A backup or recovery operation is active for this database; wait for it to finish"
        )
    })?;
    let active_path = journal_path(&connection.id, database);
    let original =
        std::fs::read(&active_path).context("Pending operation changed; refresh the list")?;
    let envelope: Value = serde_json::from_slice(&original)?;
    ensure!(
        original.len() <= 1024 * 1024
            && envelope.get("mac").is_some()
            && envelope.get("data").is_some(),
        "Pending journal signature is missing; preserve it for local recovery"
    );
    let journal: Journal = crate::signed::deserialize(&original)?;
    ensure!(
        journal.version == 1
            && journal.connection_id == connection.id
            && journal.database == database
            && journal.operation == operation,
        "Pending journal identity/version changed; preserve it for local recovery"
    );
    ensure!(
        !crate::backup::running_snapshot()
            .iter()
            .any(|run| run.job_id == journal.job_id),
        "The owning job is still running; wait for it to finish before reconciling"
    );
    validate_refresh_source(connection, &journal.source)?;
    // A verified or uploaded backup always follows the existing resume/commit path.
    let (complete, active) = if journal.meta.is_some() || journal.uploaded {
        (true, false)
    } else {
        let target = recovery_target(connection, &journal.source);
        let mut client = connect_target(connection, password, &target).await?;
        let (metadata, active) = read_meta(&mut client, &journal).await?;
        confirm_inactive(metadata.is_some(), active, || async {
            // History was read before activity in the helper. A BACKUP may
            // have finished between those result sets; read history again
            // after observing inactivity before allowing retention.
            let (metadata, active) = read_meta(&mut client, &journal).await?;
            Ok((metadata.is_some(), active))
        })
        .await?
    };
    let file = inspect_file(&journal)?;
    let checkpoint = checkpoint_path(&connection.id, database);
    let checkpoint_digest = match std::fs::read(&checkpoint) {
        Ok(bytes) => Some(format!("{:x}", Sha256::digest(bytes))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let expected = pbsgui_core::accounts::digest(&serde_json::to_string(&json!({
        "journal":format!("{:x}",Sha256::digest(&original)),"checkpoint":checkpoint_digest,
        "connection":connection,"file":file,"complete":complete,"active":active,
    }))?);
    let allowed = may_retain(complete, active);
    let reason = if active {
        "SQL Server still reports this BACKUP operation as active; wait for completion"
    } else if complete {
        "Completed backup metadata exists. Refresh pending metadata and resume the job to upload/confirm that backup"
    } else {
        "No completed history and no active SQL BACKUP were found. You may explicitly retain this interrupted record and require a new full backup; all staging files stay untouched"
    };
    if !confirmed {
        return Ok(Reply::SqlProvisionPreview {
            view: json!({"can_apply":allowed,"preview_token":expected,"operation":operation,"database":database,"job_id":journal.job_id,"source":journal.source.server,"sql_file":journal.sql_file,"staged_file":journal.read_file,"file":file,"archive_path":archived,"reason":reason}),
        });
    }
    ensure!(
        allowed && token == Some(expected.as_str()),
        "Recovery state changed or reconciliation is blocked; inspect and confirm again. {reason}"
    );
    retain_record(&active_path, &checkpoint, &archived, &original, &journal)?;
    tracing::info!(operation, database, job=%journal.job_id, "Retained interrupted SQL record; staging files untouched and next backup requires a full");
    Ok(Reply::Finished {success:true,message:format!("Retained operation {operation} for [{database}] at {}. Staged files were left untouched. Run the original job again to take a new full backup; other databases and existing uploaded backups are unchanged.",archived.display())})
}
async fn confirm_inactive<F, Fut>(
    complete: bool,
    active: bool,
    read_again: F,
) -> anyhow::Result<(bool, bool)>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<(bool, bool)>>,
{
    if complete || active {
        Ok((complete, active))
    } else {
        read_again().await
    }
}
fn may_retain(complete: bool, active: bool) -> bool {
    !complete && !active
}
fn inspect_file(journal: &Journal) -> anyhow::Result<Value> {
    if journal.relay_agent.is_some() {
        return Ok(json!({"state":"managed by SQL-host service","action":"left untouched"}));
    }
    let path = staged_file(journal)?;
    match std::fs::metadata(&path) {
        Ok(metadata) => {
            ensure!(
                metadata.is_file(),
                "Staged source is not a regular file; preserve it for local recovery"
            );
            Ok(
                json!({"state":"present","bytes":metadata.len(),"modified":metadata.modified()?.duration_since(std::time::UNIX_EPOCH)?.as_nanos().to_string()}),
            )
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(json!({"state":"missing at the recorded engine-readable path"}))
        }
        Err(error) => Err(error.into()),
    }
}
fn durable_write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    no_reparse(path)?;
    crate::signed::write_atomic(path, bytes)?;
    OpenOptions::new().write(true).open(path)?.sync_all()?;
    ensure!(
        std::fs::read(path)? == bytes,
        "Recovery archive verification failed; active record was preserved"
    );
    Ok(())
}
fn retain_exact(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    no_reparse(path)?;
    match std::fs::read(path) {
        Ok(existing) => {
            ensure!(
                existing == bytes,
                "An existing retained record differs; preserve both records for local recovery"
            );
            OpenOptions::new().write(true).open(path)?.sync_all()?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => durable_write(path, bytes)?,
        Err(error) => return Err(error.into()),
    }
    Ok(())
}
/// Archive both original records before invalidating the active base. A retry
/// after interruption between writes accepts only the same chain with its full
/// flag cleared; it never overwrites an unrelated archive or a newer operation.
pub(super) fn retain_record(
    active: &Path,
    checkpoint: &Path,
    archived: &Path,
    original: &[u8],
    journal: &Journal,
) -> anyhow::Result<()> {
    ensure!(
        std::fs::read(active)? == original,
        "Pending record changed; inspect again"
    );
    retain_exact(archived, original)?;
    let checkpoint_archive =
        archived.with_file_name(format!("{}.checkpoint.json", journal.operation));
    no_reparse(checkpoint)?;
    no_reparse(&checkpoint_archive)?;
    let current = load::<Checkpoint>(checkpoint)?;
    let retained = load::<Checkpoint>(&checkpoint_archive)?;
    let mut reset = match (current, retained) {
        (Some(mut current), Some(mut retained)) => {
            current.full_uploaded = false;
            retained.full_uploaded = false;
            current.recovery_full_required = false;
            retained.recovery_full_required = false;
            ensure!(
                serde_json::to_value(&current)? == serde_json::to_value(&retained)?,
                "Backup checkpoint changed; preserve the active record for local recovery"
            );
            current
        }
        (Some(current), None) => {
            retain_exact(&checkpoint_archive, &std::fs::read(checkpoint)?)?;
            current
        }
        (None, Some(retained)) => retained,
        (None, None) => Checkpoint::default(),
    };
    reset.full_uploaded = false;
    reset.recovery_full_required = true;
    durable_write(checkpoint, &crate::signed::serialize(&reset)?)?;
    let decision_path =
        archived.with_file_name(format!("{}.reconciliation.json", journal.operation));
    no_reparse(&decision_path)?;
    let digest = format!("{:x}", Sha256::digest(original));
    if let Some(decision) = load::<Value>(&decision_path)? {
        ensure!(
            decision["journal_sha256"] == digest,
            "Recovery decision belongs to a different record"
        );
    } else {
        durable_write(
            &decision_path,
            &crate::signed::serialize(
                &json!({"operation":journal.operation,"database":journal.database,"connection_id":journal.connection_id,"job_id":journal.job_id,"staged_file":journal.read_file,"sql_file":journal.sql_file,"journal_sha256":digest,"retained_at":crate::config::unix_now(),"reason":"operator-confirmed: no completed SQL history and no active operation; require a fresh full backup"}),
            )?,
        )?;
    }
    ensure!(
        std::fs::read(active)? == original,
        "Pending record changed; archived copy retained, active record was preserved"
    );
    std::fs::remove_file(active)?;
    Ok(())
}

#[cfg(test)]
mod tests;
