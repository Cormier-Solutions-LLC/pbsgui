//! SQL INFO output plus bounded, nonblocking heartbeat feedback for long commands.
use pbsgui_ipc::Reply;
use std::{
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
    time::Instant,
};
use tokio::sync::mpsc::Sender;
pub fn percent(message: &str) -> Option<u32> {
    let lower = message.to_ascii_lowercase();
    if !lower.contains("percent processed") {
        return None;
    }
    message
        .split_whitespace()
        .next()?
        .parse::<u32>()
        .ok()
        .filter(|n| *n <= 100)
}
pub struct Monitor {
    job: String,
    database: String,
    events: Sender<Reply>,
    started: Instant,
    percent: Arc<AtomicU32>,
    heartbeat: u64,
}
impl Monitor {
    pub fn new(job: &str, database: &str, events: &Sender<Reply>) -> Self {
        Self {
            job: job.into(),
            database: database.into(),
            events: events.clone(),
            started: Instant::now(),
            percent: Arc::new(AtomicU32::new(u32::MAX)),
            heartbeat: crate::logging::capture().heartbeat_seconds,
        }
    }
    pub fn handler(&self) -> impl Fn(&str) + Send + Sync + 'static {
        let events = self.events.clone();
        let job = self.job.clone();
        let database = self.database.clone();
        let progress = self.percent.clone();
        let started = self.started;
        let capture = crate::logging::capture().sql_messages;
        move |message| {
            let message = message.chars().take(4096).collect::<String>();
            if let Some(value) = percent(&message) {
                progress.store(value, Ordering::Relaxed);
                let elapsed = started.elapsed().as_secs();
                let remaining = if elapsed > 0 && value > 0 && value < 100 {
                    format!(
                        "; phase estimate ~{}s remaining",
                        elapsed
                            .saturating_mul(u64::from(100 - value))
                            .div_ceil(u64::from(value))
                    )
                } else {
                    String::new()
                };
                let label=format!("SQL BACKUP [{database}]: {value}% reported by SQL Server; elapsed {elapsed}s{remaining}");
                crate::backup::set_run_status(&job, value as f32 / 100.0, &label);
                if events
                    .try_send(Reply::Progress {
                        fraction: value as f32 / 100.0,
                        message: label,
                    })
                    .is_err()
                {
                    crate::logging::sql_message_dropped();
                }
            }
            if capture {
                let category = if percent(&message).is_some() {
                    "SQL progress"
                } else {
                    "SQL Server"
                };
                if events
                    .try_send(Reply::Log {
                        line: format!("{category} [{database}]: {message}"),
                    })
                    .is_err()
                {
                    crate::logging::sql_message_dropped();
                }
            }
        }
    }
    pub async fn during<F, T>(&self, future: F) -> T
    where
        F: std::future::Future<Output = T>,
    {
        tokio::pin!(future);
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(self.heartbeat));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        interval.tick().await;
        loop {
            tokio::select! {biased;result=&mut future=>return result,_=interval.tick()=>{
             let elapsed=self.started.elapsed().as_secs();let percent=self.percent.load(Ordering::Relaxed);
             let detail=if percent<=100{format!("last SQL report {percent}%")}else{"waiting for SQL Server's first progress report".into()};
             let line=format!("Progress: SQL BACKUP [{}] is still executing; elapsed {elapsed}s; {detail}. Cancellation remains available.",self.database);
             let _=self.events.try_send(Reply::Log{line});
             if percent==u32::MAX {let label=format!("SQL BACKUP [{}] executing; elapsed {elapsed}s; waiting for SQL progress",self.database);crate::backup::set_run_status(&self.job,0.0,&label);let _=self.events.try_send(Reply::Progress{fraction:0.0,message:label});}
            }}
        }
    }
}
#[cfg(test)]
mod tests;
