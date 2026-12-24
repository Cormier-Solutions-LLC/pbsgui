//! SQL INFO output plus bounded, nonblocking heartbeat feedback for long commands.
use pbsgui_ipc::Reply;
use std::{
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};
use tokio::sync::mpsc::Sender;
pub fn hms(seconds: u64) -> String {
    format!(
        "{}h {:02}m {:02}s",
        seconds / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}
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
    operation: &'static str,
    job: String,
    database: String,
    events: Sender<Reply>,
    started: Instant,
    percent: Arc<AtomicU32>,
    heartbeat: u64,
    last_message: Arc<Mutex<String>>,
}
impl Monitor {
    pub fn new(job: &str, database: &str, events: &Sender<Reply>) -> Self {
        Self::command(job, database, events, "BACKUP")
    }
    pub fn command(
        job: &str,
        database: &str,
        events: &Sender<Reply>,
        operation: &'static str,
    ) -> Self {
        Self {
            operation,
            job: job.into(),
            database: database.into(),
            events: events.clone(),
            started: Instant::now(),
            percent: Arc::new(AtomicU32::new(u32::MAX)),
            heartbeat: crate::logging::capture().heartbeat_seconds,
            last_message: Arc::new(Mutex::new(String::new())),
        }
    }
    pub fn handler(&self) -> impl Fn(&str) + Send + Sync + 'static {
        let events = self.events.clone();
        let job = self.job.clone();
        let database = self.database.clone();
        let progress = self.percent.clone();
        let started = self.started;
        let capture = crate::logging::capture().sql_messages;
        let last_message = self.last_message.clone();
        let operation = self.operation;
        move |message| {
            let message = message.chars().take(4096).collect::<String>();
            {
                let mut previous = last_message.lock().unwrap();
                if *previous == message {
                    return;
                }
                previous.clone_from(&message);
            }
            if let Some(value) = percent(&message) {
                if progress.swap(value, Ordering::Relaxed) == value {
                    return;
                }
                let elapsed = started.elapsed().as_secs();
                let label = format!(
                    "SQL {operation} [{database}]: {value}% reported; phase elapsed {}",
                    hms(elapsed)
                );
                crate::backup::set_run_status(&job, value as f32 / 100.0, &label);
                crate::tasks::external_event(
                    &job,
                    &Reply::Heartbeat {
                        fraction: value as f32 / 100.0,
                        message: label.clone(),
                    },
                );
                if events
                    .try_send(Reply::Heartbeat {
                        fraction: value as f32 / 100.0,
                        message: label,
                    })
                    .is_err()
                {
                    crate::logging::sql_message_dropped();
                }
            }
            if capture || percent(&message).is_some() {
                let category = if percent(&message).is_some() {
                    "SQL progress"
                } else {
                    "SQL Server"
                };
                crate::tasks::external_event(
                    &job,
                    &Reply::Log {
                        line: format!("{category} [{database}]: {message}"),
                    },
                );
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
             let label=format!("SQL {} [{}] executing; elapsed {}; {detail}",self.operation,self.database,hms(elapsed));
             crate::backup::set_run_status(&self.job,if percent<=100{percent as f32/100.0}else{0.0},&label);
             crate::tasks::external_event(&self.job,&Reply::Heartbeat{fraction:if percent<=100{percent as f32/100.0}else{0.0},message:label.clone()});
             let _=self.events.try_send(Reply::Heartbeat{fraction:if percent<=100{percent as f32/100.0}else{0.0},message:label});
            }}
        }
    }
}
#[cfg(test)]
mod tests;
