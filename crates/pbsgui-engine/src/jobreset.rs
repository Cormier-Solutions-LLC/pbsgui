//! Reviewed, restart-safe reset of local tracking; backup payloads stay untouched.
use crate::jobstore::JobStore;
use anyhow::{ensure, Context};
use pbsgui_ipc::{Job, JobSource};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
pub static STATE_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[derive(Clone, Serialize, Deserialize)]
struct Item {
    relative: PathBuf,
    digest: Option<String>,
    replacement: Option<Vec<u8>>,
}
#[derive(Serialize, Deserialize)]
struct Reset {
    version: u32,
    created: i64,
    job: Job,
    id: String,
    phase: String,
    files: Vec<Item>,
    old_runs: Vec<String>,
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn marker(job: &str) -> PathBuf {
    crate::config::config_dir()
        .join("job-resets")
        .join(format!("{}.json", digest(job.as_bytes())))
}
fn read(path: &Path) -> anyhow::Result<Option<Vec<u8>>> {
    crate::sql::native::no_reparse(path)?;
    match std::fs::read(path) {
        Ok(bytes) => {
            ensure!(
                bytes.len() <= 8 * 1024 * 1024,
                "Local reset state is too large"
            );
            Ok(Some(bytes))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn load(job: &str) -> anyhow::Result<Option<Reset>> {
    read(&marker(job))?
        .map(|bytes| {
            let envelope: Value = serde_json::from_slice(&bytes)?;
            ensure!(
                envelope.get("mac").is_some() && envelope.get("data").is_some(),
                "Reset state signature is missing"
            );
            let value: Reset = crate::signed::deserialize(&bytes)?;
            ensure!(
                value.version == 1 && value.job.id == job,
                "Reset state identity/version mismatch"
            );
            ensure!(
                uuid::Uuid::parse_str(&value.id)?.to_string() == value.id,
                "Invalid reset archive identifier"
            );
            Ok(value)
        })
        .transpose()
}
fn durable(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    crate::sql::native::no_reparse(path)?;
    crate::signed::write_atomic(path, bytes)?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)?
        .sync_all()?;
    ensure!(
        read(path)?.as_deref() == Some(bytes),
        "Could not verify retained reset state"
    );
    Ok(())
}
fn save(reset: &Reset) -> anyhow::Result<()> {
    durable(&marker(&reset.job.id), &crate::signed::serialize(reset)?)
}
fn target(relative: &Path) -> anyhow::Result<PathBuf> {
    ensure!(
        !relative.as_os_str().is_empty()
            && relative
                .components()
                .all(|p| matches!(p, std::path::Component::Normal(name) if !name.to_string_lossy().contains([':', '\\']))),
        "Invalid local reset state path"
    );
    let path = crate::config::config_dir().join(relative);
    crate::sql::native::no_reparse(&path)?;
    Ok(path)
}
fn archive(reset: &Reset, item: &Item) -> anyhow::Result<PathBuf> {
    target(
        Path::new("job-resets")
            .join("archive")
            .join(&reset.id)
            .join(&item.relative)
            .as_path(),
    )
}
fn same_job(a: &Job, b: &Job) -> bool {
    let mut a = a.clone();
    let mut b = b.clone();
    a.last_run = None;
    a.last_status = None;
    b.last_run = None;
    b.last_status = None;
    a == b
}
pub fn schedule_baseline(job: &str) -> Option<i64> {
    load(job)
        .ok()
        .flatten()
        .filter(|r| r.phase != "complete")
        .map(|r| r.created)
}
pub fn in_progress(job: &str) -> anyhow::Result<bool> {
    Ok(load(job)?.is_some_and(|r| r.phase == "preparing"))
}
pub fn force_full(job: &str) -> anyhow::Result<bool> {
    match load(job)? {
        Some(r) => {
            ensure!(
                r.phase != "preparing",
                "Day 0 reset was interrupted; finish it from job details before running this job"
            );
            ensure!(
                matches!(r.phase.as_str(), "ready" | "complete"),
                "Invalid reset phase"
            );
            Ok(r.phase == "ready")
        }
        None => Ok(false),
    }
}
pub fn stale_run(job: &str, id: Option<&str>) -> anyhow::Result<bool> {
    Ok(match (load(job)?, id) {
        (Some(r), Some(id)) => r.old_runs.iter().any(|old| old == id),
        _ => false,
    })
}
pub fn completed(job: &Job) -> anyhow::Result<()> {
    let Some(mut r) = load(&job.id)? else {
        return Ok(());
    };
    if r.phase != "ready" {
        return Ok(());
    }
    if let JobSource::Sql {
        connection_id,
        databases,
        ..
    } = &job.source
    {
        for db in databases {
            if crate::sql::native::recovery_requires_full(connection_id, db)? {
                return Ok(());
            }
        }
    }
    r.phase = "complete".into();
    save(&r)
}
async fn inventory(store: &JobStore, job: &Job) -> anyhow::Result<Reset> {
    ensure!(
        !job.id.is_empty()
            && job.id.len() <= 120
            && job
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
        "Job identifier cannot safely address local state"
    );
    if let JobSource::Sql {
        connection_id,
        databases,
        ..
    } = &job.source
    {
        for other in store.list().into_iter().filter(|other| other.id != job.id) {
            if let JobSource::Sql {
                connection_id: other_id,
                databases: other_dbs,
                ..
            } = &other.source
            {
                ensure!(connection_id!=other_id||!databases.iter().any(|db|other_dbs.iter().any(|other|db.eq_ignore_ascii_case(other))),"SQL state is shared with job '{}'; separate its SQL connection before resetting",other.name);
            }
        }
    }
    let root = crate::config::config_dir();
    let hash = digest(job.id.as_bytes());
    let mut paths = vec![
        (root.join("state").join(format!("{}.fp", job.id)), None),
        (
            root.join("state").join(format!("{}.sqlsched", job.id)),
            None,
        ),
    ];
    paths.extend(crate::sql::native::reset_files(job).await?);
    let mut files = Vec::new();
    for (path, replacement) in paths {
        let relative = path.strip_prefix(&root)?.to_path_buf();
        let bytes = read(&target(&relative)?)?;
        files.push(Item {
            relative,
            digest: bytes.as_deref().map(digest),
            replacement,
        });
    }
    let mut old_runs = store
        .history(&job.id)?
        .into_iter()
        .filter_map(|run| run.run_id)
        .collect::<Vec<_>>();
    if let Some(bytes) = read(&root.join("job-logs").join(format!("latest-{hash}.json")))? {
        old_runs.push(crate::signed::deserialize(&bytes)?);
    }
    if let Some(old) = load(&job.id)? {
        old_runs.extend(old.old_runs);
    }
    old_runs.sort();
    old_runs.dedup();
    ensure!(
        old_runs.len() <= 1000,
        "Too many retained run identifiers; inspect local recovery state"
    );
    Ok(Reset {
        version: 1,
        created: crate::config::unix_now(),
        job: job.clone(),
        id: uuid::Uuid::new_v4().to_string(),
        phase: "preparing".into(),
        files,
        old_runs,
    })
}
fn current_state(reset: &Reset) -> anyhow::Result<Vec<Option<String>>> {
    reset
        .files
        .iter()
        .map(|item| read(&target(&item.relative)?).map(|bytes| bytes.as_deref().map(digest)))
        .collect()
}
fn finish(store: &JobStore, reset: &mut Reset) -> anyhow::Result<()> {
    // Retain every original record before clearing any active state. A signed
    // preparing marker prevents jobs from starting across crashes or failures.
    for item in &reset.files {
        if let Some(expected) = &item.digest {
            let archived = archive(reset, item)?;
            if let Some(bytes) = read(&archived)? {
                ensure!(digest(&bytes) == *expected, "Retained reset record changed");
            } else {
                let bytes = read(&target(&item.relative)?)?
                    .context("Original reset state is missing; preserve recovery records")?;
                ensure!(
                    digest(&bytes) == *expected,
                    "Local state changed; reset stopped"
                );
                durable(&archived, &bytes)?;
            }
        }
    }
    // Validate the entire remaining set before making the next state change.
    for item in &reset.files {
        let actual = read(&target(&item.relative)?)?.as_deref().map(digest);
        let replacement = item.replacement.as_deref().map(digest);
        ensure!(
            actual.is_none() || actual == item.digest || actual == replacement,
            "Unrelated local state changed; reset stopped"
        );
    }
    for item in &reset.files {
        let path = target(&item.relative)?;
        if let Some(bytes) = &item.replacement {
            durable(&path, bytes)?;
        } else if read(&path)?.is_some() {
            std::fs::remove_file(&path)?;
        }
    }
    let mut job = store.get(&reset.job.id).context("Job no longer exists")?;
    ensure!(
        same_job(&job, &reset.job),
        "Job configuration changed; reset stopped"
    );
    job.last_run = None;
    job.last_status = None;
    store.preserve_legacy_history(&job.id)?;
    store.save_job(job)?;
    reset.phase = "ready".into();
    save(reset)
}
pub async fn reset(
    store: &JobStore,
    id: &str,
    token: Option<&str>,
    confirmation: Option<&str>,
) -> anyhow::Result<Value> {
    let job = store.get(id).context("Job not found")?;
    ensure!(
        !crate::backup::running_snapshot()
            .iter()
            .any(|run| run.job_id == id),
        "Cancel or finish this running job before resetting its backups"
    );
    ensure!(
        !crate::configuration::restore_pending(),
        "Apply the staged configuration restore before resetting a job"
    );
    let existing = load(id)?;
    let resuming = existing.as_ref().is_some_and(|r| r.phase == "preparing");
    let mut reviewed = if resuming {
        let r = existing.unwrap();
        ensure!(
            same_job(&job, &r.job),
            "Job configuration changed during an interrupted reset"
        );
        r
    } else {
        inventory(store, &job).await?
    };
    let _write = STATE_WRITE.lock().unwrap();
    let remaining = current_state(&reviewed)?;
    if !resuming {
        ensure!(
            reviewed
                .files
                .iter()
                .zip(&remaining)
                .all(|(item, current)| item.digest == *current),
            "Local state changed during inspection; preview again"
        );
    }
    // Exclude a newly generated archive id from the token: apply re-inspects all
    // current job/SQL/file state, independently of the client's preview.
    let expected = digest(&serde_json::to_vec(
        &json!({"job":job,"files":reviewed.files,"old_runs":reviewed.old_runs,"remaining":remaining,"resuming":resuming}),
    )?);
    if confirmation.is_none() {
        return Ok(
            json!({"can_apply":true,"preview_token":expected,"job_id":id,"job_name":job.name,"resuming":resuming,"files":reviewed.files.iter().map(|item|item.relative.to_string_lossy()).collect::<Vec<_>>(),"message":"Clears local backup tracking, SQL checkpoints and pending upload pointers. Run history and detailed logs are preserved. Destination backups and all staged backup payloads are preserved. Original local records are archived for recovery. The next run requires a new full backup; it does not start now."}),
        );
    }
    ensure!(
        confirmation == Some("CONFIRM"),
        "Type CONFIRM exactly to reset this job's local backup state"
    );
    ensure!(
        token == Some(expected.as_str()),
        "Job or local recovery state changed; preview and confirm again"
    );
    if !resuming {
        save(&reviewed)?;
    }
    finish(store, &mut reviewed)?;
    Ok(
        json!({"success":true,"job_id":id,"message":"Local backup state reset to day 0. Destination backups and staged backup payloads were preserved. The next run will take a fresh full backup."}),
    )
}
#[cfg(test)]
mod tests;
