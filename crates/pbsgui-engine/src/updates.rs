//! GitHub release discovery, verified staging and scheduled Windows upgrades.
use anyhow::{ensure, Context};
use jiff::{civil::Date, tz::TimeZone, Span, Timestamp};
use pbsgui_ipc::{
    protocol::{DEFAULT_UPDATE_REPOSITORY, EXPERIMENTAL_UPDATE_REPOSITORY},
    UpdateSchedule, UpdateSettings,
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
mod compatibility;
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
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    #[serde(skip)]
    transient: bool,
    repository: String,
    selected_release: Option<String>,
    reviewed_release: Option<Release>,
    switch_contract: Option<compatibility::Contract>,
    compatibility_review: Option<String>,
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
fn installed_repository(configured: &str) -> &str {
    option_env!("PBSGUI_RELEASE_REPOSITORY").unwrap_or_else(|| {
        if version(current()).is_some_and(|v| {
            v.pre.as_str().starts_with("cs.rc.") || v.pre.as_str().starts_with("cormier-core.")
        }) {
            EXPERIMENTAL_UPDATE_REPOSITORY
        } else {
            configured
        }
    })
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
    Ok(value.to_owned())
}
fn has_legacy_selection(state: &State) -> bool {
    state.repository.is_empty()
        && (state.checked_at != 0
            || state.available.is_some()
            || state.downloaded_sha256.is_some()
            || state.installing)
}
fn bind_source(state: &mut State, repository: &str) {
    if state.repository.is_empty() {
        state.repository = if has_legacy_selection(state) {
            EXPERIMENTAL_UPDATE_REPOSITORY.into()
        } else {
            repository.into()
        };
    }
    if !state.repository.eq_ignore_ascii_case(repository) {
        *state = State {
            repository: repository.into(),
            message: "Repository changed; check for updates from this source.".into(),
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
fn resolve_settings(
    saved: Option<Value>,
    previous_state: impl FnOnce() -> Option<State>,
) -> anyhow::Result<UpdateSettings> {
    let source_is_saved = saved
        .as_ref()
        .is_some_and(|value| value.get("repository").is_some());
    let mut settings: UpdateSettings = saved
        .map(serde_json::from_value)
        .transpose()?
        .unwrap_or_default();
    // Older installations could check the fork for updates without ever saving
    // settings. Their signed updater state records that existing choice.
    if !source_is_saved
        && previous_state().is_some_and(|state| {
            state.selected_release.is_none()
                && (state
                    .repository
                    .eq_ignore_ascii_case(EXPERIMENTAL_UPDATE_REPOSITORY)
                    || has_legacy_selection(&state))
        })
    {
        settings.repository = EXPERIMENTAL_UPDATE_REPOSITORY.into();
    }
    Ok(settings)
}
fn load_settings() -> anyhow::Result<UpdateSettings> {
    resolve_settings(load(SETTINGS)?, || load(STATE).ok())
}
fn source_switch_pending(source: &str) -> anyhow::Result<bool> {
    let state: State = load(STATE)?;
    Ok(state.repository.eq_ignore_ascii_case(source) && state.selected_release.is_some())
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
            | pbsgui_ipc::Request::ListUpdateReleases { .. }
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
fn valid_release_tag(tag: &str) -> bool {
    tag.len() <= 128
        && version(tag).is_some()
        && tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_+".contains(&b))
}
fn package_path(release: &Release) -> anyhow::Result<PathBuf> {
    ensure!(valid_release_tag(&release.tag), "Invalid release tag");
    ensure!(
        release.asset == format!("pbsgui-windows-{}-windows-x64.zip", release.tag)
            || release.asset == online_asset(&release.tag)
            || original_online_asset(&release.tag).as_deref() == Some(release.asset.as_str()),
        "Unexpected update package"
    );
    let root = directory().join(&release.tag);
    crate::sql::native::no_reparse(&root)?;
    Ok(root.join(&release.asset))
}
fn online_asset(tag: &str) -> String {
    format!(
        "pbsgui_{}_x64-setup-online.exe",
        tag.trim_start_matches('v')
    )
}
fn original_online_asset(tag: &str) -> Option<String> {
    let version = version(tag)?;
    Some(format!(
        "pbsgui_{}.{}.{}_x64-setup-online.exe",
        version.major, version.minor, version.patch
    ))
}
fn needs_manual_installer(source: &str, release: &Release) -> bool {
    source.eq_ignore_ascii_case(DEFAULT_UPDATE_REPOSITORY) && release.asset.ends_with(".exe")
}
fn manual_switch(state: &State) -> bool {
    state.selected_release.is_some()
        && !state
            .switch_contract
            .is_some_and(compatibility::Contract::reads_configuration)
}
fn github_digest(value: &str) -> Option<&str> {
    value.strip_prefix("sha256:").filter(|hash| {
        hash.len() == 64
            && hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}
fn compatible_releases(
    releases: &Value,
    source: &str,
    include_prereleases: bool,
) -> Vec<(semver::Version, Release)> {
    let Some(releases) = releases.as_array() else {
        return Vec::new();
    };
    releases
        .iter()
        .filter_map(|release| {
            let tag = release["tag_name"].as_str()?;
            let candidate = version(tag)?;
            let prerelease = release["prerelease"] == true || !candidate.pre.is_empty();
            if !valid_release_tag(tag)
                || release["draft"] == true
                || (prerelease && !include_prereleases)
            {
                return None;
            }
            let assets = release["assets"].as_array()?;
            let online = online_asset(tag);
            let legacy = format!("pbsgui-windows-{tag}-windows-x64.zip");
            // Prefer the version-matched online installer for app and relay updates.
            // Older repositories can still supply a complete legacy ZIP release.
            let find_online = |name: &str| {
                assets.iter().find(|a| {
                    a["name"] == name
                        && a["state"] == "uploaded"
                        && a["digest"].as_str().and_then(github_digest).is_some()
                })
            };
            let archive = assets.iter().find(|a| {
                a["name"] == legacy
                    && a["state"] == "uploaded"
                    && assets.iter().any(|sum| {
                        sum["name"] == format!("{legacy}.sha256") && sum["state"] == "uploaded"
                    })
            });
            let file = if source.eq_ignore_ascii_case(DEFAULT_UPDATE_REPOSITORY) {
                archive
                    .or_else(|| find_online(&online))
                    .or_else(|| original_online_asset(tag).and_then(|name| find_online(&name)))
            } else {
                find_online(&online).or(archive)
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
                    prerelease,
                    asset,
                    size,
                    digest: file["digest"].as_str().map(str::to_owned),
                },
            ))
        })
        .collect()
}
fn choose_release(releases: &Value, settings: &UpdateSettings, installed: &str) -> Option<Release> {
    let installed = version(installed)?;
    compatible_releases(releases, &settings.repository, settings.include_prereleases)
        .into_iter()
        .filter(|(candidate, _)| candidate > &installed)
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, release)| release)
}
fn select_source_release(
    releases: &Value,
    tag: &str,
    settings: &UpdateSettings,
) -> Option<Release> {
    compatible_releases(releases, &settings.repository, settings.include_prereleases)
        .into_iter()
        .find_map(|(_, release)| (release.tag == tag).then_some(release))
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
async fn recent_releases(source: &str) -> anyhow::Result<Value> {
    let body = bytes(
        &format!(
            "https://api.github.com/repos/{}/releases?per_page=100",
            source
        ),
        4 * 1024 * 1024,
    )
    .await?;
    Ok(serde_json::from_slice(&body)?)
}
pub async fn list_releases(source: &str, include_prereleases: bool) -> anyhow::Result<Value> {
    let source = repository(source)?;
    let mut versions = compatible_releases(
        &recent_releases(&source).await?,
        &source,
        include_prereleases,
    );
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    let releases: Vec<_> = versions
        .into_iter()
        .map(|(_, release)| json!({"tag":release.tag,"prerelease":release.prerelease}))
        .collect();
    Ok(json!({"repository":source,"releases":releases}))
}
async fn check_inner(settings: &UpdateSettings, state: &mut State) -> anyhow::Result<()> {
    bind_source(state, &settings.repository);
    state.checked_at = crate::config::unix_now();
    state.message = "Checking GitHub releases".into();
    save_state(state)?;
    let releases = recent_releases(&settings.repository).await?;
    let available = match &state.selected_release {
        Some(tag) => select_source_release(&releases, tag, settings)
            .filter(|release| state.reviewed_release.as_ref() == Some(release)),
        None => choose_release(&releases, settings, current()),
    };
    select_available(state, available);
    if state.available.is_none() && state.selected_release.is_some() {
        state.message =
            "The selected package changed or is unavailable. Review the release in Update checks."
                .into();
    }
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
        .context("No completed release is available for download")?;
    ensure!(
        settings.include_prereleases || !release.prerelease,
        "This release is outside the selected update channel"
    );
    let path = package_path(&release)?;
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
    let expected = if release.asset.ends_with(".exe") {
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
    ensure!(
        !needs_manual_installer(&state.repository, release),
        "The original desktop installer must be run manually"
    );
    let package = package_path(release)?;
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
) -> anyhow::Result<()> {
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
        let latest: UpdateSettings = load_settings()?;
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
        !needs_manual_installer(&settings.repository, release),
        "The original desktop installer must be run manually"
    );
    if let Some(selected) = &state.selected_release {
        ensure!(
            selected == &release.tag && state.reviewed_release.as_ref() == Some(release),
            "Review and download the selected source release before installing"
        );
        ensure!(!manual_switch(state), "This release requires manual installation because configuration compatibility could not be verified");
        if let Some(review) =
            compatibility::review(&settings.repository, release, state.switch_contract)?
        {
            ensure!(review["token"].as_str() == state.compatibility_review.as_deref(),
                "Release compatibility has changed. Review the version again in Update checks before installing");
        }
    } else {
        ensure!(
            version(&release.tag) > version(current()),
            "The downloaded release is not newer than the running version"
        );
    }
    ensure!(
        settings.include_prereleases || !release.prerelease,
        "This release is outside the selected update channel"
    );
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
        state.installing = false;
        state.message = format!("Could not start the update helper: {error}");
        save_state(state).context("Could not save the update helper startup failure")?;
        INSTALLING.store(false, Ordering::SeqCst);
        return Err(error.into());
    }
    Ok(())
}
fn reconcile(state: &mut State) -> anyhow::Result<()> {
    if !state.installing {
        return Ok(());
    }
    if reconcile_helper_result(state, &directory())? {
        save_state(state)?;
        INSTALLING.store(false, Ordering::SeqCst);
    } else if crate::config::unix_now() - state.last_install_attempt > 1800 {
        let message = "Update helper did not report completion within 30 minutes. Application operations remain paused; review the update log and helper process before recovery.";
        if state.message != message {
            state.message = message.into();
            save_state(state)?;
        }
    }
    Ok(())
}

fn reconcile_helper_result(state: &mut State, update_dir: &Path) -> anyhow::Result<bool> {
    let manifest: Value = serde_json::from_slice(&pbsgui_core::storage::read(
        update_dir.join("install-manifest.json"),
    )?)?;
    let result = PathBuf::from(
        manifest["result_path"]
            .as_str()
            .context("Invalid updater result path")?,
    );
    ensure!(
        result.parent() == Some(update_dir),
        "Invalid updater result directory"
    );
    let bytes = match pbsgui_core::storage::read(result) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let result: Value = serde_json::from_slice(&bytes)?;
    let success = result["success"]
        .as_bool()
        .context("Invalid updater result status")?;
    state.installing = false;
    state.message = result["message"]
        .as_str()
        .unwrap_or("Update helper finished")
        .into();
    if success {
        state.available = None;
        state.downloaded_sha256 = None;
        state.selected_release = None;
        state.reviewed_release = None;
        state.switch_contract = None;
        state.compatibility_review = None;
    }
    if result["deferred"] == true {
        state.last_install_slot = None;
    }
    Ok(true)
}
pub fn initialize() {
    let Ok(_operation) = OPERATIONS.try_lock() else {
        return;
    };
    let result = (|| {
        let mut state = load::<State>(STATE)?;
        INSTALLING.store(state.installing, Ordering::SeqCst);
        reconcile(&mut state)
    })();
    if let Err(error) = result {
        tracing::debug!("Could not reconcile update state: {error:#}");
    }
}
pub fn status() -> anyhow::Result<Value> {
    let settings: UpdateSettings = load_settings()?;
    let installed = version(current());
    let current_repository = installed_repository(&settings.repository);
    let mut state: State = load(STATE)?;
    bind_source(&mut state, &settings.repository);
    if state.selected_release.is_none()
        && state
            .available
            .as_ref()
            .is_some_and(|r| version(&r.tag) <= version(current()))
    {
        state.available = None;
        state.downloaded_sha256 = None;
    }
    let support = install_directory();
    let manual_install = manual_switch(&state)
        || state
            .available
            .as_ref()
            .is_some_and(|release| needs_manual_installer(&settings.repository, release));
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
        json!({"repository":format!("https://github.com/{}",settings.repository),"current_version":current(),"current_repository":format!("https://github.com/{current_repository}"),"current_changelog":installed.map(|v|format!("https://github.com/{current_repository}/releases/tag/v{v}")),"settings":settings,
        "server_time":Timestamp::now().to_zoned_datetime(TimeZone::system()).to_string(),"available":state.available,"selected_release":state.selected_release,"manual_install":manual_install,
        "checked_at":state.checked_at,"downloaded":state.downloaded_sha256.is_some(),"installing":state.installing,
        "message":message,"installation_blockers":blockers,"recovery_notes":recovery_notes,"can_install":support.is_ok(),"installation_note":support.err().map(|e|e.to_string())}),
    )
}
pub async fn configure(
    mut settings: UpdateSettings,
    selected_release: Option<String>,
    compatibility_review: Option<String>,
) -> anyhow::Result<Value> {
    settings.repository = repository(&settings.repository)?;
    validate(&settings)?;
    let _operation = OPERATIONS.lock().await;
    if settings.auto_install {
        install_directory()?;
    }
    let previous_settings = load_settings()?;
    let source_changed = !settings
        .repository
        .eq_ignore_ascii_case(&previous_settings.repository);
    let channel_changed = settings.include_prereleases != previous_settings.include_prereleases;
    let previous_state: State = load(STATE)?;
    ensure!(
        !previous_state.installing,
        "An update installation is in progress"
    );
    let mut state = previous_state.clone();
    bind_source(&mut state, &settings.repository);
    let switching = source_changed || channel_changed || selected_release.is_some();
    let selection = if switching {
        ensure!(
            source_changed || channel_changed || state.selected_release.is_some(),
            "Select a release when switching repositories or release channels"
        );
        let tag = selected_release
            .as_deref()
            .context("Select the release to use from the new source or channel")?;
        ensure!(valid_release_tag(tag), "Invalid release tag");
        let releases = recent_releases(&settings.repository).await?;
        let release = select_source_release(&releases, tag, &settings)
            .context("The selected release is unavailable or outside the chosen channel")?;
        let contract = releases
            .as_array()
            .and_then(|releases| releases.iter().find(|entry| entry["tag_name"] == tag))
            .and_then(|entry| entry["body"].as_str())
            .and_then(compatibility::Contract::from_release);
        Some((release, contract))
    } else {
        None
    };
    let _configuration = crate::configuration::GATE.write().await;
    if let Some((release, contract)) = selection {
        let impact = compatibility::review(&settings.repository, &release, contract)?;
        if let Some(impact) = impact {
            if impact["token"].as_str() != compatibility_review.as_deref() {
                return Ok(json!({"compatibility_review":impact}));
            }
        }
        let tag = release.tag.clone();
        state.switch_contract = contract;
        state.compatibility_review = compatibility_review;
        state.reviewed_release = Some(release.clone());
        state.selected_release = Some(tag.into());
        state.checked_at = crate::config::unix_now();
        select_available(&mut state, Some(release));
        state.message = format!(
            "Release {} selected. Review and install it from Available update.",
            state.selected_release.as_deref().unwrap()
        );
    }
    let serialized = crate::signed::serialize(&settings)?;
    save_state(&state)?;
    if let Err(error) =
        crate::signed::write_atomic(&crate::config::config_dir().join(SETTINGS), &serialized)
    {
        save_state(&previous_state)
            .context("Could not restore updater state after a failed settings save")?;
        return Err(error.into());
    }
    status()
}
pub async fn action(action: &str) -> anyhow::Result<Value> {
    let _operation = OPERATIONS.lock().await;
    let settings: UpdateSettings = load_settings()?;
    let mut state: State = load(STATE)?;
    bind_source(&mut state, &settings.repository);
    reconcile(&mut state)?;
    ensure!(!state.installing, "An update installation is in progress");
    let result = match action {
        "check" => check_inner(&settings, &mut state).await,
        "download" => download_inner(&settings, &mut state).await,
        "install" => install_inner(&settings, &mut state, None).await,
        "download_install" => {
            async {
                download_inner(&settings, &mut state).await?;
                install_inner(&settings, &mut state, None).await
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
            let settings: UpdateSettings = load_settings()?;
            validate(&settings)?;
            let mut state: State = load(STATE)?;
            bind_source(&mut state, &settings.repository);
            reconcile(&mut state)?;
            if state.installing
                || state.selected_release.is_some()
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
                    && state.available.as_ref().is_some_and(|release| {
                        !needs_manual_installer(&settings.repository, release)
                    })
                    && now - state.last_install_attempt >= 300
                {
                    if settings.auto_install_when_idle {
                        install_inner(&settings, &mut state, None).await?;
                    } else if let Some(slot) =
                        install_slot_in(&settings, crate::config::unix_now(), &TimeZone::system())
                    {
                        if state.last_install_slot.as_deref() != Some(&slot) {
                            state.last_install_attempt = now;
                            install_inner(&settings, &mut state, Some(slot)).await?;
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
