//! GitHub release discovery, verified staging and scheduled Windows upgrades.
use anyhow::{ensure, Context};
use jiff::{civil::Date, tz::TimeZone, Span, Timestamp};
use pbsgui_ipc::{
    UpdateSchedule, UpdateSettings, CS_RELEASE_REPOSITORY, UPSTREAM_RELEASE_REPOSITORY,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const MAX_PACKAGE: u64 = 128 * 1024 * 1024;
const SETTINGS: &str = "update-settings.json";
const STATE: &str = "updates-state.json";
static OPERATIONS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
pub static ACTIVITY: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());
static INSTALLING: AtomicBool = AtomicBool::new(false);
static JOBS_COMPLETED: tokio::sync::Notify = tokio::sync::Notify::const_new();
pub fn jobs_completed() {
    JOBS_COMPLETED.notify_one();
}
mod channels;
pub mod components;
pub mod relays;
pub mod remote;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Release {
    tag: String,
    prerelease: bool,
    asset: String,
    size: u64,
    digest: Option<String>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    #[serde(skip)]
    transient: bool,
    repository: String,
    checked_at: i64,
    available: Option<Release>,
    downloaded_sha256: Option<String>,
    message: String,
    last_install_slot: Option<String>,
    last_install_attempt: i64,
    last_download_attempt: i64,
    installing: bool,
}
fn current() -> &'static str {
    option_env!("PBSGUI_BUILD").unwrap_or(env!("CARGO_PKG_VERSION"))
}
fn repository(value: &str) -> anyhow::Result<String> {
    let value = value.trim().trim_end_matches('/');
    let value = value.strip_prefix("https://github.com/").unwrap_or(value);
    let value = value.strip_suffix(".git").unwrap_or(value);
    let parts: Vec<_> = value.split('/').collect();
    ensure!(
        parts.len() == 2
            && parts.iter().all(|part| !part.is_empty()
                && *part != "."
                && *part != ".."
                && part.len() <= 100
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))),
        "Enter a GitHub owner/repository or its HTTPS GitHub URL"
    );
    Ok(if value.eq_ignore_ascii_case(UPSTREAM_RELEASE_REPOSITORY) {
        UPSTREAM_RELEASE_REPOSITORY.into()
    } else if value.eq_ignore_ascii_case(CS_RELEASE_REPOSITORY) {
        CS_RELEASE_REPOSITORY.into()
    } else {
        value.to_owned()
    })
}
fn bind_source(state: &mut State, repository: &str) {
    // An unbound legacy cache has no trustworthy source identity.
    if !state.repository.eq_ignore_ascii_case(repository) {
        let transient = state.transient;
        *state = State {
            transient,
            repository: repository.into(),
            message: "Release channel changed; check for updates from this source.".into(),
            ..State::default()
        };
    }
}
fn version(value: &str) -> Option<semver::Version> {
    semver::Version::parse(value.split_whitespace().next()?.trim_start_matches('v')).ok()
}
fn directory() -> PathBuf {
    crate::config::config_dir().join("updates")
}
fn load<T: serde::de::DeserializeOwned + Default>(file: &str) -> anyhow::Result<T> {
    match pbsgui_core::storage::read(crate::config::config_dir().join(file)) {
        Ok(bytes) => {
            ensure!(bytes.len() <= 1024 * 1024, "Update state is too large");
            crate::signed::deserialize(&bytes)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.into()),
    }
}
fn save_state(state: &State) -> anyhow::Result<()> {
    if state.transient {
        return Ok(());
    }
    crate::signed::write_atomic(
        &crate::config::config_dir().join(STATE),
        &crate::signed::serialize(state)?,
    )
}
pub fn installing() -> bool {
    INSTALLING.load(Ordering::SeqCst)
}
pub fn is_request(request: &pbsgui_ipc::Request) -> bool {
    matches!(
        request,
        pbsgui_ipc::Request::GetUpdates
            | pbsgui_ipc::Request::SaveUpdateSettings { .. }
            | pbsgui_ipc::Request::CheckUpdates
            | pbsgui_ipc::Request::DownloadUpdate
            | pbsgui_ipc::Request::InstallUpdate
            | pbsgui_ipc::Request::DownloadAndInstallUpdate
    )
}
pub fn validate(settings: &UpdateSettings) -> anyhow::Result<()> {
    ensure!(
        !settings.auto_install_when_idle || settings.auto_install,
        "Install when idle requires automatic installation"
    );
    repository(&settings.repository)?;
    ensure!(
        (15..=10080).contains(&settings.check_interval_minutes),
        "Check interval must be 15 minutes to 7 days"
    );
    ensure!(
        (15..=1440).contains(&settings.install_window_minutes),
        "Installation window must be 15 minutes to 24 hours"
    );
    ensure!(
        !settings.auto_install || (settings.enabled && settings.auto_download),
        "Automatic installation requires automatic checks and downloads"
    );
    let (hour, minute) = match &settings.schedule {
        UpdateSchedule::Daily { hour, minute } => (*hour, *minute),
        UpdateSchedule::Weekly { days, hour, minute } => {
            ensure!(
                !days.is_empty() && days.len() <= 7 && days.iter().all(|d| *d <= 6),
                "Choose at least one weekday (Sunday=0)"
            );
            (*hour, *minute)
        }
        UpdateSchedule::Monthly { day, hour, minute } => {
            ensure!((1..=31).contains(day), "Month day must be 1 to 31");
            (*hour, *minute)
        }
        UpdateSchedule::MonthlyWeekday {
            week,
            weekday,
            hour,
            minute,
        } => {
            ensure!(
                [1, 2, 3, 4, -1].contains(week) && *weekday <= 6,
                "Choose first, second, third, fourth or last weekday of the month"
            );
            (*hour, *minute)
        }
    };
    ensure!(hour <= 23 && minute <= 59, "Invalid installation time");
    Ok(())
}
fn matches_date(schedule: &UpdateSchedule, date: Date) -> bool {
    match schedule {
        UpdateSchedule::Daily { .. } => true,
        UpdateSchedule::Weekly { days, .. } => {
            days.contains(&(date.weekday().to_sunday_zero_offset() as u8))
        }
        UpdateSchedule::Monthly { day, .. } => {
            date.day() as u8 == (*day).min(date.days_in_month() as u8)
        }
        UpdateSchedule::MonthlyWeekday { week, weekday, .. } => {
            date.weekday().to_sunday_zero_offset() as u8 == *weekday
                && if *week == -1 {
                    date.day() + 7 > date.days_in_month()
                } else {
                    (date.day() - 1) / 7 + 1 == *week
                }
        }
    }
}
fn install_slot_in(settings: &UpdateSettings, now: i64, zone: &TimeZone) -> Option<String> {
    let (hour, minute) = match settings.schedule {
        UpdateSchedule::Daily { hour, minute }
        | UpdateSchedule::Weekly { hour, minute, .. }
        | UpdateSchedule::Monthly { hour, minute, .. }
        | UpdateSchedule::MonthlyWeekday { hour, minute, .. } => (hour, minute),
    };
    let today = Timestamp::from_second(now)
        .ok()?
        .to_zoned_datetime(zone.clone())
        .date();
    for back in 0..=1 {
        let date = today.checked_sub(Span::new().days(back)).ok()?;
        if !matches_date(&settings.schedule, date) {
            continue;
        }
        let time = jiff::civil::Time::new(hour as i8, minute as i8, 0, 0).ok()?;
        let start = zone
            .to_zoned_datetime(date.to_datetime(time))
            .ok()?
            .timestamp()
            .as_second();
        if now >= start && now - start < i64::from(settings.install_window_minutes) * 60 {
            return Some(format!("{date}T{hour:02}:{minute:02}"));
        }
    }
    None
}
fn package_path(source: &str, release: &Release) -> anyhow::Result<PathBuf> {
    let source = repository(source)?;
    ensure!(
        channels::tag_matches_repository(&source, &release.tag),
        "Release tag does not belong to this channel"
    );
    ensure!(
        release.tag.len() <= 128
            && version(&release.tag).is_some()
            && release
                .tag
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-_+".contains(&b)),
        "Invalid release tag"
    );
    ensure!(
        release.asset == format!("pbsgui-windows-{}-windows-x64.zip", release.tag)
            || release.asset == online_asset(&release.tag)
            || (source.eq_ignore_ascii_case(UPSTREAM_RELEASE_REPOSITORY)
                && channels::original_online_asset(&release.tag)
                    .is_some_and(|name| name == release.asset)),
        "Unexpected update package"
    );
    let root = directory()
        .join(source.to_ascii_lowercase())
        .join(&release.tag);
    crate::sql::native::no_reparse(&root)?;
    Ok(root.join(&release.asset))
}
fn online_asset(tag: &str) -> String {
    format!(
        "pbsgui_{}_x64-setup-online.exe",
        tag.trim_start_matches('v')
    )
}
fn github_digest(value: &str) -> Option<&str> {
    value.strip_prefix("sha256:").filter(|hash| {
        hash.len() == 64
            && hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}
fn choose_release(releases: &Value, settings: &UpdateSettings, installed: &str) -> Option<Release> {
    let installed_version = installed;
    version(installed)?;
    releases
        .as_array()?
        .iter()
        .filter_map(|release| {
            if release["draft"] == true
                || (!settings.include_prereleases && release["prerelease"] == true)
            {
                return None;
            }
            let tag = release["tag_name"].as_str()?;
            let candidate = version(tag)?;
            if !channels::candidate_allowed(settings, installed_version, tag)
                || (!settings.include_prereleases && !candidate.pre.is_empty())
            {
                return None;
            }
            let assets = release["assets"].as_array()?;
            let online = online_asset(tag);
            let legacy = format!("pbsgui-windows-{tag}-windows-x64.zip");
            let installer = assets.iter().find(|a| {
                (a["name"] == online
                    || (settings
                        .repository
                        .eq_ignore_ascii_case(UPSTREAM_RELEASE_REPOSITORY)
                        && channels::original_online_asset(tag)
                            .is_some_and(|name| a["name"] == name)))
                    && a["state"] == "uploaded"
                    && a["digest"].as_str().and_then(github_digest).is_some()
            });
            let archive = assets.iter().find(|a| {
                a["name"] == legacy
                    && a["state"] == "uploaded"
                    && assets.iter().any(|sum| {
                        sum["name"] == format!("{legacy}.sha256") && sum["state"] == "uploaded"
                    })
            });
            // Original desktop EXEs lack extraction-only transport; prefer a
            // compatible archive when upstream publishes one. CS EXEs support it.
            let file = if settings
                .repository
                .eq_ignore_ascii_case(UPSTREAM_RELEASE_REPOSITORY)
            {
                archive.or(installer)
            } else {
                installer.or(archive)
            }?;
            let asset = file["name"].as_str()?.to_owned();
            let size = file["size"].as_u64()?;
            if size == 0 || size > MAX_PACKAGE {
                return None;
            }
            Some((
                candidate,
                Release {
                    tag: tag.into(),
                    prerelease: release["prerelease"] == true,
                    asset,
                    size,
                    digest: file["digest"].as_str().map(str::to_owned),
                },
            ))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, release)| release)
}
fn client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .https_only(true)
        .user_agent(format!("PBSGui/{}", current()))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(900))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let host = attempt.url().host_str().unwrap_or_default();
            if attempt.previous().len() >= 5
                || attempt.url().scheme() != "https"
                || !(host == "github.com" || host.ends_with(".githubusercontent.com"))
            {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()?)
}
async fn bytes(url: &str, limit: usize) -> anyhow::Result<Vec<u8>> {
    let mut response = client()?
        .get(url)
        .timeout(Duration::from_secs(30))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?;
    ensure!(
        response
            .content_length()
            .is_none_or(|size| size <= limit as u64),
        "GitHub response is too large"
    );
    let mut result = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            result.len() + chunk.len() <= limit,
            "GitHub response is too large"
        );
        result.extend_from_slice(&chunk);
    }
    Ok(result)
}
async fn check_inner(settings: &UpdateSettings, state: &mut State) -> anyhow::Result<()> {
    bind_source(state, &settings.repository);
    state.checked_at = crate::config::unix_now();
    state.message = "Checking GitHub releases".into();
    save_state(state)?;
    let body = bytes(
        &format!(
            "https://api.github.com/repos/{}/releases?per_page=100",
            settings.repository
        ),
        4 * 1024 * 1024,
    )
    .await?;
    let releases: Value = serde_json::from_slice(&body)?;
    let available = choose_release(&releases, settings, current());
    select_available(state, available);
    save_state(state)
}
fn select_available(state: &mut State, available: Option<Release>) {
    if state.available != available {
        state.downloaded_sha256 = None;
    }
    state.message = available
        .as_ref()
        .map(|r| format!("Update {} is available", r.tag))
        .unwrap_or_else(|| "No newer completed release is available for this channel".into());
    state.available = available;
}
fn checksum(bytes: &[u8], asset: &str) -> anyhow::Result<String> {
    let line = std::str::from_utf8(bytes)?.trim();
    let fields: Vec<_> = line.split_whitespace().collect();
    ensure!(
        fields.len() == 2
            && fields[1].trim_start_matches('*') == asset
            && fields[0].len() == 64
            && fields[0].bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid release checksum document"
    );
    Ok(fields[0].to_ascii_lowercase())
}
fn file_hash(path: &Path) -> anyhow::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
async fn download_inner(settings: &UpdateSettings, state: &mut State) -> anyhow::Result<()> {
    bind_source(state, &settings.repository);
    if state.available.is_none() {
        check_inner(settings, state).await?;
    }
    let release = state
        .available
        .clone()
        .context("No newer completed release is available")?;
    ensure!(
        settings.include_prereleases || !release.prerelease,
        "This release is outside the selected update channel"
    );
    let path = package_path(&settings.repository, &release)?;
    if state
        .downloaded_sha256
        .as_ref()
        .is_some_and(|sha| file_hash(&path).is_ok_and(|actual| actual == *sha))
    {
        return Ok(());
    }
    state.downloaded_sha256 = None;
    state.last_download_attempt = crate::config::unix_now();
    state.message = format!("Downloading {}", release.tag);
    save_state(state)?;
    let base = format!(
        "https://github.com/{}/releases/download/{}/{}",
        settings.repository, release.tag, release.asset
    );
    let expected = if release.asset == online_asset(&release.tag) {
        release
            .digest
            .as_deref()
            .and_then(github_digest)
            .context("Installer is missing its GitHub SHA-256 digest")?
            .to_owned()
    } else {
        checksum(
            &bytes(&format!("{base}.sha256"), 4096).await?,
            &release.asset,
        )?
    };
    if let Some(digest) = &release.digest {
        ensure!(
            digest == &format!("sha256:{expected}"),
            "GitHub digest and release checksum disagree"
        );
    }
    std::fs::create_dir_all(path.parent().unwrap())?;
    let temporary = path.with_extension("partial");
    crate::sql::native::no_reparse(&temporary)?;
    crate::sql::native::no_reparse(&path)?;
    let mut file = std::fs::File::create(&temporary)?;
    let mut response = client()?.get(&base).send().await?.error_for_status()?;
    ensure!(
        response
            .content_length()
            .is_none_or(|size| size == release.size),
        "Release asset size changed"
    );
    let mut length = 0u64;
    let mut hash = Sha256::new();
    while let Some(chunk) = response.chunk().await? {
        length += chunk.len() as u64;
        ensure!(
            length <= MAX_PACKAGE && length <= release.size,
            "Release download exceeds its declared size"
        );
        file.write_all(&chunk)?;
        hash.update(&chunk);
    }
    file.sync_all()?;
    drop(file);
    ensure!(
        length == release.size && format!("{:x}", hash.finalize()) == expected,
        "Release checksum verification failed; package was not staged"
    );
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    std::fs::rename(&temporary, &path)?;
    state.downloaded_sha256 = Some(expected);
    state.message = format!("{} downloaded and SHA-256 verified", release.tag);
    save_state(state)
}
/// Preserve the existing rollback/remote transport without publishing ZIP assets.
/// Only a SHA-256 verified installer with our extraction-only marker is executed.
async fn transport_package(state: &State) -> anyhow::Result<(PathBuf, String)> {
    let release = state.available.as_ref().context("No prepared release")?;
    let package = package_path(&state.repository, release)?;
    let sha = state
        .downloaded_sha256
        .as_ref()
        .context("Download the release first")?;
    ensure!(
        file_hash(&package)? == *sha,
        "Downloaded package changed; download it again"
    );
    if release.asset.ends_with(".zip") {
        return Ok((package, sha.clone()));
    }
    ensure!(cfg!(windows), "Installer extraction requires Windows");
    let helper = directory().join("Expand-PBSGuiInstaller.ps1");
    crate::sql::native::no_reparse(&helper)?;
    crate::signed::write_atomic(
        &helper,
        include_bytes!("../../../scripts/Expand-PBSGuiInstaller.ps1"),
    )?;
    let archive = package.with_extension("payload.zip");
    crate::sql::native::no_reparse(&archive)?;
    let mut command = tokio::process::Command::new(
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    );
    command
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(&helper)
        .arg("-Installer")
        .arg(&package)
        .arg("-Sha256")
        .arg(sha)
        .arg("-Archive")
        .arg(&archive)
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let output = tokio::time::timeout(Duration::from_secs(180), command.output())
        .await
        .context("Installer extraction timed out")??;
    ensure!(
        output.status.success(),
        "Verified installer payload could not be extracted: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    crate::sql::native::no_reparse(&archive)?;
    let digest = file_hash(&archive)?;
    Ok((archive, digest))
}
fn install_directory() -> anyhow::Result<PathBuf> {
    ensure!(
        cfg!(all(windows, target_arch = "x86_64")),
        "Automatic installation currently supports Windows x64 installations"
    );
    ensure!(
        !crate::config::config_dir()
            .join("foreground-instance.txt")
            .exists(),
        "Automatic installation is disabled for isolated foreground instances"
    );
    let executable = std::env::current_exe()?;
    let directory = executable
        .parent()
        .context("Engine installation directory is unavailable")?
        .to_path_buf();
    ensure!(
        directory.join("Install-PBSGui.ps1").is_file(),
        "Install PBSGui with its Windows installer before enabling automatic installation"
    );
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        let key = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SYSTEM\CurrentControlSet\Services\pbsgui-engine")
            .context("The PBSGui Windows service must be installed for automatic installation")?;
        let image: String = key.get_value("ImagePath")?;
        let binary = if let Some(quoted) = image.strip_prefix('"') {
            quoted.split('"').next().unwrap_or_default()
        } else {
            image.split_whitespace().next().unwrap_or_default()
        };
        ensure!(
            Path::new(binary).canonicalize()? == executable.canonicalize()?,
            "The installed engine service belongs to another directory"
        );
    }
    Ok(directory)
}
fn describe_blockers(active: &[pbsgui_ipc::RunningJob], restore: bool) -> Vec<String> {
    let mut reasons: Vec<String> = active
        .iter()
        .map(|run| {
            format!(
                "{} is running: {}",
                run.name.as_deref().unwrap_or(&run.job_id),
                run.message
            )
        })
        .collect();
    if restore {
        reasons.push(
            "an application configuration restore is staged; restart the engine to apply it".into(),
        );
    }
    reasons
}
fn installation_blockers() -> Vec<String> {
    {
        let mut active = crate::backup::running_snapshot();
        active.extend(crate::tasks::running());
        describe_blockers(&active, crate::configuration::restore_pending())
    }
}
fn describe_pending_recovery(pending: &[Value]) -> Vec<String> {
    pending.iter().map(|operation|format!("SQL backup {} (job {}, operation {}) awaits {}. Staged files and recovery records are preserved across updates; resume the job afterward.",operation["database"].as_str().unwrap_or("unknown"),operation["job_id"].as_str().unwrap_or("unknown"),operation["operation"].as_str().unwrap_or("unknown"),if operation["completed"]==true {"upload/confirmation"}else{"SQL completion verification"})).collect()
}

