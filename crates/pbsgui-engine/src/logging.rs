//! Job-log preferences, independent forwarding and detailed-output retention.
use crate::jobstore::JobStore;
use anyhow::{ensure, Context};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex, OnceLock,
};
mod syslog;
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Display {
    pub information: bool,
    pub progress: bool,
    pub warnings: bool,
    pub errors: bool,
    pub timestamps: bool,
    pub timing: bool,
}
impl Default for Display {
    fn default() -> Self {
        Self {
            information: true,
            progress: true,
            warnings: true,
            errors: true,
            timestamps: true,
            timing: true,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Capture {
    pub sql_messages: bool,
    pub heartbeat_seconds: u64,
    pub sql_stats_percent: u8,
}
impl Default for Capture {
    fn default() -> Self {
        Self {
            sql_messages: true,
            heartbeat_seconds: 15,
            sql_stats_percent: 5,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Syslog {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub protocol: String,
    pub facility: u8,
    pub minimum_level: String,
    pub ca_pem: String,
}
impl Default for Syslog {
    fn default() -> Self {
        Self {
            enabled: false,
            host: String::new(),
            port: 6514,
            protocol: "tls".into(),
            facility: 16,
            minimum_level: "info".into(),
            ca_pem: String::new(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Retention {
    pub days: u32,
    pub keep_per_job: usize,
    pub max_total_mib: u64,
    pub cleanup_minutes: u64,
}
impl Default for Retention {
    fn default() -> Self {
        Self {
            days: 30,
            keep_per_job: 100,
            max_total_mib: 256,
            cleanup_minutes: 60,
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub display: Display,
    pub capture: Capture,
    pub syslog: Syslog,
    pub retention: Retention,
}
fn path() -> std::path::PathBuf {
    crate::config::config_dir().join("logging.json")
}
fn load() -> anyhow::Result<Settings> {
    match std::fs::read(path()) {
        Ok(bytes) => {
            ensure!(bytes.len() <= 128 * 1024, "Logging settings are too large");
            let envelope: Value = serde_json::from_slice(&bytes)?;
            ensure!(
                envelope.get("mac").is_some() && envelope.get("data").is_some(),
                "Logging settings signature is missing"
            );
            let settings: Settings = crate::signed::deserialize(&bytes)?;
            validate(&settings)?;
            Ok(settings)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(error) => Err(error.into()),
    }
}
fn cache() -> &'static Mutex<Settings> {
    static CACHE: OnceLock<Mutex<Settings>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(load().unwrap_or_default()))
}
pub fn settings() -> Settings {
    cache().lock().unwrap().clone()
}
pub fn display() -> Display {
    cache().lock().unwrap().display.clone()
}
pub fn capture() -> Capture {
    cache().lock().unwrap().capture.clone()
}
pub fn severity(level: &str) -> u8 {
    match level {
        "error" => 3,
        "warning" => 4,
        "debug" => 7,
        _ => 6,
    }
}
pub fn validate_syslog(s: &Syslog) -> anyhow::Result<()> {
    ensure!(
        ["udp", "tcp", "tls"].contains(&s.protocol.as_str()),
        "Choose UDP, TCP or TLS syslog"
    );
    ensure!(s.port > 0, "Enter a syslog port");
    ensure!(s.facility <= 23, "Syslog facility must be between 0 and 23");
    ensure!(
        ["info", "warning", "error"].contains(&s.minimum_level.as_str()),
        "Choose the syslog minimum severity"
    );
    ensure!(
        s.host.len() <= 253
            && !s
                .host
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || "/#?@".contains(c)),
        "Enter a hostname or IP address without a URL scheme"
    );
    if s.enabled {
        ensure!(!s.host.is_empty(), "Enter a syslog server");
    }
    ensure!(
        s.ca_pem.len() <= 64 * 1024,
        "The optional trusted CA certificate is too large"
    );
    if !s.ca_pem.is_empty() {
        syslog::tls_config(s)?;
    }
    Ok(())
}
fn validate(s: &Settings) -> anyhow::Result<()> {
    ensure!(
        (5..=300).contains(&s.capture.heartbeat_seconds),
        "Progress heartbeat must be 5 to 300 seconds"
    );
    ensure!(
        (1..=25).contains(&s.capture.sql_stats_percent),
        "SQL progress interval must be 1 to 25 percent"
    );
    ensure!(
        (1..=3650).contains(&s.retention.days),
        "Detailed-log retention must be 1 to 3650 days"
    );
    ensure!(
        (1..=1000).contains(&s.retention.keep_per_job),
        "Retain 1 to 1000 detailed runs per job"
    );
    ensure!(
        (1..=4096).contains(&s.retention.max_total_mib),
        "Detailed-log storage limit must be 1 to 4096 MiB"
    );
    ensure!(
        (5..=1440).contains(&s.retention.cleanup_minutes),
        "Cleanup interval must be 5 to 1440 minutes"
    );
    validate_syslog(&s.syslog)
}
static SQL_DROPPED: AtomicU64 = AtomicU64::new(0);
pub fn sql_message_dropped() {
    SQL_DROPPED.fetch_add(1, Ordering::Relaxed);
}
static SENT: AtomicU64 = AtomicU64::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);
static CLEANING: AtomicBool = AtomicBool::new(false);
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);
static LAST_CLEANUP: Mutex<Option<Value>> = Mutex::new(None);
static REVISION: AtomicU64 = AtomicU64::new(0);
#[derive(Clone)]
pub(super) struct Event {
    pub job: String,
    pub run: String,
    pub time: i64,
    pub kind: String,
    pub level: String,
    pub line: String,
}
static SENDER: OnceLock<tokio::sync::mpsc::Sender<Event>> = OnceLock::new();
pub fn enqueue(job: &str, run: &str, time: i64, kind: &str, level: &str, line: &str) {
    let forward = {
        let s = cache().lock().unwrap();
        s.syslog.enabled && severity(level) <= severity(&s.syslog.minimum_level)
    };
    if !forward {
        return;
    }
    if let Some(sender) = SENDER.get() {
        if sender
            .try_send(Event {
                job: job.into(),
                run: run.into(),
                time,
                kind: kind.into(),
                level: level.into(),
                line: line.chars().take(4096).collect(),
            })
            .is_err()
        {
            DROPPED.fetch_add(1, Ordering::Relaxed);
        }
    }
}
pub fn view() -> anyhow::Result<Value> {
    let configured = load()?;
    if LAST_CLEANUP.lock().unwrap().is_none() {
        if let Ok(bytes) = std::fs::read(crate::config::config_dir().join("logging-cleanup.json")) {
            if bytes.len() <= 128 * 1024 {
                if let Ok(report) = crate::signed::deserialize::<Value>(&bytes) {
                    *LAST_CLEANUP.lock().unwrap() = Some(report);
                }
            }
        }
    }
    Ok(
        json!({"settings":configured,"sql_messages_dropped":SQL_DROPPED.load(Ordering::Relaxed),"sent":SENT.load(Ordering::Relaxed),"dropped":DROPPED.load(Ordering::Relaxed),"queued":SENDER.get().map_or(0,|s|512-s.capacity()),"last_error":LAST_ERROR.lock().unwrap().clone(),"last_cleanup":LAST_CLEANUP.lock().unwrap().clone(),"cleaning":CLEANING.load(Ordering::Relaxed)}),
    )
}
pub fn configure(value: Value) -> anyhow::Result<Value> {
    let s: Settings = serde_json::from_value(value)?;
    validate(&s)?;
    crate::signed::write_atomic(&path(), &crate::signed::serialize(&s)?)?;
    *cache().lock().unwrap() = s;
    REVISION.fetch_add(1, Ordering::Relaxed);
    view()
}
pub async fn test(value: Value) -> anyhow::Result<Value> {
    let mut config: Syslog = serde_json::from_value(value)?;
    config.enabled = true;
    validate_syslog(&config)?;
    let event = Event {
        job: "-".into(),
        run: "-".into(),
        time: crate::config::unix_now(),
        kind: "test".into(),
        level: "info".into(),
        line: "PBSGui syslog delivery test".into(),
    };
    syslog::send(&config, &event, None).await?;
    Ok(
        json!({"message":"Syslog test sent. Check the receiver to confirm receipt; UDP has no delivery acknowledgement."}),
    )
}
pub async fn cleanup(
    store: Arc<JobStore>,
    job: Option<String>,
    purge: bool,
    confirmation: Option<String>,
) -> anyhow::Result<Value> {
    ensure!(
        store.load_error().is_none(),
        "Job store is unavailable; no detailed logs were removed"
    );
    if purge {
        ensure!(
            confirmation.as_deref() == Some("CONFIRM"),
            "Type CONFIRM exactly to purge completed detailed logs"
        );
    }
    if let Some(id) = &job {
        ensure!(store.get(id).is_some(), "Job not found");
    }
    ensure!(
        !CLEANING.swap(true, Ordering::AcqRel),
        "Detailed log cleanup is already running"
    );
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            CLEANING.store(false, Ordering::Release);
        }
    }
    let guard = Guard;
    let policy = load()?.retention;
    let report = tokio::task::spawn_blocking(move || {
        let _guard = guard;
        let mut known = std::collections::HashSet::new();
        for job in store.list() {
            store.preserve_log_timings(&job.id)?;
            for run in store.history(&job.id)? {
                if let Some(id) = run.run_id {
                    known.insert(id);
                }
            }
        }
        let mut report =
            crate::joblog::logs().cleanup_detailed(&policy, job.as_deref(), purge, &known)?;
        report["at"] = crate::config::unix_now().into();
        *LAST_CLEANUP.lock().unwrap() = Some(report.clone());
        if let Err(error) = crate::signed::write_atomic(
            &crate::config::config_dir().join("logging-cleanup.json"),
            &crate::signed::serialize(&report)?,
        ) {
            tracing::warn!("Could not persist detailed-log cleanup report: {error}");
        }
        Ok::<_, anyhow::Error>(report)
    })
    .await
    .context("Detailed log cleanup worker failed")??;
    Ok(report)
}
pub fn start(store: Arc<JobStore>) {
    let (sender, mut receiver) = tokio::sync::mpsc::channel::<Event>(512);
    if SENDER.set(sender).is_err() {
        return;
    }
    tokio::spawn(async move {
        while let Some(event) = receiver.recv().await {
            let config = settings().syslog;
            let revision = REVISION.load(Ordering::Relaxed);
            if !config.enabled || severity(&event.level) > severity(&config.minimum_level) {
                continue;
            }
            match syslog::send(&config, &event, Some(revision)).await {
                Ok(()) => {
                    SENT.fetch_add(1, Ordering::Relaxed);
                    *LAST_ERROR.lock().unwrap() = None;
                }
                Err(error) => {
                    DROPPED.fetch_add(1, Ordering::Relaxed);
                    *LAST_ERROR.lock().unwrap() =
                        Some(error.to_string().chars().take(1024).collect());
                }
            }
        }
    });
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(
                settings().retention.cleanup_minutes * 60,
            ))
            .await;
            if let Err(error) = cleanup(store.clone(), None, false, None).await {
                tracing::warn!("Detailed log cleanup skipped: {error}");
            }
        }
    });
}
#[cfg(test)]
mod tests;
