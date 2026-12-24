//! Engine-owned, bounded run output. Viewers never own the backup's lifetime.
use anyhow::{ensure, Context};
use pbsgui_ipc::Reply;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

fn default_level() -> String {
    "info".into()
}
const MAX_BYTES: usize = 512 * 1024;
const MAX_ENTRIES: usize = 2000;
const RETAINED: usize = 100;
#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    sequence: u64,
    time: i64,
    kind: String,
    line: String,
    #[serde(default = "default_level")]
    level: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Run {
    job_id: String,
    run_id: String,
    started: i64,
    finished: Option<i64>,
    success: Option<bool>,
    status: String,
    sequence: u64,
    #[serde(default)]
    backup_kind: String,
    #[serde(default)]
    workload_key: String,
    #[serde(default)]
    backup_committed: bool,
    #[serde(default)]
    summary_recorded: bool,
    #[serde(default)]
    details_purged: bool,
    #[serde(default)]
    sizes: Option<pbsgui_ipc::JobRunSizes>,
    #[serde(default)]
    phases: Vec<pbsgui_ipc::JobPhaseTiming>,
    #[serde(default)]
    current_phase: String,
    #[serde(default)]
    current_phase_key: String,
    #[serde(default)]
    phase_plan: Vec<pbsgui_ipc::JobPhaseTiming>,
    #[serde(default)]
    phase_started: i64,
    #[serde(default)]
    destination_kind: String,
    #[serde(default)]
    size_databases: std::collections::BTreeSet<String>,
    entries: VecDeque<Entry>,
    #[serde(skip)]
    bytes: usize,
}
pub struct Logs {
    root: PathBuf,
    runs: Mutex<HashMap<String, Run>>,
    files: Mutex<()>,
}
pub fn logs() -> &'static Logs {
    static LOGS: OnceLock<Logs> = OnceLock::new();
    LOGS.get_or_init(|| Logs::at(crate::config::config_dir().join("job-logs")))
}
impl Logs {
    fn at(root: PathBuf) -> Self {
        Self {
            root,
            runs: Mutex::new(HashMap::new()),
            files: Mutex::new(()),
        }
    }
    fn path(&self, id: &str) -> anyhow::Result<PathBuf> {
        let id = uuid::Uuid::parse_str(id).context("Invalid run identifier")?;
        Ok(self.root.join(format!("{id}.json")))
    }
    fn pointer(&self, job: &str) -> PathBuf {
        self.root
            .join(format!("latest-{:x}.json", Sha256::digest(job.as_bytes())))
    }
    pub fn begin(&self, job: &str, id: &str, started: i64) {
        let mut runs = self.runs.lock().unwrap();
        while runs.len() >= RETAINED {
            let oldest = runs
                .iter()
                .filter(|(_, r)| r.finished.is_some())
                .min_by_key(|(_, r)| r.started)
                .map(|(id, _)| id.clone());
            let Some(oldest) = oldest else { break };
            runs.remove(&oldest);
        }
        runs.insert(
            id.into(),
            Run {
                job_id: job.into(),
                run_id: id.into(),
                started,
                finished: None,
                success: None,
                status: "Starting backup".into(),
                sequence: 0,
                backup_kind: String::new(),
                workload_key: String::new(),
                backup_committed: false,
                summary_recorded: false,
                details_purged: false,
                sizes: None,
                phases: Vec::new(),
                current_phase: "Preparing backup".into(),
                current_phase_key: "prepare".into(),
                phase_plan: Vec::new(),
                phase_started: started,
                destination_kind: String::new(),
                size_databases: Default::default(),
                entries: VecDeque::new(),
                bytes: 0,
            },
        );
        drop(runs);
        self.append(
            id,
            &Reply::Log {
                line: "Backup started.".into(),
            },
        );
        if let Err(error) = self.checkpoint(id).and_then(|_| {
            crate::signed::write_atomic(&self.pointer(job), &crate::signed::serialize(&id)?)
        }) {
            tracing::warn!("Could not persist initial job output: {error:#}");
        }
    }
    pub fn begin_for_job(
        &self,
        job: &pbsgui_ipc::Job,
        kind: crate::backup::SqlRun,
        id: &str,
        started: i64,
    ) {
        self.begin(&job.id, id, started);
        if let Some(run) = self.runs.lock().unwrap().get_mut(id) {
            run.phase_plan = crate::jobruntime::phase_plan(job);
        }
        if let Some(run) = self.runs.lock().unwrap().get_mut(id) {
            run.destination_kind =
                if matches!(job.destination, pbsgui_ipc::JobDestination::Pbs { .. }) {
                    "pbs"
                } else {
                    "folder"
                }
                .into();
        }
        if let Some(run) = self.runs.lock().unwrap().get_mut(id) {
            run.backup_kind = crate::jobruntime::kind(job, kind).into();
            run.workload_key = if crate::jobpause::pauses().resumed(&job.id) {
                String::new()
            } else {
                crate::jobruntime::workload(job)
            };
        }
        let _ = self.checkpoint(id);
    }
    pub fn recovery_full(&self, job: &str) {
        for run in self
            .runs
            .lock()
            .unwrap()
            .values_mut()
            .filter(|r| r.job_id == job && r.finished.is_none())
        {
            run.backup_kind = "sql_recovery_full".into();
        }
    }
    pub fn begin_for_task(
        &self,
        group: &str,
        id: &str,
        started: i64,
        kind: &str,
        workload: &str,
        phases: &[(&str, &str)],
    ) {
        self.begin(group, id, started);
        if let Some(run) = self.runs.lock().unwrap().get_mut(id) {
            run.backup_kind = kind.into();
            run.workload_key = workload.into();
            run.phase_plan = phases
                .iter()
                .map(|(key, name)| pbsgui_ipc::JobPhaseTiming {
                    key: (*key).into(),
                    name: (*name).into(),
                    seconds: 0,
                })
                .collect();
        }
        let _ = self.checkpoint(id);
    }
    pub fn task_phases(&self, id: &str, phases: Vec<pbsgui_ipc::JobPhaseTiming>) {
        if let Some(run) = self.runs.lock().unwrap().get_mut(id) {
            run.phase_plan = phases;
        }
        let _ = self.checkpoint(id);
    }
    pub fn committed(&self, job: &str, stats: &pbs_client::BackupStats) {
        for run in self
            .runs
            .lock()
            .unwrap()
            .values_mut()
            .filter(|run| run.job_id == job && run.finished.is_none())
        {
            run.backup_committed = true;
            if run.sizes.is_none() {
                run.sizes = Some(pbsgui_ipc::JobRunSizes {
                    bytes: stats.bytes,
                    uploaded_bytes: stats.uploaded_bytes,
                    stored_bytes: stats.stored_bytes,
                    destination_kind: run.destination_kind.clone(),
                    ..Default::default()
                });
            }
        }
    }
    pub fn database_committed(&self, job: &str, database: &str, stats: &pbs_client::BackupStats) {
        for run in self
            .runs
            .lock()
            .unwrap()
            .values_mut()
            .filter(|r| r.job_id == job && r.finished.is_none())
        {
            let key = format!("{:x}", Sha256::digest(database.as_bytes()));
            if !run.size_databases.insert(key) {
                continue;
            }
            let size = run.sizes.get_or_insert_with(|| pbsgui_ipc::JobRunSizes {
                destination_kind: run.destination_kind.clone(),
                ..Default::default()
            });
            size.bytes = size.bytes.saturating_add(stats.bytes);
            size.uploaded_bytes = size.uploaded_bytes.saturating_add(stats.uploaded_bytes);
            size.stored_bytes = size.stored_bytes.saturating_add(stats.stored_bytes);
            size.committed_databases = size.committed_databases.saturating_add(1);
        }
    }
    fn end_phase(run: &mut Run, now: i64) {
        if !run.current_phase.is_empty() && run.phase_started > 0 {
            let key = run.current_phase_key.clone();
            let seconds = now.saturating_sub(run.phase_started).max(0) as u64;
            if let Some(phase) = run.phases.iter_mut().find(|p| p.key == key) {
                phase.seconds = phase.seconds.saturating_add(seconds);
            } else if run.phases.len() < 32 {
                let name = run
                    .phase_plan
                    .iter()
                    .find(|p| p.key == key)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| run.current_phase.clone());
                run.phases
                    .push(pbsgui_ipc::JobPhaseTiming { key, name, seconds });
            }
        }
        run.phase_started = now;
    }
    pub fn phase(&self, job: &str, key: &str, name: &str) {
        let now = crate::config::unix_now();
        for run in self
            .runs
            .lock()
            .unwrap()
            .values_mut()
            .filter(|r| r.job_id == job && r.finished.is_none())
        {
            if run.current_phase_key != key {
                Self::end_phase(run, now);
                run.current_phase_key = key.chars().take(160).collect();
                run.current_phase = name.chars().take(160).collect();
            }
        }
    }
    pub fn timing(&self, job: &str, id: &str) -> anyhow::Result<Option<pbsgui_ipc::JobRunTiming>> {
        let mut run = if let Some(run) = self.runs.lock().unwrap().get(id).cloned() {
            run
        } else {
            let bytes = std::fs::read(self.path(id)?)?;
            ensure!(bytes.len() <= 2 * 1024 * 1024, "Run output is too large");
            crate::signed::deserialize(&bytes)?
        };
        ensure!(run.job_id == job, "Run timing belongs to another job");
        if let Some(size) = &mut run.sizes {
            size.partial = !run.backup_committed;
        }
        Ok(run.finished.map(|finished| pbsgui_ipc::JobRunTiming {
            started: run.started,
            duration_seconds: finished.saturating_sub(run.started).max(0) as u64,
            backup_kind: run.backup_kind,
            workload_key: run.workload_key,
            success: run.success == Some(true),
            backup_committed: run.backup_committed,
            sizes: run.sizes,
            phases: run.phases,
        }))
    }
    pub fn summary_recorded(&self, id: &str) {
        let found = if let Some(run) = self.runs.lock().unwrap().get_mut(id) {
            run.summary_recorded = true;
            true
        } else {
            false
        };
        if !found {
            return;
        }
        if let Err(error) = self.checkpoint(id) {
            tracing::warn!("Could not mark retained run summary: {error}");
        }
    }
    pub fn append(&self, id: &str, reply: &Reply) {
        let mut runs = self.runs.lock().unwrap();
        let Some(run) = runs.get_mut(id).filter(|r| r.finished.is_none()) else {
            return;
        };
        let (kind, line) = match reply {
            Reply::Log { line } => ("log", line),
            Reply::Progress { message, .. } => ("progress", message),
            _ => return,
        };
        if matches!(reply, Reply::Progress { .. }) {
            run.status = line.chars().take(4096).collect();
        }
        Self::push(run, kind, line);
    }
    fn push(run: &mut Run, kind: &str, line: &str) {
        if run
            .entries
            .back()
            .is_some_and(|previous| previous.line.trim() == line.trim())
        {
            return;
        }
        let line: String = line.chars().take(4096).collect();
        run.sequence += 1;
        run.status = line.clone();
        run.bytes += line.len() + 96;
        let lower = line.to_ascii_lowercase();
        let level = if lower.starts_with("failed:") || lower.starts_with("error") {
            "error"
        } else if lower.starts_with("warning") || lower.starts_with("cancelled") {
            "warning"
        } else {
            "info"
        };
        let kind = if kind == "log"
            && (lower.starts_with("sql progress") || lower.starts_with("progress:"))
        {
            "progress"
        } else {
            kind
        };
        let time = crate::config::unix_now();
        crate::logging::enqueue(&run.job_id, &run.run_id, time, kind, level, &line);
        run.entries.push_back(Entry {
            sequence: run.sequence,
            time,
            kind: kind.into(),
            level: level.into(),
            line,
        });
        while run.entries.len() > MAX_ENTRIES || run.bytes > MAX_BYTES {
            if let Some(entry) = run.entries.pop_front() {
                run.bytes = run.bytes.saturating_sub(entry.line.len() + 96);
            }
        }
    }
    pub fn finish(&self, id: &str, status: &str, success: bool) {
        let mut runs = self.runs.lock().unwrap();
        let Some(run) = runs.get_mut(id).filter(|r| r.finished.is_none()) else {
            return;
        };
        Self::end_phase(run, crate::config::unix_now());
        let prefix = if status.starts_with("paused:") {
            "PAUSED"
        } else if status == "cancelled" {
            "CANCELLED"
        } else if success {
            "OK"
        } else {
            "FAILED"
        };
        Self::push(run, "finished", &format!("{prefix}: {status}"));
        run.status = status.chars().take(4096).collect();
        run.success = Some(success);
        run.finished = Some(crate::config::unix_now());
        drop(runs);
        if let Err(error) = self.checkpoint(id) {
            tracing::warn!("Could not retain completed job output: {error:#}");
        }
    }
    pub fn interrupt(&self, id: &str) {
        self.finish(
            id,
            "Interrupted: run ended without a completion result",
            false,
        );
    }
    pub fn checkpoint(&self, id: &str) -> anyhow::Result<()> {
        let _files = self.files.lock().unwrap();
        let run = self
            .runs
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .context("Run output is unavailable")?;
        if run.details_purged {
            return Ok(());
        }
        crate::signed::write_atomic(&self.path(id)?, &crate::signed::serialize(&run)?)
    }
    pub fn cleanup_detailed(
        &self,
        policy: &crate::logging::Retention,
        job: Option<&str>,
        purge: bool,
        known: &std::collections::HashSet<String>,
    ) -> anyhow::Result<serde_json::Value> {
        struct File {
            path: PathBuf,
            id: String,
            job: String,
            time: i64,
            bytes: u64,
            eligible: bool,
            remove: bool,
        }
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(
                    serde_json::json!({"removed":0,"bytes_removed":0,"skipped":0,"message":"No detailed logs to clean up"}),
                )
            }
            Err(e) => return Err(e.into()),
        };
        let mut files = Vec::new();
        let mut skipped = 0;
        let now = crate::config::unix_now();
        for entry in entries.take(10_000) {
            let entry = entry?;
            let path = entry.path();
            let Some(id) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|id| uuid::Uuid::parse_str(id).is_ok())
            else {
                continue;
            };
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if crate::sql::native::no_reparse(&path).is_err() {
                skipped += 1;
                continue;
            }
            let meta = entry.metadata()?;
            if !meta.is_file() || meta.len() > 2 * 1024 * 1024 {
                skipped += 1;
                continue;
            }
            let bytes = std::fs::read(&path)?;
            let envelope: serde_json::Value = match serde_json::from_slice(&bytes) {
                Ok(v) => v,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            if envelope.get("mac").is_none() || envelope.get("data").is_none() {
                skipped += 1;
                continue;
            }
            let run: Run = match crate::signed::deserialize(&bytes) {
                Ok(run) => run,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            if run.run_id != id {
                skipped += 1;
                continue;
            }
            let live = self
                .runs
                .lock()
                .unwrap()
                .get(id)
                .is_some_and(|r| r.finished.is_none());
            let eligible =
                !live && run.finished.is_some() && (run.summary_recorded || known.contains(id));
            files.push(File {
                path: path.clone(),
                id: id.into(),
                job: run.job_id,
                time: run.finished.unwrap_or(run.started),
                bytes: meta.len(),
                eligible,
                remove: false,
            });
        }
        files.sort_by_key(|f| std::cmp::Reverse(f.time));
        let mut counts = std::collections::HashMap::<String, usize>::new();
        for file in &mut files {
            if !file.eligible || job.is_some_and(|job| file.job != job) {
                continue;
            }
            let count = counts.entry(file.job.clone()).or_default();
            *count += 1;
            file.remove = purge
                || *count > policy.keep_per_job
                || now.saturating_sub(file.time) > i64::from(policy.days) * 86400;
        }
        let limit = policy.max_total_mib * 1024 * 1024;
        let mut remaining = files
            .iter()
            .filter(|f| !f.remove)
            .map(|f| f.bytes)
            .sum::<u64>();
        files.sort_by_key(|f| f.time);
        for file in &mut files {
            if remaining > limit
                && file.eligible
                && !file.remove
                && job.is_none_or(|job| file.job == job)
            {
                file.remove = true;
                remaining = remaining.saturating_sub(file.bytes);
            }
        }
        let mut removed = 0;
        let mut bytes_removed = 0;
        for file in files.iter().filter(|f| f.remove) {
            let _files = self.files.lock().unwrap();
            if self
                .runs
                .lock()
                .unwrap()
                .get(&file.id)
                .is_some_and(|r| r.finished.is_none())
            {
                continue;
            }
            crate::sql::native::no_reparse(&file.path)?;
            match std::fs::remove_file(&file.path) {
                Ok(()) => {
                    removed += 1;
                    bytes_removed += file.bytes;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            if let Some(run) = self.runs.lock().unwrap().get_mut(&file.id) {
                run.entries.clear();
                run.bytes = 0;
                run.details_purged = true;
            }
        }
        skipped += files.iter().filter(|f| !f.eligible).count();
        Ok(
            serde_json::json!({"removed":removed,"bytes_removed":bytes_removed,"skipped":skipped,"remaining_bytes":remaining,"at":now,"message":format!("Removed {removed} completed detailed log file(s). Run history and outcomes were preserved; active or unreconciled logs were skipped.")}),
        )
    }
    pub fn view(
        &self,
        job: &str,
        id: Option<&str>,
        after: u64,
    ) -> anyhow::Result<serde_json::Value> {
        let id = match id {
            Some(id) => id.to_owned(),
            None => match std::fs::read(self.pointer(job)) {
                Ok(bytes) => crate::signed::deserialize::<String>(&bytes)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(
                        serde_json::json!({"job_id":job,"run_id":null,"entries":[],"running":false,"next_sequence":after,"unavailable":true,"status":"No saved run output. Older versions did not retain logs; new runs record output in the engine."}),
                    )
                }
                Err(e) => return Err(e.into()),
            },
        };
        let cached = self.runs.lock().unwrap().get(&id).cloned();
        let live = cached.is_some();
        let mut run: Run = match cached {
            Some(run) => run,
            None => {
                let bytes = match std::fs::read(self.path(&id)?) {
                    Ok(bytes) => bytes,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        return Ok(
                            serde_json::json!({"job_id":job,"run_id":id,"purged":true,"entries":[],"running":false,"next_sequence":after,"has_more":false,"status":"Detailed logs were purged"}),
                        )
                    }
                    Err(error) => return Err(error.into()),
                };
                ensure!(
                    bytes.len() <= 2 * 1024 * 1024,
                    "Run output exceeds its limit"
                );
                crate::signed::deserialize(&bytes)?
            }
        };
        ensure!(run.job_id == job, "This run belongs to a different job");
        let interrupted = !live && run.finished.is_none();
        if interrupted {
            run.finished = Some(run.started);
            run.success = Some(false);
            run.status =
                "Interrupted: engine restarted before the run recorded a final result".into();
        }
        if run.details_purged {
            run.entries.clear();
        }
        let first = run.entries.front().map_or(run.sequence + 1, |e| e.sequence);
        let entries: Vec<_> = run
            .entries
            .iter()
            .filter(|e| e.sequence > after)
            .take(250)
            .cloned()
            .collect();
        let next = entries.last().map_or(after, |e| e.sequence);
        Ok(
            serde_json::json!({"job_id":job,"run_id":id,"interrupted":interrupted,"backup_kind":run.backup_kind,"workload_key":run.workload_key,"phase":{"key":run.current_phase_key,"name":run.current_phase,"started":run.phase_started,"index":run.phase_plan.iter().position(|p|p.key==run.current_phase_key).map(|n|n+1),"total":run.phase_plan.len()},"purged":run.details_purged,"started":run.started,"finished":run.finished,"running":run.finished.is_none(),"success":run.success,"status":run.status,"entries":entries,"first_sequence":first,"next_sequence":next,"has_more":!run.details_purged&&next<run.sequence,"truncated":after.saturating_add(1)<first}),
        )
    }
}

