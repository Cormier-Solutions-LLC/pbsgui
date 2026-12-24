//! The Settings configuration job shares the normal scheduler and encrypted recovery format.
use anyhow::{ensure, Context};
use pbsgui_ipc::{Job, JobDestination, JobSource, Schedule};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
pub const ID: &str = "ac3cd93e-2e21-4bb0-a0ba-563864a20fb2";
const FILE: &str = "configuration-schedule.json";
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    keep_last: u32,
    retention_days: u32,
    last_backup: Option<i64>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            keep_last: 14,
            retention_days: 30,
            last_backup: None,
        }
    }
}
fn path() -> PathBuf {
    crate::config::config_dir().join(FILE)
}
fn load() -> anyhow::Result<Settings> {
    match pbsgui_core::storage::read(path()) {
        Ok(b) => {
            ensure!(b.len() < 65536, "Configuration schedule settings too large");
            crate::signed::deserialize(&b)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(e.into()),
    }
}
fn write(value: &Settings) -> anyhow::Result<()> {
    crate::signed::write_atomic(&path(), &crate::signed::serialize(value)?)
}
fn default_job() -> Job {
    Job {
        id: ID.into(),
        name: "Automatic application configuration backup".into(),
        source: JobSource::Configuration,
        destination: JobDestination::Folder {
            path: crate::config::config_dir()
                .with_file_name("PBSGui-Configuration-Backups")
                .to_string_lossy()
                .into_owned(),
        },
        schedule: Schedule::Manual,
        last_run: None,
        last_status: None,
        encrypted: false,
        compress: true,
    }
}
pub fn view(store: &crate::jobstore::JobStore) -> anyhow::Result<Value> {
    let settings = load()?;
    let job = store.get(ID).unwrap_or_else(default_job);
    Ok(
        json!({"enabled":!matches!(job.schedule,Schedule::Manual),"job":job,"keep_last":settings.keep_last,"retention_days":settings.retention_days,"last_backup":settings.last_backup,"protection":pbsgui_core::storage::status(&crate::config::config_dir())?}),
    )
}
pub fn validate_folder(path: &Path) -> anyhow::Result<()> {
    ensure!(
        path.is_absolute()
            && !path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir)),
        "Choose an absolute backup folder without '..'"
    );
    crate::sql::native::no_reparse(path)?;
    let mut existing = path;
    let mut suffix = Vec::new();
    while !existing.exists() {
        suffix.push(
            existing
                .file_name()
                .context("Backup folder has no existing parent")?
                .to_os_string(),
        );
        existing = existing
            .parent()
            .context("Backup folder has no existing parent")?;
    }
    let mut resolved = std::fs::canonicalize(existing)?;
    for component in suffix.into_iter().rev() {
        resolved.push(component);
    }
    let config = crate::config::config_dir();
    let config = if config.exists() {
        std::fs::canonicalize(config)?
    } else {
        config
    };
    let normalized = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_start_matches("\\\\?\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    let a = normalized(&resolved);
    let b = normalized(&config);
    ensure!(
        a != b && !a.starts_with(&(b + "\\")),
        "Configuration backups must be outside the application configuration folder"
    );
    crate::sql::native::no_reparse(path)
}
pub fn save(
    store: &crate::jobstore::JobStore,
    mut job: Job,
    password: Option<String>,
    keep_last: u32,
    retention_days: u32,
) -> anyhow::Result<Value> {
    if let Some(error) = store.load_error() {
        anyhow::bail!("{error}");
    }
    ensure!(
        job.id == ID && matches!(job.source, JobSource::Configuration),
        "Expected the Settings automatic configuration job"
    );
    ensure!(
        !crate::backup::running_snapshot()
            .iter()
            .any(|run| run.job_id == ID),
        "Wait for the configuration backup to finish before changing its schedule"
    );
    ensure!(
        (1..=10000).contains(&keep_last) && retention_days <= 36500,
        "Keep 1–10000 backups and set retention days to 0–36500 (0 disables age cleanup)"
    );
    crate::scheduler::validate_job(&job)?;
    if let JobDestination::Folder { path } = &job.destination {
        validate_folder(Path::new(path))?;
    } else if let JobDestination::Pbs {
        server_id,
        backup_id,
    } = &job.destination
    {
        ensure!(
            crate::connstore::pbs_servers().get(server_id).is_some(),
            "Choose a saved PBS server first"
        );
        ensure!(
            !backup_id.is_empty()
                && backup_id.len() <= 128
                && backup_id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)),
            "Choose a PBS backup group using letters, numbers, dots, hyphens or underscores"
        );
    }
    crate::backup::validate_pbs_groups(&job, &store.list())?;
    let old_job = store.get(ID);
    job.last_run = old_job.as_ref().and_then(|j| j.last_run);
    job.last_status = old_job.as_ref().and_then(|j| j.last_status.clone());
    let previous = load()?;
    let key = crate::configuration::password_key(ID);
    let old_password = crate::secrets::get(&key)?;
    if let Some(p) = password.as_ref() {
        ensure!(
            (12..=256).contains(&p.len()),
            "Recovery password must be 12–256 bytes"
        );
    }
    ensure!(
        matches!(job.schedule, Schedule::Manual) || password.is_some() || old_password.is_some(),
        "Set a recovery password before enabling automatic backups"
    );
    let result = (|| -> anyhow::Result<()> {
        if let Some(p) = password.as_ref() {
            crate::secrets::set(&key, p)?;
        }
        write(&Settings {
            keep_last,
            retention_days,
            ..previous.clone()
        })?;
        store.save_job(job)?;
        Ok(())
    })();
    if let Err(e) = result {
        // Attempt every rollback independently: disk trouble must not skip restoring the password.
        let password_rollback = if password.is_some() {
            match old_password {
                Some(p) => crate::secrets::set(&key, &p),
                None => crate::secrets::delete(&key),
            }
        } else {
            Ok(())
        };
        let settings_rollback = write(&previous);
        let job_rollback = match old_job {
            Some(job) => store.save_job(job),
            None => store.delete(ID),
        };
        for rollback in [password_rollback, settings_rollback, job_rollback] {
            rollback.context(format!("Save failed ({e:#}); rollback also failed"))?;
        }
        return Err(e);
    }
    view(store)
}
fn owned_timestamp(name: &str) -> Option<i64> {
    let rest = name
        .strip_prefix(&format!("{ID}-configuration-"))?
        .strip_suffix(".pbsgui")?;
    let (time, id) = rest.split_once('-')?;
    uuid::Uuid::parse_str(id).ok()?;
    let time = time.parse::<i64>().ok()?;
    if time > 0 {
        Some(time)
    } else {
        None
    }
}
fn cleanup(folder: &Path, keep_last: u32, retention_days: u32, now: i64) -> anyhow::Result<usize> {
    validate_folder(folder)?;
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)?;
        if !meta.is_file() || meta.file_type().is_symlink() {
            continue;
        }
        crate::sql::native::no_reparse(&path)?;
        if let Some(time) = owned_timestamp(&entry.file_name().to_string_lossy()) {
            files.push((time, path));
        }
    }
    files.sort_by(|a, b| b.cmp(a));
    let mut deleted = 0;
    for (index, (time, path)) in files.into_iter().enumerate() {
        // Always retain the newest completed recovery file, including when the clock changes.
        if index > 0
            && (index >= keep_last as usize
                || (retention_days > 0 && time < now - i64::from(retention_days) * 86400))
        {
            std::fs::remove_file(path)?;
            deleted += 1;
        }
    }
    Ok(deleted)
}
pub fn completed(job: &Job) -> anyhow::Result<usize> {
    if job.id != ID {
        return Ok(0);
    }
    let mut settings = load()?;
    let now = crate::config::unix_now();
    settings.last_backup = Some(now);
    write(&settings)?;
    match &job.destination {
        JobDestination::Folder { path } => cleanup(
            Path::new(path),
            settings.keep_last,
            settings.retention_days,
            now,
        ),
        _ => Ok(0),
    }
}
pub fn write_backup(job: &Job, data: &str) -> anyhow::Result<PathBuf> {
    let JobDestination::Folder { path } = &job.destination else {
        anyhow::bail!("Expected a folder destination")
    };
    let folder = Path::new(path);
    validate_folder(folder)?;
    std::fs::create_dir_all(folder)?;
    validate_folder(folder)?;
    uuid::Uuid::parse_str(&job.id).context("Invalid configuration job identifier")?;
    let name = format!(
        "{}-configuration-{}-{}.pbsgui",
        job.id,
        crate::config::unix_now(),
        uuid::Uuid::new_v4()
    );
    let path = folder.join(name);
    crate::signed::write_atomic(&path, data.as_bytes())?;
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;
    static SAVE_TESTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    #[test]
    fn job_write_failure_still_restores_the_previous_recovery_password() {
        let _guard = SAVE_TESTS.blocking_lock();
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("jobs.json");
        let store = crate::jobstore::JobStore::with_path(path.clone());
        std::fs::create_dir(&path).unwrap(); // Force final file replacement and its rollback to fail.
        let key = crate::configuration::password_key(ID);
        let previous = crate::secrets::get(&key).unwrap();
        crate::secrets::set(&key, "original recovery password").unwrap();
        assert!(save(
            &store,
            default_job(),
            Some("replacement recovery password".into()),
            14,
            30
        )
        .is_err());
        assert_eq!(
            crate::secrets::get(&key).unwrap().as_deref(),
            Some("original recovery password")
        );
        match previous {
            Some(p) => crate::secrets::set(&key, &p).unwrap(),
            None => crate::secrets::delete(&key).unwrap(),
        }
    }
    #[test]
    fn an_unreadable_job_store_never_changes_the_recovery_password() {
        let _guard = SAVE_TESTS.blocking_lock();
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("jobs.json");
        std::fs::write(&path, b"damaged store").unwrap();
        let store = crate::jobstore::JobStore::with_path(path);
        let key = crate::configuration::password_key(ID);
        let previous = crate::secrets::get(&key).unwrap();
        assert!(save(
            &store,
            default_job(),
            Some("replacement recovery password".into()),
            14,
            30
        )
        .is_err());
        assert_eq!(crate::secrets::get(&key).unwrap(), previous);
    }
    #[tokio::test]
    async fn saved_schedule_creates_an_encrypted_folder_backup_and_reports_success() {
        let _guard = SAVE_TESTS.lock().await;
        let temp = tempfile::tempdir().unwrap();
        let store = crate::jobstore::JobStore::with_path(temp.path().join("jobs.json"));
        let mut job = default_job();
        job.destination = JobDestination::Folder {
            path: temp.path().join("backups").to_string_lossy().into_owned(),
        };
        job.schedule = Schedule::Weekly {
            days: vec![1, 3],
            hour: 2,
            minute: 0,
        };
        let password = "fixture automatic recovery password";
        let view = save(&store, job.clone(), Some(password.into()), 3, 14).unwrap();
        assert_eq!(view["enabled"], true);
        let (tx, _rx) = tokio::sync::mpsc::channel(64);
        let report = crate::backup::run_job(&job, tx).await.unwrap();
        assert!(report.success() && !report.warning);
        let files: Vec<_> = std::fs::read_dir(temp.path().join("backups"))
            .unwrap()
            .collect();
        assert_eq!(files.len(), 1);
        let data = std::fs::read_to_string(files[0].as_ref().unwrap().path()).unwrap();
        assert!(!data.contains(password));
        assert!(crate::configuration::inspect(&data, password).is_ok());
        assert!(self::view(&store).unwrap()["last_backup"]
            .as_i64()
            .is_some());
        job.schedule = Schedule::Manual;
        assert_eq!(save(&store, job, None, 3, 14).unwrap()["enabled"], false);
        assert_eq!(
            crate::jobstore::JobStore::with_path(temp.path().join("jobs.json"))
                .get(ID)
                .unwrap()
                .schedule,
            Schedule::Manual
        );
    }
    #[test]
    fn cleanup_preserves_unrelated_files_and_the_latest_backup() {
        let dir = tempfile::tempdir().unwrap();
        let create = |time| {
            let p = dir.path().join(format!(
                "{ID}-configuration-{time}-{}.pbsgui",
                uuid::Uuid::new_v4()
            ));
            std::fs::write(&p, b"encrypted").unwrap();
            p
        };
        let old = create(100);
        let latest = create(200);
        let manual = dir.path().join("manual-configuration.pbsgui");
        std::fs::write(&manual, b"manual").unwrap();
        assert_eq!(cleanup(dir.path(), 1, 1, 1000000).unwrap(), 1);
        assert!(!old.exists());
        assert!(latest.exists() && manual.exists());
    }
    #[test]
    fn only_exact_managed_names_are_eligible() {
        assert!(owned_timestamp("configuration-1.pbsgui").is_none());
        assert!(owned_timestamp(&format!("{ID}-configuration-123-invalid.pbsgui")).is_none());
    }
}
