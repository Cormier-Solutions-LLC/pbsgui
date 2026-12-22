//! State-only reset inventory. Backup payloads are never deleted.
use super::*;
use pbsgui_ipc::{Job, JobSource};
pub(crate) fn reset_checkpoint(job: &Job) -> anyhow::Result<Vec<u8>> {
    crate::signed::serialize(&Checkpoint {
        job_id: job.id.clone(),
        recovery_full_required: true,
        ..Default::default()
    })
}
pub(crate) async fn reset_files(job: &Job) -> anyhow::Result<Vec<(PathBuf, Option<Vec<u8>>)>> {
    let JobSource::Sql {
        connection_id,
        databases,
        ..
    } = &job.source
    else {
        return Ok(Vec::new());
    };
    let connection = crate::connstore::sql_connections()
        .get(connection_id)
        .context("Saved SQL connection not found")?;
    let password = crate::secrets::get(&crate::connstore::sql_secret_key(connection_id))?;
    let result = async {
        let mut files = Vec::new();
        for database in databases {
            let gate = lock_for(connection_id, database);
            let _guard = gate.try_lock().map_err(|_| {
                anyhow::anyhow!("A SQL backup/recovery operation is active for [{database}]")
            })?;
            let pending = journal_path(connection_id, database);
            if let Some(j) = load::<Journal>(&pending)? {
                ensure!(
                    j.version == 1
                        && j.connection_id == *connection_id
                        && j.database == *database
                        && j.job_id == job.id,
                    "SQL pending state belongs to another job; it cannot be reset here"
                );
                validate_refresh_source(&connection, &j.source)?;
                let target = recovery_target(&connection, &j.source);
                let mut client = connect_target(&connection, password.as_deref(), &target).await?;
                let (_, active) = read_meta(&mut client, &j).await?;
                ensure!(
                    !active,
                    "SQL BACKUP is still active for [{database}]; wait before resetting"
                );
                let (_, active) = read_meta(&mut client, &j).await?;
                ensure!(
                    !active,
                    "SQL BACKUP became active for [{database}]; inspect again"
                );
            }
            files.push((pending, None));
            let checkpoint = checkpoint_path(connection_id, database);
            if let Some(c) = load::<Checkpoint>(&checkpoint)? {
                ensure!(
                    c.job_id.is_empty() || c.job_id == job.id,
                    "The SQL checkpoint belongs to another job; reset is blocked"
                );
            }
            files.push((checkpoint, Some(reset_checkpoint(job)?)));
        }
        Ok(files)
    }
    .await;
    result.map_err(|error| provision::redact(error, password.as_deref()))
}