/// Drain independently of the viewer. A full viewer channel must never stall SQL/PBS.
pub async fn collect(
    id: String,
    job: String,
    mut source: tokio::sync::mpsc::Receiver<Reply>,
    viewer: tokio::sync::mpsc::Sender<Reply>,
    stop: tokio_util::sync::CancellationToken,
) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(10));
    loop {
        let reply = tokio::select! {
            biased;
            _=stop.cancelled()=>{source.close();break;},
            reply=source.recv()=>match reply {Some(reply)=>reply,None=>break},
            _=tick.tick()=>{let _=logs().checkpoint(&id);continue;},
        };
        record_and_forward(&id, &job, reply, &viewer);
    }
    source.close();
    while let Ok(reply) = source.try_recv() {
        record_and_forward(&id, &job, reply, &viewer);
    }
}
fn record_and_forward(
    id: &str,
    job: &str,
    reply: Reply,
    viewer: &tokio::sync::mpsc::Sender<Reply>,
) {
    logs().append(id, &reply);
    crate::backup::observe_event(job, &reply);
    let _ = viewer.try_send(reply);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn heartbeats_do_not_create_log_entries_and_changed_phases_are_not_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let logs = Logs::at(dir.path().into());
        let id = uuid::Uuid::new_v4().to_string();
        logs.begin("job", &id, 1);
        for _ in 0..10 {
            logs.append(
                &id,
                &Reply::Heartbeat {
                    fraction: 0.5,
                    message: "Still executing".into(),
                },
            );
        }
        for line in ["Backup phase", "Backup phase", "Upload phase"] {
            logs.append(
                &id,
                &Reply::Progress {
                    fraction: 0.5,
                    message: line.into(),
                },
            );
        }
        let view = logs.view("job", Some(&id), 0).unwrap();
        let entries = view["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().all(|e| e["line"] != "Still executing"));
        assert_eq!(entries[2]["line"], "Upload phase");
    }
    #[tokio::test]
    async fn slow_viewers_and_surviving_senders_never_block_the_backup_or_completion() {
        let id = uuid::Uuid::new_v4().to_string();
        logs().begin("slow-viewer", &id, 1);
        let (send, receive) = tokio::sync::mpsc::channel(64);
        let (viewer, _unread_viewer) = tokio::sync::mpsc::channel(1);
        let stop = tokio_util::sync::CancellationToken::new();
        let collector = tokio::spawn(collect(
            id.clone(),
            "slow-viewer".into(),
            receive,
            viewer,
            stop.clone(),
        ));
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            for index in 0..1000 {
                send.send(Reply::Log {
                    line: format!("output {index}"),
                })
                .await
                .unwrap();
            }
        })
        .await
        .expect("a viewer must not backpressure backup output");
        // Keep send alive to reproduce an old progress callback surviving its run.
        stop.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(2), collector)
            .await
            .unwrap()
            .unwrap();
        assert!(send.is_closed());
        logs().finish(&id, "fixture failure", false);
        let output = logs().view("slow-viewer", Some(&id), 999).unwrap();
        assert_eq!(output["running"], false);
        assert_eq!(output["status"], "fixture failure");
    }
    #[test]
    fn output_is_bounded_pageable_persistent_and_bound_to_its_job() {
        let dir = tempfile::tempdir().unwrap();
        let logs = Logs::at(dir.path().into());
        let id = uuid::Uuid::new_v4().to_string();
        logs.begin("job/../one", &id, 1);
        for i in 0..2200 {
            logs.append(
                &id,
                &Reply::Log {
                    line: format!("entry {i} {}", "x".repeat(300)),
                },
            );
        }
        let view = logs.view("job/../one", Some(&id), 0).unwrap();
        assert_eq!(view["entries"].as_array().unwrap().len(), 250);
        assert_eq!(view["truncated"], true);
        assert!(logs.view("other", Some(&id), 0).is_err());
        assert!(logs.view("job/../one", Some("../users"), 0).is_err());
        logs.finish(&id, "cancelled", false);
        let reopened = Logs::at(dir.path().into());
        let view = reopened.view("job/../one", None, 2100).unwrap();
        assert_eq!(view["status"], "cancelled");
        assert_eq!(view["running"], false);
        assert!(view["entries"].as_array().unwrap().last().unwrap()["line"]
            .as_str()
            .unwrap()
            .starts_with("CANCELLED:"));
    }
    #[test]
    fn unfinished_output_is_interrupted_after_restart() {
        let dir = tempfile::tempdir().unwrap();
        let logs = Logs::at(dir.path().into());
        let id = uuid::Uuid::new_v4().to_string();
        logs.begin("job", &id, 1);
        assert_eq!(logs.view("job", Some(&id), 0).unwrap()["running"], true);
        let restarted = Logs::at(dir.path().into());
        let view = restarted.view("job", Some(&id), 0).unwrap();
        assert_eq!(view["running"], false);
        assert!(view["status"].as_str().unwrap().starts_with("Interrupted:"));
    }
    #[test]
    fn cleanup_removes_only_completed_details_and_keeps_outcomes_and_active_or_unreconciled_runs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("job-logs");
        let logs = Logs::at(root.clone());
        let done = uuid::Uuid::new_v4().to_string();
        let active = uuid::Uuid::new_v4().to_string();
        let unrecorded = uuid::Uuid::new_v4().to_string();
        let other = uuid::Uuid::new_v4().to_string();
        logs.begin("job-one", &done, 1);
        logs.finish(&done, "SQL backup failed", false);
        logs.begin("job-one", &active, 2);
        logs.begin("job-one", &unrecorded, 3);
        logs.finish(&unrecorded, "not recorded yet", true);
        logs.begin("job-two", &other, 4);
        logs.finish(&other, "ok", true);
        let store_path = dir.path().join("jobs.json");
        crate::jobhistory::record_with_timing(
            &store_path,
            "job-one",
            123,
            "SQL backup failed",
            Some(done.clone()),
            Some(pbsgui_ipc::JobRunTiming {
                duration_seconds: 42,
                ..Default::default()
            }),
        )
        .unwrap();
        let before = crate::jobhistory::list(&store_path, "job-one").unwrap();
        let sentinel = root.join("backup.bak");
        std::fs::write(&sentinel, b"staged payload remains").unwrap();
        let known = [done.clone(), other.clone()].into_iter().collect();
        let report = logs
            .cleanup_detailed(
                &crate::logging::Retention::default(),
                Some("job-one"),
                true,
                &known,
            )
            .unwrap();
        assert_eq!(report["removed"], 1);
        logs.checkpoint(&done).unwrap();
        assert!(!logs.path(&done).unwrap().exists());
        for id in [&active, &unrecorded, &other] {
            assert!(logs.path(id).unwrap().exists());
        }
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"staged payload remains");
        assert_eq!(
            crate::jobhistory::list(&store_path, "job-one").unwrap(),
            before
        );
        let view = logs.view("job-one", Some(&done), 0).unwrap();
        assert_eq!(view["purged"], true);
        assert_eq!(view["has_more"], false);
        assert!(view["entries"].as_array().unwrap().is_empty());
        let reopened = Logs::at(root);
        let mut view = reopened.view("job-one", Some(&done), 0).unwrap();
        crate::jobruntime::enrich(&mut view, &before, 200);
        assert_eq!(view["status"], "SQL backup failed");
        assert_eq!(view["timing"]["elapsed_seconds"], 42);
    }
    #[test]
    fn retention_count_and_age_cleanup_do_not_clear_history_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let logs = Logs::at(dir.path().into());
        let mut ids = Vec::new();
        for n in 0..3 {
            let id = uuid::Uuid::new_v4().to_string();
            logs.begin("job", &id, 1);
            logs.finish(&id, "ok", true);
            logs.runs.lock().unwrap().get_mut(&id).unwrap().finished =
                Some(crate::config::unix_now() - n * 10);
            logs.checkpoint(&id).unwrap();
            ids.push(id);
        }
        let known = ids.iter().cloned().collect();
        let policy = crate::logging::Retention {
            keep_per_job: 1,
            ..Default::default()
        };
        let result = logs.cleanup_detailed(&policy, None, false, &known).unwrap();
        assert_eq!(result["removed"], 2);
        assert!(logs.path(&ids[0]).unwrap().exists());
        logs.runs.lock().unwrap().get_mut(&ids[0]).unwrap().finished =
            Some(crate::config::unix_now() - 40 * 86400);
        logs.checkpoint(&ids[0]).unwrap();
        let result = logs.cleanup_detailed(&policy, None, false, &known).unwrap();
        assert_eq!(result["removed"], 1);
    }
}
