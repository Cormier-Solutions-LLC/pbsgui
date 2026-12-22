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

const MAX_BYTES: usize = 512 * 1024;
const MAX_ENTRIES: usize = 2000;
const RETAINED: usize = 100;
#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    sequence: u64,
    time: i64,
    kind: String,
    line: String,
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
    entries: VecDeque<Entry>,
    #[serde(skip)]
    bytes: usize,
    #[serde(skip)]
    last_progress: Option<std::time::Instant>,
}
pub struct Logs {
    root: PathBuf,
    runs: Mutex<HashMap<String, Run>>,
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
                entries: VecDeque::new(),
                bytes: 0,
                last_progress: None,
            },
        );
        drop(runs);
        self.append(id,&Reply::Log {line:"Backup started. Output is retained by the engine and can be opened from another window.".into()});
        if let Err(error) = self.checkpoint(id).and_then(|_| {
            crate::signed::write_atomic(&self.pointer(job), &crate::signed::serialize(&id)?)
        }) {
            tracing::warn!("Could not persist initial job output: {error:#}");
        }
    }
    pub fn append(&self, id: &str, reply: &Reply) {
        let mut runs = self.runs.lock().unwrap();
        let Some(run) = runs.get_mut(id).filter(|r| r.finished.is_none()) else {
            return;
        };
        let (kind, line) = match reply {
            Reply::Log { line } => ("log", line),
            Reply::Progress { message, .. } => {
                if run
                    .last_progress
                    .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(5))
                {
                    return;
                }
                run.last_progress = Some(std::time::Instant::now());
                ("progress", message)
            }
            _ => return,
        };
        Self::push(run, kind, line);
    }
    fn push(run: &mut Run, kind: &str, line: &str) {
        let line: String = line.chars().take(4096).collect();
        run.sequence += 1;
        run.status = line.clone();
        run.bytes += line.len() + 96;
        run.entries.push_back(Entry {
            sequence: run.sequence,
            time: crate::config::unix_now(),
            kind: kind.into(),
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
        let prefix = if status == "cancelled" {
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
        if let Err(error) = self.checkpoint(id).and_then(|_| self.cleanup()) {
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
        let run = self
            .runs
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .context("Run output is unavailable")?;
        crate::signed::write_atomic(&self.path(id)?, &crate::signed::serialize(&run)?)
    }
    fn cleanup(&self) -> anyhow::Result<()> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(&self.root)?.take(1024) {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name
                .strip_suffix(".json")
                .is_some_and(|s| uuid::Uuid::parse_str(s).is_ok())
            {
                let id = name.trim_end_matches(".json");
                if self
                    .runs
                    .lock()
                    .unwrap()
                    .get(id)
                    .is_some_and(|r| r.finished.is_none())
                {
                    continue;
                }
                files.push((entry.metadata()?.modified()?, entry.path()));
            }
        }
        files.sort_by_key(|(time, _)| *time);
        let excess = files.len().saturating_sub(RETAINED);
        for (_, path) in files.into_iter().take(excess) {
            std::fs::remove_file(path)?;
        }
        Ok(())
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
                let bytes =
                    std::fs::read(self.path(&id)?).context("Run output is no longer retained")?;
                ensure!(
                    bytes.len() <= 2 * 1024 * 1024,
                    "Run output exceeds its limit"
                );
                crate::signed::deserialize(&bytes)?
            }
        };
        ensure!(run.job_id == job, "This run belongs to a different job");
        if !live && run.finished.is_none() {
            run.finished = Some(run.started);
            run.success = Some(false);
            run.status =
                "Interrupted: engine restarted before the run recorded a final result".into();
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
            serde_json::json!({"job_id":job,"run_id":id,"started":run.started,"finished":run.finished,"running":run.finished.is_none(),"success":run.success,"status":run.status,"entries":entries,"first_sequence":first,"next_sequence":next,"has_more":next<run.sequence,"truncated":after.saturating_add(1)<first}),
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
    #[tokio::test]
    async fn slow_viewers_and_surviving_senders_never_block_the_backup_or_completion() {
        let id=uuid::Uuid::new_v4().to_string();logs().begin("slow-viewer",&id,1);
        let (send,receive)=tokio::sync::mpsc::channel(64);
        let (viewer,_unread_viewer)=tokio::sync::mpsc::channel(1);
        let stop=tokio_util::sync::CancellationToken::new();
        let collector=tokio::spawn(collect(id.clone(),"slow-viewer".into(),receive,viewer,stop.clone()));
        tokio::time::timeout(std::time::Duration::from_secs(2),async {
            for index in 0..1000 {send.send(Reply::Log {line:format!("output {index}")}).await.unwrap();}
        }).await.expect("a viewer must not backpressure backup output");
        // Keep send alive to reproduce an old progress callback surviving its run.
        stop.cancel();tokio::time::timeout(std::time::Duration::from_secs(2),collector).await.unwrap().unwrap();
        assert!(send.is_closed());
        logs().finish(&id,"fixture failure",false);
        let output=logs().view("slow-viewer",Some(&id),999).unwrap();assert_eq!(output["running"],false);assert_eq!(output["status"],"fixture failure");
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
}
