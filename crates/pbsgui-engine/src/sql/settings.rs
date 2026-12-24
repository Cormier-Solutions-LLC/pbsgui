//! Persistent default for native BACKUP command-result waits.
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};
#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub backup_timeout_seconds: u32,
}
fn path() -> std::path::PathBuf {
    crate::config::config_dir().join("sql-backup-settings.json")
}
fn load_at(path: &Path) -> anyhow::Result<Settings> {
    match pbsgui_core::storage::read(path) {
        Ok(bytes) => {
            anyhow::ensure!(bytes.len() <= 65536, "SQL backup settings are too large");
            crate::signed::deserialize(&bytes)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(error) => Err(error.into()),
    }
}
pub fn load() -> anyhow::Result<Settings> {
    load_at(&path())
}
pub fn save(backup_timeout_seconds: u32) -> anyhow::Result<Settings> {
    let value = Settings {
        backup_timeout_seconds,
    };
    crate::signed::write_atomic(&path(), &crate::signed::serialize(&value)?)?;
    Ok(value)
}
fn choose(global: u32, connection: Option<u32>) -> Option<Duration> {
    match connection.unwrap_or(global) {
        0 => None,
        seconds => Some(Duration::from_secs(seconds.into())),
    }
}
pub fn timeout(connection: Option<u32>) -> anyhow::Result<Option<Duration>> {
    Ok(choose(
        if connection.is_none() {
            load()?.backup_timeout_seconds
        } else {
            0
        },
        connection,
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connection_override_can_extend_or_disable_the_global_bound() {
        assert_eq!(choose(0, None), None);
        assert_eq!(choose(30, None), Some(Duration::from_secs(30)));
        assert_eq!(choose(30, Some(600)), Some(Duration::from_secs(600)));
        assert_eq!(choose(30, Some(0)), None);
        assert_eq!(choose(0, Some(60)), Some(Duration::from_secs(60)));
    }
    #[test]
    fn defaults_are_compatible_and_corrupt_settings_are_not_silently_accepted() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("settings.json");
        assert_eq!(load_at(&file).unwrap().backup_timeout_seconds, 0);
        std::fs::write(
            &file,
            crate::signed::serialize(&Settings {
                backup_timeout_seconds: 900,
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(load_at(&file).unwrap().backup_timeout_seconds, 900);
        std::fs::write(&file, b"not valid configuration").unwrap();
        assert!(load_at(&file).is_err());
    }
}
