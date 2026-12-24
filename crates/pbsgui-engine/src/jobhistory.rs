//! Bounded signed run outcomes, including failures and cancellations without PBS snapshots.
use pbsgui_ipc::JobRunRecord;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn path(store: &Path, id: &str) -> PathBuf {
    store
        .with_file_name("job-history")
        .join(format!("{:x}.json", Sha256::digest(id.as_bytes())))
}
pub fn list(store: &Path, id: &str) -> anyhow::Result<Vec<JobRunRecord>> {
    match std::fs::read(path(store, id)) {
        Ok(bytes) => {
            anyhow::ensure!(bytes.len() <= 2 * 1024 * 1024, "Job history is too large");
            crate::signed::deserialize(&bytes)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}
pub fn record(
    store: &Path,
    id: &str,
    finished: i64,
    status: &str,
    run_id: Option<String>,
) -> anyhow::Result<()> {
    record_with_timing(store, id, finished, status, run_id, None)
}
pub fn record_with_timing(
    store: &Path,
    id: &str,
    finished: i64,
    status: &str,
    run_id: Option<String>,
    timing: Option<pbsgui_ipc::JobRunTiming>,
) -> anyhow::Result<()> {
    let _guard = WRITE.lock().unwrap();
    let mut runs = list(store, id)?;
    let status = status.chars().take(4096).collect();
    runs.insert(
        0,
        JobRunRecord {
            finished,
            status,
            run_id,
            timing,
        },
    );
    runs.truncate(100);
    write_bounded(store, id, &mut runs)
}
fn write_bounded(store: &Path, id: &str, runs: &mut [JobRunRecord]) -> anyhow::Result<()> {
    let mut bytes = crate::signed::serialize(&runs)?;
    if bytes.len() > 2 * 1024 * 1024 {
        for index in (0..runs.len()).rev() {
            if let Some(timing) = &mut runs[index].timing {
                timing.phases.clear();
            }
            bytes = crate::signed::serialize(&runs)?;
            if bytes.len() <= 2 * 1024 * 1024 {
                break;
            }
        }
    }
    anyhow::ensure!(
        bytes.len() <= 2 * 1024 * 1024,
        "Run summaries exceed the history limit"
    );
    crate::signed::write_atomic(&path(store, id), &bytes)
}
/// Copy available legacy duration summaries before their detailed output is removed.
pub fn preserve_timings(store: &Path, id: &str) -> anyhow::Result<()> {
    let _guard = WRITE.lock().unwrap();
    let mut runs = list(store, id)?;
    let mut changed = false;
    for run in &mut runs {
        if run.timing.is_none() {
            if let Some(run_id) = &run.run_id {
                match crate::joblog::logs().timing(id, run_id) {
                    Ok(Some(timing)) => {
                        run.timing = Some(timing);
                        changed = true;
                    }
                    Ok(None) => {}
                    Err(error)
                        if error
                            .downcast_ref::<std::io::Error>()
                            .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) => {}
                    Err(error) => return Err(error),
                }
            }
        }
    }
    if changed {
        crate::signed::write_atomic(&path(store, id), &crate::signed::serialize(&runs)?)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_keeps_failed_cancelled_and_successful_runs_and_is_bounded() {
        let temp = tempfile::tempdir().unwrap();
        let store = temp.path().join("jobs.json");
        for i in 0..103 {
            record(
                &store,
                "job/../one",
                i,
                if i % 2 == 0 {
                    "cancelled"
                } else {
                    "SQL backup failed"
                },
                None,
            )
            .unwrap();
        }
        let runs = list(&store, "job/../one").unwrap();
        assert_eq!(runs.len(), 100);
        assert_eq!(runs[0].finished, 102);
        assert_eq!(runs[1].status, "SQL backup failed");
        assert!(path(&store, "job/../one").parent().unwrap() == temp.path().join("job-history"));
        assert!(list(&store, "other").unwrap().is_empty());
    }
}