async fn install_inner(
    settings: &UpdateSettings,
    state: &mut State,
    slot: Option<String>,
    manual_request: bool,
) -> anyhow::Result<()> {
    ensure!(
        manual_request || !channels::source_switch(&settings.repository, current()),
        "Changing release channels requires a manual installation request"
    );
    ensure!(
        !crate::engine_control::restarting(),
        "Engine restart is in progress"
    );
    ensure!(
        !installing() && !state.installing,
        "An update installation is already in progress"
    );
    let _activity = ACTIVITY
        .try_write()
        .context("Update deferred: application operations are active")?;
    let _configuration = crate::configuration::GATE.write().await;
    if let Some(slot) = &slot {
        let latest: UpdateSettings = load(SETTINGS)?;
        ensure!(
            latest == *settings
                && latest.auto_install
                && install_slot_in(&latest, crate::config::unix_now(), &TimeZone::system())
                    .as_ref()
                    == Some(slot),
            "Update deferred: installation settings or maintenance window changed"
        );
    }
    let blockers = installation_blockers();
    ensure!(
        blockers.is_empty(),
        "Update deferred: {}. Wait for active operations to finish before installing.",
        blockers.join("; ")
    );
    let install_directory = install_directory()?;
    let release = state
        .available
        .as_ref()
        .context("Check for an update and download it first")?;
    ensure!(
        channels::candidate_allowed(settings, current(), &release.tag),
        "The downloaded release is not newer than the running version"
    );
    ensure!(
        settings.include_prereleases || !release.prerelease,
        "This release is outside the selected update channel"
    );
    ensure!(
        state.repository.eq_ignore_ascii_case(&settings.repository),
        "Release channel changed; check and download again"
    );
    ensure!(channels::supports_automatic_install(&settings.repository, &release.asset), "This upstream release is an original desktop installer without safe update transport. Use its verified download for a reviewed manual migration; installed components are unchanged.");
    let (package, sha) = transport_package(state).await?;
    std::fs::create_dir_all(directory())?;
    let helper = directory().join("Update-PBSGui.ps1");
    crate::signed::write_atomic(
        &helper,
        include_bytes!("../../../scripts/Update-PBSGui.ps1"),
    )?;
    let result_path = directory().join(format!("result-{}.json", uuid::Uuid::new_v4()));
    let manifest = directory().join("install-manifest.json");
    let data = json!({"package":package,"sha256":sha,"install_directory":install_directory,"version":release.tag,"result_path":result_path});
    crate::signed::write_atomic(&manifest, &serde_json::to_vec_pretty(&data)?)?;
    state.last_install_slot = slot;
    state.last_install_attempt = crate::config::unix_now();
    state.installing = true;
    state.message =
        "Installation helper started; services will restart. Pending SQL staging files and recovery records are preserved. Reconnect after the update and resume pending jobs.".into();
    save_state(state)?;
    INSTALLING.store(true, Ordering::SeqCst);
    let mut command = std::process::Command::new(
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    );
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&helper)
        .arg("-ManifestPath")
        .arg(&manifest)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000 | 0x00000200);
    }
    if let Err(error) = command.spawn() {
        INSTALLING.store(false, Ordering::SeqCst);
        state.installing = false;
        return Err(error.into());
    }
    Ok(())
}
fn reconcile(state: &mut State) -> anyhow::Result<()> {
    if !state.installing {
        return Ok(());
    }
    let manifest: Value = serde_json::from_slice(&pbsgui_core::storage::read(
        directory().join("install-manifest.json"),
    )?)?;
    let result = PathBuf::from(
        manifest["result_path"]
            .as_str()
            .context("Invalid updater result path")?,
    );
    ensure!(
        result.parent() == Some(directory().as_path()),
        "Invalid updater result directory"
    );
    if let Ok(bytes) = pbsgui_core::storage::read(result) {
        let result: Value = serde_json::from_slice(&bytes)?;
        state.installing = false;
        INSTALLING.store(false, Ordering::SeqCst);
        state.message = result["message"]
            .as_str()
            .unwrap_or("Update helper finished")
            .into();
        if result["success"] == true {
            state.available = None;
            state.downloaded_sha256 = None;
        }
        if result["deferred"] == true {
            state.last_install_slot = None;
        }
        save_state(state)?;
    } else if crate::config::unix_now() - state.last_install_attempt > 1800 {
        state.message = "Update helper did not report completion within 30 minutes. Application operations remain paused; review the update log and helper process before recovery.".into();
        save_state(state)?;
    }
    Ok(())
}
pub fn initialize() {
    if let Ok(state) = load::<State>(STATE) {
        INSTALLING.store(state.installing, Ordering::SeqCst);
    }
}
pub fn status() -> anyhow::Result<Value> {
    let settings: UpdateSettings = load(SETTINGS)?;
    let mut state: State = load(STATE)?;
    bind_source(&mut state, &settings.repository);
    if state
        .available
        .as_ref()
        .is_some_and(|r| !channels::candidate_allowed(&settings, current(), &r.tag))
    {
        state.available = None;
        state.downloaded_sha256 = None;
    }
    if state.available.as_ref().is_some_and(|release| {
        package_path(&settings.repository, release).map_or(true, |path| !path.is_file())
    }) {
        state.downloaded_sha256 = None;
    }
    let support = install_directory().and_then(|path| {
        ensure!(state.available.as_ref().is_none_or(|release| channels::supports_automatic_install(&settings.repository, &release.asset)), "This channel provides the original desktop installer. Download it for a reviewed manual migration; automatic replacement of existing components is unavailable.");
        Ok(path)
    });
    let current_source = channels::installed_repository(current()).unwrap_or(&settings.repository);
    let source_switch = channels::source_switch(&settings.repository, current());
    let blockers = installation_blockers();
    // Pending journals are recovery data, not active work. Inspection errors are
    // informational too; installing never rewrites or removes recovery data.
    let recovery_notes=crate::sql::native::pending().map(|pending|describe_pending_recovery(&pending))
        .unwrap_or_else(|error|vec![format!("Could not inspect pending SQL recovery: {error:#}. Recovery files are preserved; review them after updating.")]);
    let message = if blockers.is_empty()
        && !state.installing
        && state.message.starts_with("Update deferred:")
        && state.message.contains("SQL")
    {
        "Pending SQL recovery does not block installation while idle. Staged files and recovery records are preserved."
    } else {
        &state.message
    };
    Ok(
        json!({"repository":format!("https://github.com/{}",settings.repository),"current_version":current(),"current_repository":format!("https://github.com/{current_source}"),"source_switch":source_switch,"current_changelog":version(current()).map(|v|format!("https://github.com/{current_source}/releases/tag/v{v}")),"settings":settings,
        "server_time":Timestamp::now().to_zoned_datetime(TimeZone::system()).to_string(),"available":state.available,
        "checked_at":state.checked_at,"downloaded":state.downloaded_sha256.is_some(),"installing":state.installing,
        "message":message,"installation_blockers":blockers,"recovery_notes":recovery_notes,"can_install":support.is_ok(),"installation_note":support.err().map(|e|e.to_string())}),
    )
}
pub async fn configure(mut settings: UpdateSettings) -> anyhow::Result<Value> {
    settings.repository = repository(&settings.repository)?;
    let _operation = OPERATIONS.lock().await;
    let _configuration = crate::configuration::GATE.write().await;
    let previous: UpdateSettings = load(SETTINGS)?;
    if !previous
        .repository
        .eq_ignore_ascii_case(&settings.repository)
    {
        settings.auto_install = false;
        settings.auto_install_when_idle = false;
    }
    validate(&settings)?;
    ensure!(
        !settings.auto_install || !channels::source_switch(&settings.repository, current()),
        "Switch release channels manually before enabling automatic installation"
    );
    if settings.auto_install {
        install_directory()?;
    }
    let mut state: State = load(STATE)?;
    ensure!(!state.installing, "An update installation is in progress");
    bind_source(&mut state, &settings.repository);
    save_state(&state)?;
    crate::signed::write_atomic(
        &crate::config::config_dir().join(SETTINGS),
        &crate::signed::serialize(&settings)?,
    )?;
    status()
}
pub async fn action(action: &str) -> anyhow::Result<Value> {
    let _operation = OPERATIONS.lock().await;
    let settings: UpdateSettings = load(SETTINGS)?;
    let mut state: State = load(STATE)?;
    bind_source(&mut state, &settings.repository);
    reconcile(&mut state)?;
    ensure!(!state.installing, "An update installation is in progress");
    let result = match action {
        "check" => check_inner(&settings, &mut state).await,
        "download" => download_inner(&settings, &mut state).await,
        "install" => install_inner(&settings, &mut state, None, true).await,
        "download_install" => {
            async {
                download_inner(&settings, &mut state).await?;
                install_inner(&settings, &mut state, None, true).await
            }
            .await
        }
        _ => anyhow::bail!("Unknown update action"),
    };
    if let Err(error) = result {
        state.message = format!("{error:#}");
        save_state(&state)?;
        return Err(error);
    }
    save_state(&state)?;
    status()
}
pub async fn run() {
    tokio::spawn(relays::run());
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {_=tick.tick()=>{},_=JOBS_COMPLETED.notified()=>{}};
        let _operation = OPERATIONS.lock().await;
        let result = async {
            let settings: UpdateSettings = load(SETTINGS)?;
            validate(&settings)?;
            let mut state: State = load(STATE)?;
            bind_source(&mut state, &settings.repository);
            reconcile(&mut state)?;
            if state.installing
                || !settings.enabled
                || !cfg!(windows)
                || crate::config::config_dir()
                    .join("foreground-instance.txt")
                    .exists()
            {
                return Ok::<_, anyhow::Error>(());
            }
            let now = crate::config::unix_now();
            let operation = async {
                if now - state.checked_at >= i64::from(settings.check_interval_minutes) * 60 {
                    check_inner(&settings, &mut state).await?;
                }
                if settings.auto_download
                    && state.available.is_some()
                    && state.downloaded_sha256.is_none()
                    && now - state.last_download_attempt >= 300
                {
                    download_inner(&settings, &mut state).await?;
                }
                if settings.auto_install
                    && state.downloaded_sha256.is_some()
                    && now - state.last_install_attempt >= 300
                {
                    if settings.auto_install_when_idle {
                        install_inner(&settings, &mut state, None, false).await?;
                    } else if let Some(slot) =
                        install_slot_in(&settings, crate::config::unix_now(), &TimeZone::system())
                    {
                        if state.last_install_slot.as_deref() != Some(&slot) {
                            state.last_install_attempt = now;
                            install_inner(&settings, &mut state, Some(slot), false).await?;
                        }
                    }
                }
                Ok::<_, anyhow::Error>(())
            }
            .await;
            if let Err(error) = operation {
                state.message = format!("{error:#}");
                tracing::warn!("update: {error:#}");
                save_state(&state)?;
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            tracing::warn!("update scheduler: {error:#}");
        }
    }
}

#[cfg(test)]
mod tests;
