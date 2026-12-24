//! Durable pause requests; SQL continuations advance only after destination commit.
use anyhow::{ensure, Context};
use pbs_client::BackupStats;
use pbsgui_ipc::{Job, JobSource};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};
#[derive(Clone, Serialize, Deserialize)]
struct State {
    job: String,
    workload: String,
    requested: bool,
    active: Option<String>,
    kind: String,
    completed: BTreeMap<String, Option<BackupStats>>,
    continuation: bool,
    #[serde(default)]
    warning: bool,
}
pub struct Pauses {
    root: PathBuf,
    write: Mutex<()>,
}
pub fn pauses() -> &'static Pauses {
    static STORE: OnceLock<Pauses> = OnceLock::new();
    STORE.get_or_init(|| Pauses::at(crate::config::config_dir().join("job-pauses")))
}
fn workload(job: &Job) -> anyhow::Result<String> {
    let key = if job.encrypted {
        crate::enckey::get(&job.id)?.map(|info| info.fingerprint)
    } else {
        None
    };
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(
            &json!({"workload":crate::jobruntime::workload(job),"encryption_key":key})
        )?)
    ))
}
#[derive(Debug)]
struct Paused;
impl std::fmt::Display for Paused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("paused: ready for update; committed databases and recovery records were preserved. Resume after the update to continue.")
    }
}
impl std::error::Error for Paused {}
pub fn is_paused(error: &anyhow::Error) -> bool {
    error.downcast_ref::<Paused>().is_some()
}
impl Pauses {
    fn at(root: PathBuf) -> Self {
        Self {
            root,
            write: Mutex::new(()),
        }
    }
    fn path(&self, job: &str) -> PathBuf {
        self.root
            .join(format!("{:x}.json", Sha256::digest(job.as_bytes())))
    }
    fn load(&self, job: &str) -> anyhow::Result<Option<State>> {
        let path = self.path(job);
        crate::sql::native::no_reparse(&path)?;
        match std::fs::read(path) {
            Ok(bytes) => {
                ensure!(
                    bytes.len() <= 2 * 1024 * 1024,
                    "Pause checkpoint is too large"
                );
                let envelope: Value = serde_json::from_slice(&bytes)?;
                ensure!(
                    envelope.get("mac").is_some() && envelope.get("data").is_some(),
                    "Pause checkpoint signature is missing"
                );
                let state: State = crate::signed::deserialize(&bytes)?;
                ensure!(state.job == job, "Pause checkpoint belongs to another job");
                Ok(Some(state))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
    fn save(&self, state: &State) -> anyhow::Result<()> {
        let path = self.path(&state.job);
        crate::sql::native::no_reparse(&path)?;
        crate::signed::write_atomic(&path, &crate::signed::serialize(state)?)?;
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)?
            .sync_all()?;
        Ok(())
    }
    pub fn requested(&self, job: &str) -> anyhow::Result<bool> {
        Ok(self.load(job)?.is_some_and(|s| s.requested))
    }
    pub fn pending(&self, job: &str) -> anyhow::Result<bool> {
        Ok(self
            .load(job)?
            .is_some_and(|s| s.continuation || (s.requested && s.active.is_some())))
    }
    pub fn resume_kind(&self, job: &str) -> anyhow::Result<Option<crate::backup::SqlRun>> {
        Ok(self
            .load(job)?
            .filter(|s| !s.requested && s.continuation)
            .map(|s| {
                if s.kind == "log" {
                    crate::backup::SqlRun::Log
                } else {
                    crate::backup::SqlRun::Full
                }
            }))
    }
    pub fn warning(&self, job: &str) -> anyhow::Result<bool> {
        Ok(self.load(job)?.is_some_and(|s| s.warning))
    }
    pub fn note_warning(&self, job: &str) -> anyhow::Result<()> {
        let _write = self.write.lock().unwrap();
        if let Some(mut state) = self.load(job)? {
            state.warning = true;
            self.save(&state)?;
        }
        Ok(())
    }
    pub fn resumed(&self, job: &str) -> bool {
        self.load(job)
            .ok()
            .flatten()
            .is_some_and(|s| s.continuation)
    }
    pub fn begin(
        &self,
        job: &Job,
        kind: crate::backup::SqlRun,
        run: &str,
    ) -> anyhow::Result<crate::backup::SqlRun> {
        let _write = self.write.lock().unwrap();
        let old = self.load(&job.id)?;
        if old.as_ref().is_some_and(|s| s.requested) {
            return Err(Paused.into());
        }
        let workload = workload(job)?;
        let mut state = if let Some(state) = old.filter(|s| s.continuation) {
            ensure!(state.workload==workload,"Paused job source or destination changed. Cancel the paused run before starting a new backup.");
            state
        } else {
            State {
                job: job.id.clone(),
                workload,
                requested: false,
                active: None,
                kind: if matches!(kind, crate::backup::SqlRun::Log) {
                    "log"
                } else {
                    "full"
                }
                .into(),
                completed: BTreeMap::new(),
                continuation: false,
                warning: false,
            }
        };
        state.active = Some(run.into());
        let kind = if state.kind == "log" {
            crate::backup::SqlRun::Log
        } else {
            crate::backup::SqlRun::Full
        };
        self.save(&state)?;
        Ok(kind)
    }
    pub fn request(&self, job: &Job) -> anyhow::Result<Value> {
        let _write = self.write.lock().unwrap();
        let mut state = self.load(&job.id)?.unwrap_or(State {
            job: job.id.clone(),
            workload: workload(job)?,
            requested: false,
            active: None,
            kind: "full".into(),
            completed: BTreeMap::new(),
            continuation: false,
            warning: false,
        });
        state.requested = true;
        self.save(&state)?;
        Ok(self.describe(job, &state))
    }
    pub fn resume(&self, job: &Job) -> anyhow::Result<Value> {
        let _write = self.write.lock().unwrap();
        ensure!(
            !crate::backup::is_running(&job.id),
            "Wait for the current backup and upload to reach the pause checkpoint"
        );
        let mut state = self.load(&job.id)?.context("This job is not paused")?;
        ensure!(state.requested, "This job is not paused");
        state.continuation |= state.active.is_some() && matches!(job.source, JobSource::Sql { .. });
        if state.continuation {
            ensure!(state.workload==workload(job)?,"Paused job source or destination changed. Cancel the paused run before starting a new backup.");
        }
        state.requested = false;
        state.active = None;
        self.save(&state)?;
        Ok(self.describe(job, &state))
    }
    pub fn cancel(&self, job: &str) -> anyhow::Result<bool> {
        let _write = self.write.lock().unwrap();
        let Some(mut state) = self.load(job)? else {
            return Ok(false);
        };
        let changed = state.requested || state.continuation;
        state.requested = false;
        if !crate::backup::is_running(job) {
            state.requested = changed;
            state.continuation = false;
            state.completed.clear();
            state.active = None;
        }
        self.save(&state)?;
        Ok(changed)
    }
    pub fn finish(&self, job: &Job, success: bool, paused: bool) -> anyhow::Result<()> {
        let _write = self.write.lock().unwrap();
        let Some(mut state) = self.load(&job.id)? else {
            return Ok(());
        };
        state.active = None;
        if paused {
            state.requested = true;
            state.continuation = matches!(job.source, JobSource::Sql { .. });
        } else if success || !state.requested {
            state.continuation = false;
            state.completed.clear();
        } else {
            state.continuation = matches!(job.source, JobSource::Sql { .. });
        }
        self.save(&state)
    }
    fn describe(&self, job: &Job, state: &State) -> Value {
        json!({"job_id":job.id,"requested":state.requested,"pausing":state.requested&&crate::backup::is_running(&job.id),"continuation":state.continuation,"completed_databases":state.completed.keys().collect::<Vec<_>>(),"message":if state.requested&&crate::backup::is_running(&job.id){if matches!(job.source,JobSource::Sql{..}){"Pausing after the current database backup and upload finish. SQL BACKUP cannot be suspended mid-command."}else{"Pausing scheduling after the current backup finishes."}}else if state.requested{"Paused for update. Staged files, committed backups and recovery records are preserved."}else{"Scheduling resumed."}})
    }
    pub fn view(&self, jobs: &[Job]) -> anyhow::Result<Value> {
        let mut values = Vec::new();
        for job in jobs {
            if let Some(state) = self
                .load(&job.id)?
                .filter(|s| s.requested || s.continuation)
            {
                values.push(self.describe(job, &state));
            }
        }
        Ok(json!({"jobs":values}))
    }
    pub async fn database<F>(
        &self,
        job: &str,
        database: &str,
        operation: F,
    ) -> anyhow::Result<Option<BackupStats>>
    where
        F: std::future::Future<Output = anyhow::Result<Option<BackupStats>>>,
    {
        {
            let _write = self.write.lock().unwrap();
            if let Some(state) = self.load(job)? {
                if let Some(result) = state.completed.get(database) {
                    return Ok(result.clone());
                }
                if state.requested {
                    return Err(Paused.into());
                }
            }
        }
        let result = operation.await?;
        if let Some(stats) = &result {
            crate::joblog::logs().database_committed(job, database, stats);
        }
        let _write = self.write.lock().unwrap();
        if let Some(mut state) = self.load(job)? {
            ensure!(
                state.active.is_some(),
                "The backup pause checkpoint is no longer active; recovery files were preserved"
            );
            state.completed.insert(database.into(), result.clone());
            self.save(&state)?;
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests;
