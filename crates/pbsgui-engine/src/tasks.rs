//! Durable task summaries; detailed output shares the normal retained run log.
use anyhow::{ensure, Context};
use pbsgui_ipc::{JobRunRecord, Reply, RunningJob, TaskQuery};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub group: String,
    pub kind: String,
    pub name: String,
    pub source_job: Option<String>,
    pub started: i64,
    pub finished: Option<i64>,
    pub outcome: String,
    pub message: String,
    #[serde(default)]
    pub recovery: Option<Value>,
    #[serde(default)]
    pub timing: Option<pbsgui_ipc::JobRunTiming>,
    #[serde(default)]
    pub fraction: f32,
}
static ACTIVE: OnceLock<Mutex<HashMap<String, Record>>> = OnceLock::new();
static WRITE: Mutex<()> = Mutex::new(());
fn active() -> &'static Mutex<HashMap<String, Record>> {
    ACTIVE.get_or_init(Default::default)
}
fn path() -> std::path::PathBuf {
    crate::config::config_dir().join("task-history.json")
}
fn records() -> anyhow::Result<Vec<Record>> {
    records_at(&path())
}
fn records_at(path: &std::path::Path) -> anyhow::Result<Vec<Record>> {
    match std::fs::read(path) {
        Ok(bytes) => {
            ensure!(
                bytes.len() <= 16 * 1024 * 1024,
                "Task history exceeds its size limit"
            );
            crate::signed::deserialize(&bytes)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}
fn persist(record: &Record) -> anyhow::Result<()> {
    persist_at(record, &path())
}
fn persist_at(record: &Record, target: &std::path::Path) -> anyhow::Result<()> {
    let _guard = WRITE.lock().unwrap();
    let mut rows = records_at(target)?;
    rows.retain(|r| r.id != record.id);
    rows.insert(0, record.clone());
    // Never discard interrupted restore recovery pointers to satisfy a history cap.
    let mut ordinary = 0usize;
    rows.retain(|r| {
        if r.recovery.is_some() || r.finished.is_none() {
            true
        } else {
            ordinary += 1;
            ordinary <= 10000
        }
    });
    let bytes = crate::signed::serialize(&rows)?;
    ensure!(
        bytes.len() <= 16 * 1024 * 1024,
        "Task history exceeds its size limit"
    );
    crate::signed::write_atomic(target, &bytes)
}
pub fn contains(group: &str) -> bool {
    records().is_ok_and(|rows| rows.iter().any(|r| r.group == group))
}
pub fn history(group: &str) -> anyhow::Result<Vec<JobRunRecord>> {
    let rows = records()?;
    let record = rows
        .iter()
        .find(|r| r.group == group)
        .context("Task not found")?;
    Ok(rows
        .iter()
        .filter(|r| r.kind == record.kind && r.name == record.name)
        .map(|r| JobRunRecord {
            finished: r.finished.unwrap_or(r.started),
            status: r.message.clone(),
            run_id: Some(r.id.clone()),
            timing: r.timing.clone(),
        })
        .collect())
}
pub fn running() -> Vec<RunningJob> {
    active()
        .lock()
        .unwrap()
        .values()
        .map(|r| RunningJob {
            name: Some(r.name.clone()),
            job_id: r.group.clone(),
            run_id: r.id.clone(),
            started: r.started,
            fraction: r.fraction,
            message: r.message.clone(),
            timing: None,
            phase: None,
        })
        .collect()
}
pub fn observe(group: &str, reply: &Reply) {
    if let Some(record) = active()
        .lock()
        .unwrap()
        .values_mut()
        .find(|r| r.group == group)
    {
        match reply {
            Reply::Finished { success, message } => {
                record.outcome = if *success { "success" } else { "failed" }.into();
                record.message = message.chars().take(4096).collect();
            }
            Reply::Error { message } => {
                record.outcome = "failed".into();
                record.message = message.chars().take(4096).collect();
            }
            Reply::Log { line } => record.message = line.chars().take(4096).collect(),
            Reply::Progress {
                fraction, message, ..
            }
            | Reply::Heartbeat { fraction, message } => {
                record.fraction = fraction.clamp(0.0, 1.0);
                record.message = message.chars().take(4096).collect();
            }
            _ => {}
        }
    }
}
pub fn external_event(group: &str, reply: &Reply) {
    let id = active()
        .lock()
        .unwrap()
        .values()
        .find(|r| r.group == group)
        .map(|r| r.id.clone());
    if let Some(id) = id {
        observe(group, reply);
        crate::joblog::logs().append(&id, reply);
    }
}
pub struct Run {
    pub record: Record,
    pub events: mpsc::Sender<Reply>,
    done: bool,
}
impl Run {
    pub fn begin(
        kind: &str,
        name: &str,
        source_job: Option<String>,
        workload: &str,
        phases: &[(&str, &str)],
        events: mpsc::Sender<Reply>,
    ) -> anyhow::Result<Self> {
        let id = uuid::Uuid::new_v4().to_string();
        let group = format!("task:{id}");
        let record = Record {
            id: id.clone(),
            group: group.clone(),
            kind: kind.into(),
            name: name.into(),
            source_job,
            started: crate::config::unix_now(),
            finished: None,
            outcome: "running".into(),
            message: "Preparing task".into(),
            recovery: None,
            timing: None,
            fraction: 0.0,
        };
        persist(&record)?;
        crate::joblog::logs().begin_for_task(&group, &id, record.started, kind, workload, phases);
        active().lock().unwrap().insert(id.clone(), record.clone());
        let checkpoint_id = id.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(10));
            loop {
                tick.tick().await;
                if !active().lock().unwrap().contains_key(&checkpoint_id) {
                    break;
                }
                let _ = crate::joblog::logs().checkpoint(&checkpoint_id);
            }
        });
        let run = Self {
            record,
            events,
            done: false,
        };
        run.emit(Reply::Accepted {
            job_id: group,
            run_id: Some(id),
            started: Some(run.record.started),
        });
        Ok(run)
    }
    pub fn emit(&self, reply: Reply) {
        observe(&self.record.group, &reply);
        crate::joblog::logs().append(&self.record.id, &reply);
        let _ = self.events.try_send(reply);
    }
    pub fn stage(&self, key: &str, name: &str) {
        crate::joblog::logs().phase(&self.record.group, key, name);
        self.emit(Reply::Heartbeat {
            fraction: 0.0,
            message: name.into(),
        });
        self.emit(Reply::Log { line: name.into() });
    }
    pub fn recovery(&mut self, value: Value) -> anyhow::Result<()> {
        self.record.recovery = Some(value);
        persist(&self.record)?;
        if let Some(active) = active().lock().unwrap().get_mut(&self.record.id) {
            active.recovery = self.record.recovery.clone();
        }
        Ok(())
    }
    pub fn responder(&self) -> pbsgui_ipc::Responder {
        pbsgui_ipc::Responder::from_writer(EventWriter {
            group: self.record.group.clone(),
            id: self.record.id.clone(),
            events: self.events.clone(),
            pending: vec![],
        })
    }
    pub fn finish(mut self, success: bool, message: &str) -> anyhow::Result<()> {
        self.record.finished = Some(crate::config::unix_now());
        self.record.outcome = if success {
            if message.starts_with("warning:") {
                "warning"
            } else {
                "success"
            }
        } else {
            "failed"
        }
        .into();
        self.record.message = message.chars().take(4096).collect();
        crate::joblog::logs().finish(&self.record.id, message, success);
        self.record.timing = crate::joblog::logs()
            .timing(&self.record.group, &self.record.id)
            .ok()
            .flatten();
        if let Err(error) = persist(&self.record) {
            self.emit(Reply::Error { message: format!("Task completed, but its outcome could not be retained: {error:#}. Inspect the retained recovery record before retrying") });
            return Err(error);
        }
        crate::joblog::logs().summary_recorded(&self.record.id);
        active().lock().unwrap().remove(&self.record.id);
        self.done = true;
        let events = self.events.clone();
        let reply = Reply::Finished {
            success,
            message: message.into(),
        };
        tokio::spawn(async move {
            let _ = events.send(reply).await;
        });
        Ok(())
    }
}
impl Drop for Run {
    fn drop(&mut self) {
        if !self.done {
            active().lock().unwrap().remove(&self.record.id);
            self.record.outcome = "interrupted".into();
            self.record.finished = Some(crate::config::unix_now());
            self.record.message =
                "Task interrupted; inspect its retained recovery information before retrying"
                    .into();
            crate::joblog::logs().interrupt(&self.record.id);
            if persist(&self.record).is_ok() {
                crate::joblog::logs().summary_recorded(&self.record.id);
            }
        }
    }
}
struct EventWriter {
    group: String,
    id: String,
    events: mpsc::Sender<Reply>,
    pending: Vec<u8>,
}
impl tokio::io::AsyncWrite for EventWriter {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        if self.pending.len() + buf.len() > 1024 * 1024 {
            return std::task::Poll::Ready(Err(std::io::Error::other(
                "Task event exceeds its size limit",
            )));
        }
        self.pending.extend_from_slice(buf);
        while let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
            let line = self.pending.drain(..=end).collect::<Vec<_>>();
            if let Ok(reply) = serde_json::from_slice::<Reply>(&line) {
                if matches!(reply, Reply::Accepted { .. }) {
                    continue;
                }
                observe(&self.group, &reply);
                if matches!(reply, Reply::Finished { .. } | Reply::Error { .. }) {
                    continue;
                }
                crate::joblog::logs().append(&self.id, &reply);
                let _ = self.events.try_send(reply);
            }
        }
        std::task::Poll::Ready(Ok(buf.len()))
    }
    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }
    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }
}
pub async fn track<F, Fut>(
    kind: &str,
    name: String,
    source_job: Option<String>,
    mut viewer: pbsgui_ipc::Responder,
    action: F,
) where
    F: FnOnce(pbsgui_ipc::Responder) -> Fut + Send,
    Fut: std::future::Future<Output = ()> + Send,
{
    let (events, mut receiver) = mpsc::channel(128);
    let workload = format!("{}:{:?}:{name}", kind, source_job);
    let run = match Run::begin(
        kind,
        &name,
        source_job,
        &workload,
        &[
            ("prepare", "Prepare"),
            ("operation", "Transfer and restore"),
            ("finish", "Finalize"),
        ],
        events,
    ) {
        Ok(run) => run,
        Err(error) => {
            let _ = viewer
                .send(&Reply::Error {
                    message: format!("Cannot record task history: {error:#}"),
                })
                .await;
            return;
        }
    };
    let forward = tokio::spawn(async move {
        let mut connected = true;
        while let Some(reply) = receiver.recv().await {
            if connected
                && !matches!(
                    tokio::time::timeout(std::time::Duration::from_secs(2), viewer.send(&reply))
                        .await,
                    Ok(Ok(()))
                )
            {
                connected = false;
            }
        }
    });
    run.stage("operation", "Running the requested transfer or restore");
    action(run.responder()).await;
    let outcome = active().lock().unwrap().get(&run.record.id).cloned();
    let (success, message) = outcome
        .map(|r| (r.outcome == "success", r.message))
        .unwrap_or((false, "Task ended without a retained outcome".into()));
    let _ = run.finish(success, &message);
    let _ = forward.await;
}
fn outcome(status: &str) -> &'static str {
    if status.starts_with("warning") {
        "warning"
    } else if status.contains("cancelled") {
        "cancelled"
    } else if status == "ok" || status == "no-change" || status.starts_with("Created/uploaded") {
        if status.contains("ERROR") || status.contains("need attention") {
            "failed"
        } else {
            "success"
        }
    } else if status.starts_with("paused") {
        "paused"
    } else {
        "failed"
    }
}
fn record_outcome(run: &JobRunRecord) -> &'static str {
    let summary = outcome(&run.status);
    if matches!(summary, "warning" | "cancelled" | "paused") {
        return summary;
    }
    run.timing
        .as_ref()
        .map(|t| if t.success { "success" } else { "failed" })
        .unwrap_or(summary)
}
pub fn page(store: &crate::jobstore::JobStore, query: &TaskQuery) -> anyhow::Result<Value> {
    let live = active().lock().unwrap().clone();
    let mut rows = records()?;
    for row in &mut rows {
        if let Some(active) = live.get(&row.id) {
            row.clone_from(active);
        } else if row.finished.is_none() {
            row.outcome = "interrupted".into();
            row.message = "Interrupted by engine restart; recovery information was retained".into();
        }
    }
    let mut seen = rows
        .iter()
        .map(|r| r.id.clone())
        .collect::<std::collections::HashSet<_>>();
    let mut jobs = store.list();
    jobs.extend(crate::jobmaintenance::archived()?);
    for job in jobs {
        let history = if store.get(&job.id).is_some() {
            store.history(&job.id)?
        } else {
            store.archived_history(&job.id)?
        };
        for run in history {
            let id = run
                .run_id
                .clone()
                .unwrap_or_else(|| format!("legacy:{}:{}", job.id, run.finished));
            if !seen.insert(id.clone()) {
                continue;
            }
            let outcome = record_outcome(&run).to_owned();
            rows.push(Record {
                id,
                group: job.id.clone(),
                kind: "backup".into(),
                name: job.name.clone(),
                source_job: Some(job.id.clone()),
                started: run
                    .timing
                    .as_ref()
                    .map(|t| t.started)
                    .unwrap_or(run.finished),
                finished: Some(run.finished),
                outcome,
                message: run.status,
                recovery: None,
                timing: run.timing,
                fraction: 1.0,
            });
        }
    }
    for run in crate::backup::running_snapshot() {
        if !seen.insert(run.run_id.clone()) {
            continue;
        }
        rows.push(Record {
            id: run.run_id,
            group: run.job_id.clone(),
            kind: "backup".into(),
            name: store
                .get(&run.job_id)
                .map(|j| j.name)
                .unwrap_or(run.job_id.clone()),
            source_job: Some(run.job_id),
            started: run.started,
            finished: None,
            outcome: "running".into(),
            message: run.message,
            recovery: None,
            timing: None,
            fraction: run.fraction,
        });
    }
    Ok(filtered_page(rows, query))
}
fn filtered_page(mut rows: Vec<Record>, query: &TaskQuery) -> Value {
    let search = query
        .search
        .chars()
        .take(256)
        .collect::<String>()
        .to_lowercase();
    rows.retain(|r| {
        (search.is_empty()
            || format!("{} {} {} {}", r.name, r.kind, r.message, r.id)
                .to_lowercase()
                .contains(&search))
            && query
                .kind
                .as_deref()
                .is_none_or(|k| k.is_empty() || r.kind == k)
            && query
                .outcome
                .as_deref()
                .is_none_or(|s| s.is_empty() || r.outcome == s)
            && query.from.is_none_or(|t| r.started >= t)
            && query.to.is_none_or(|t| r.started <= t)
    });
    rows.sort_by(|a, b| b.started.cmp(&a.started).then_with(|| b.id.cmp(&a.id)));
    let total = rows.len();
    let size = query.page_size.clamp(1, 25);
    let size = if query.page_size == 0 { 25 } else { size };
    let page = query.page.min(total.saturating_sub(1) / size);
    let rows = rows
        .into_iter()
        .skip(page * size)
        .take(size)
        .collect::<Vec<_>>();
    json!({"rows":rows,"total":total,"page":page,"page_size":size})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_recovery_records_survive_reload_and_corruption_cannot_replace_them() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("task-history.json");
        let mut record = Record {
            id: "fixture".into(),
            group: "task:fixture".into(),
            kind: "sql_restore".into(),
            name: "Restore Orders".into(),
            source_job: None,
            started: 1,
            finished: None,
            outcome: "running".into(),
            message: "Safety copy verified".into(),
            recovery: Some(json!({"safety_file":"B:\\Safety\\fixture.bak","verified":true})),
            timing: None,
            fraction: 0.0,
        };
        persist_at(&record, &path).unwrap();
        assert_eq!(records_at(&path).unwrap()[0].recovery, record.recovery);
        record.finished = Some(10);
        record.outcome = "failed".into();
        record.message = "Automatic recovery needs inspection".into();
        persist_at(&record, &path).unwrap();
        let reloaded = records_at(&path).unwrap();
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded[0].outcome, "failed");
        assert_eq!(reloaded[0].recovery, record.recovery);
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[0] = b'!';
        std::fs::write(&path, &bytes).unwrap();
        assert!(persist_at(&record, &path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    #[test]
    fn task_history_filters_before_paginating_and_caps_pages() {
        let rows = (0..61)
            .map(|n| Record {
                id: n.to_string(),
                group: n.to_string(),
                kind: "restore".into(),
                name: if n % 2 == 0 { "Orders" } else { "Other" }.into(),
                source_job: None,
                started: n,
                finished: Some(n + 1),
                outcome: if n % 3 == 0 { "failed" } else { "success" }.into(),
                message: "result".into(),
                recovery: None,
                timing: None,
                fraction: 1.0,
            })
            .collect::<Vec<_>>();
        let page = filtered_page(
            rows.clone(),
            &TaskQuery {
                page_size: 999,
                ..Default::default()
            },
        );
        assert_eq!(page["rows"].as_array().unwrap().len(), 25);
        let filtered = filtered_page(
            rows,
            &TaskQuery {
                search: "orders".into(),
                outcome: Some("failed".into()),
                page_size: 3,
                from: Some(10),
                ..Default::default()
            },
        );
        assert_eq!(filtered["total"], 9);
        assert_eq!(filtered["rows"].as_array().unwrap().len(), 3);
    }
}
