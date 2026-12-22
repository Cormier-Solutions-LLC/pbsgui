//! Deletion keeps a signed job descriptor and destination recovery keys.
use anyhow::{ensure, Context};
use pbsgui_ipc::Job;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[derive(Serialize, Deserialize)]
struct Deleted {
    version: u32,
    job: Job,
    at: i64,
    remove_staged: bool,
}
fn marker(id: &str) -> PathBuf {
    crate::config::config_dir()
        .join("deleted-jobs")
        .join(format!("{}.json", pbsgui_core::accounts::digest(id)))
}
pub fn deleted(id: &str) -> bool {
    marker(id).exists()
}
pub async fn delete(
    store: &crate::jobstore::JobStore,
    id: &str,
    confirmation: &str,
    remove: bool,
) -> anyhow::Result<serde_json::Value> {
    ensure!(
        confirmation == "delete",
        "Type delete to confirm job deletion"
    );
    let _claim = crate::backup::claim_maintenance(id).context(
        "The job is running. Cancel or pause it and wait until it stops before deleting it",
    )?;
    let job = store.get(id).context("Job not found")?;
    store.preserve_legacy_history(id)?;
    let path = marker(id);
    crate::sql::native::no_reparse(&path)?;
    crate::signed::write_atomic(
        &path,
        &crate::signed::serialize(&Deleted {
            version: 1,
            job,
            at: crate::config::unix_now(),
            remove_staged: remove,
        })?,
    )?;
    if let Err(error) = store.delete(id) {
        let _ = std::fs::remove_file(&path);
        return Err(error);
    }
    let _ = crate::jobpause::pauses().cancel(id);
    let cleanup = if remove {
        crate::sql::native::maintenance::deleted(id).err().map(|e| {
            format!(
                "Cleanup could not be queued: {e:#}; signed job and staging records were retained"
            )
        })
    } else {
        None
    };
    Ok(
        serde_json::json!({"deleted":true,"cleanup_queued":remove&&cleanup.is_none(),"message":cleanup.unwrap_or_else(||if remove{"Job deleted. Exact staged-data cleanup is queued; active or unverifiable data is preserved. Destination backups, run history and recovery keys were retained.".into()}else{"Job deleted. Staging files, destination backups, run history and recovery keys were retained.".into()})}),
    )
}

pub fn archived() -> anyhow::Result<Vec<Job>> {
    let root = crate::config::config_dir().join("deleted-jobs");
    let entries = match std::fs::read_dir(&root) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut jobs = Vec::new();
    for entry in entries.take(500) {
        let entry = entry?;
        let path = entry.path();
        crate::sql::native::no_reparse(&path)?;
        ensure!(
            entry.metadata()?.len() <= 1024 * 1024,
            "Deleted job descriptor is too large"
        );
        let deleted: Deleted = crate::signed::deserialize(&std::fs::read(&path)?)?;
        ensure!(
            path == marker(&deleted.job.id),
            "Deleted job descriptor identity changed"
        );
        ensure!(deleted.version == 1, "Unsupported deleted job descriptor");
        jobs.push(deleted.job);
    }
    Ok(jobs)
}

// A persisted deletion intent is replayable after a crash before the store update.
pub(crate) fn recover(store: &crate::jobstore::JobStore) -> anyhow::Result<()> {
    let directory = crate::config::config_dir().join("deleted-jobs");
    let entries = match std::fs::read_dir(directory) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for entry in entries.take(500) {
        let path = entry?.path();
        crate::sql::native::no_reparse(&path)?;
        ensure!(
            path.metadata()?.len() <= 1024 * 1024,
            "Deleted job descriptor too large"
        );
        let item: Deleted = crate::signed::deserialize(&std::fs::read(&path)?)?;
        ensure!(
            item.version == 1 && path == marker(&item.job.id),
            "Deleted job identity changed"
        );
        if let Some(current) = store.get(&item.job.id) {
            ensure!(
                serde_json::to_value(&current)? == serde_json::to_value(&item.job)?,
                "A deleted job changed; preserve its recovery descriptor"
            );
            store.preserve_legacy_history(&item.job.id)?;
            store.delete(&item.job.id)?;
        }
        if item.remove_staged {
            crate::sql::native::maintenance::deleted(&item.job.id)?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests;
