//! Controller-directed upgrades of idle, enrolled SQL-host services.
use super::*;
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use tokio::io::{AsyncRead, AsyncWriteExt};

pub const MAX_RELAY_UPDATE: u64 = 256 * 1024 * 1024;

#[derive(Default)]
struct Progress {
    task: Option<crate::tasks::Run>,
    message: String,
    queued: bool,
    running: bool,
    attempted: i64,
    expected: Option<semver::Version>,
}
static PROGRESS: OnceLock<Mutex<BTreeMap<String, Progress>>> = OnceLock::new();
static RESERVED: AtomicBool = AtomicBool::new(false);
fn progress() -> &'static Mutex<BTreeMap<String, Progress>> {
    PROGRESS.get_or_init(Default::default)
}
pub fn message(name: &str) -> Option<String> {
    progress()
        .lock()
        .unwrap()
        .get(name)
        .map(|p| p.message.clone())
}
pub fn updating(name: &str) -> bool {
    progress()
        .lock()
        .unwrap()
        .get(name)
        .is_some_and(|p| p.running)
}
pub fn observe(name: &str, remote: Option<&str>) {
    if let Some(p) = progress().lock().unwrap().get_mut(name) {
        observe_progress(p, remote, crate::config::unix_now());
    }
}
fn observe_progress(progress: &mut Progress, remote: Option<&str>, now: i64) {
    if progress.expected.is_some() && remote.and_then(version) == progress.expected {
        progress.running = false;
        progress.queued = false;
        progress.expected = None;
        progress.message = "Relay updated and reconnected".into();
        if let Some(task) = progress.task.take() {
            let _ = task.finish(true, &progress.message);
        }
    } else if progress.running && now - progress.attempted > 1200 {
        progress.running = false;
        progress.message = "Relay did not reconnect with the expected version. Review its installer result or retry.".into();
        if let Some(task) = progress.task.take() {
            let _ = task.finish(false, &progress.message);
        }
    }
}
fn record_install_reply(progress: &mut Progress, result: anyhow::Result<Value>) {
    if !progress.running {
        return; // Reconnection may have already completed the task.
    }
    progress.message = match result {
        Ok(_) => "Installer started; waiting for the updated relay to reconnect".into(),
        Err(error)
            if error.downcast_ref::<std::io::Error>().is_some_and(|io| {
                matches!(
                    io.kind(),
                    std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::ConnectionAborted
                        | std::io::ErrorKind::BrokenPipe
                        | std::io::ErrorKind::UnexpectedEof
                )
            }) =>
        {
            "Update session closed; waiting for the relay to reconnect at the expected version"
                .into()
        }
        Err(error) => {
            progress.running = false;
            format!("Relay update failed/deferred: {error:#}")
        }
    };
    if progress.running {
        if let Some(task) = &progress.task {
            task.stage("reconnect", &progress.message);
        }
    } else if let Some(task) = progress.task.take() {
        let _ = task.finish(false, &progress.message);
    }
}
pub fn busy() -> bool {
    if installing() {
        initialize();
    }
    RESERVED.load(Ordering::SeqCst) || installing()
}
pub struct Reservation;
impl Drop for Reservation {
    fn drop(&mut self) {
        RESERVED.store(false, Ordering::SeqCst);
    }
}
pub fn reserve() -> anyhow::Result<Reservation> {
    ensure!(
        !installing()
            && RESERVED
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok(),
        "A relay update is already in progress"
    );
    Ok(Reservation)
}
fn older(agent: &str, controller: &str) -> bool {
    match (version(agent), version(controller)) {
        (Some(a), Some(c)) => a < c,
        _ => false,
    }
}
pub fn enqueue(name: &str) -> anyhow::Result<()> {
    let agents = crate::relay::setup::agent_infos();
    let agent = agents
        .iter()
        .find(|a| a.name == name)
        .context("Relay is not enrolled")?;
    ensure!(
        agent.connected,
        "Relay is offline; reconnect it before requesting an update"
    );
    ensure!(
        agent.managed && agent.update_capable,
        "Install the current service-only package locally once to enable remote updates"
    );
    ensure!(
        pbsgui_core::proxy::load()?.url.is_none() || agent.update_transfer_capable,
        "This relay needs one local or WinRM upgrade before it can receive packages through the controller proxy"
    );
    ensure!(
        agent
            .version
            .as_deref()
            .is_some_and(|v| older(v, current())),
        "Relay is already current or newer; downgrades are not pushed"
    );
    let mut entries = progress().lock().unwrap();
    let entry = entries.entry(name.into()).or_default();
    ensure!(!entry.running, "Relay update is already in progress");
    entry.queued = true;
    entry.message = "Queued: waiting for jobs and transfers to finish".into();
    entry.attempted = 0;
    Ok(())
}
/// Download only the exact controller release and reuse the verified payload
/// and rollback helper. No jobs, staging files or enrollment records are removed.
pub async fn install(source: &str, tag: &str) -> anyhow::Result<Value> {
    ensure!(
        crate::relay::managed_agent::enabled(),
        "Remote updates require an enrolled service-only installation"
    );
    validate_target(tag)?;
    let repository = repository(source)?;
    install_directory()?; // Validate Windows service ownership before downloading.
    let metadata: Value = serde_json::from_slice(
        &bytes(
            &format!("https://api.github.com/repos/{repository}/releases/tags/{tag}"),
            2 * 1024 * 1024,
        )
        .await?,
    )?;
    ensure!(
        metadata["tag_name"] == tag && metadata["draft"] == false,
        "Controller release is not published"
    );
    let settings = UpdateSettings {
        repository,
        include_prereleases: true,
        ..Default::default()
    };
    let release = choose_release(&json!([metadata]), &settings, current())
        .context("Controller release is missing its verified Windows package")?;
    ensure!(
        release.tag == tag,
        "Release tag changed during relay update"
    );
    let _operation = OPERATIONS.lock().await;
    let mut state = State {
        repository: settings.repository.clone(),
        available: Some(release),
        ..Default::default()
    };
    reconcile(&mut state)?;
    download_inner(&settings, &mut state).await?;
    start_staged(&settings, &mut state, tag).await
}

fn validate_target(tag: &str) -> anyhow::Result<()> {
    let target = version(tag).context("Invalid controller release")?;
    ensure!(
        valid_release_tag(tag)
            && tag == format!("v{target}")
            && version(current()).is_some_and(|v| target > v),
        "Relay updates require a newer exact release tag"
    );
    Ok(())
}

async fn start_staged(
    settings: &UpdateSettings,
    state: &mut State,
    tag: &str,
) -> anyhow::Result<Value> {
    install_inner(settings, state, None).await?;
    Ok(
        json!({"message":"Verified update installer started; relay will reconnect after restart","version":tag}),
    )
}

pub async fn install_stream<R: AsyncRead + Unpin>(
    stream: &mut R,
    tag: &str,
    size: u64,
    expected: &str,
) -> anyhow::Result<Value> {
    ensure!(
        crate::relay::managed_agent::enabled(),
        "Relayed updates require an enrolled service-only installation"
    );
    validate_target(tag)?;
    install_directory()?;
    ensure!(
        (1..=MAX_RELAY_UPDATE).contains(&size)
            && github_digest(&format!("sha256:{expected}")).is_some(),
        "Invalid relay update size or checksum"
    );
    let _operation = OPERATIONS.lock().await;
    ensure!(!installing(), "A relay installation is already active");
    let release = Release {
        tag: tag.to_owned(),
        prerelease: version(tag).is_some_and(|v| !v.pre.is_empty()),
        asset: format!("pbsgui-windows-{tag}-windows-x64.zip"),
        size,
        digest: Some(format!("sha256:{expected}")),
    };
    let path = package_path(&release)?;
    let staging = path.with_extension("partial");
    crate::sql::native::no_reparse(&staging)?;
    crate::sql::native::no_reparse(&path)?;
    tokio::fs::create_dir_all(path.parent().context("Missing update package folder")?).await?;
    let result = tokio::time::timeout(Duration::from_secs(900), async {
        let mut file = tokio::fs::File::create(&staging).await?;
        receive_update(stream, &mut file, size, expected).await?;
        file.sync_all().await?;
        drop(file);
        if path.exists() {
            tokio::fs::remove_file(&path).await?;
        }
        tokio::fs::rename(&staging, &path).await?;
        Ok::<_, anyhow::Error>(())
    })
    .await
    .context("Timed out receiving the verified relay update");
    if !matches!(&result, Ok(Ok(()))) {
        let _ = tokio::fs::remove_file(&staging).await;
    }
    result??;
    let mut settings = load_settings()?;
    settings.include_prereleases = true;
    let mut state = State {
        repository: settings.repository.clone(),
        available: Some(release),
        downloaded_sha256: Some(expected.to_owned()),
        ..Default::default()
    };
    start_staged(&settings, &mut state, tag).await
}

async fn receive_update<R: AsyncRead + Unpin, W: tokio::io::AsyncWrite + Unpin>(
    stream: &mut R,
    file: &mut W,
    size: u64,
    expected: &str,
) -> anyhow::Result<()> {
    use crate::relay::proto::{read_frame, ControlMsg, Frame};
    let mut received = 0;
    let mut hash = Sha256::new();
    loop {
        match read_frame(stream).await? {
            Some(Frame::Data(data)) => {
                received += data.len() as u64;
                ensure!(received <= size, "Relay update exceeded its declared size");
                file.write_all(&data).await?;
                hash.update(data);
            }
            Some(Frame::Control(ControlMsg::End { ok: true, .. })) => break,
            _ => anyhow::bail!("Relay update transfer did not finish"),
        }
    }
    ensure!(
        received == size && format!("{:x}", hash.finalize()) == expected,
        "Relay update checksum did not match"
    );
    Ok(())
}
pub async fn run() {
    loop {
        tokio::time::sleep(Duration::from_secs(15)).await;
        if installing() {
            continue;
        }
        let settings = match load_settings() {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("relay update settings: {e:#}");
                continue;
            }
        };
        if source_switch_pending(&settings.repository).unwrap_or(true) {
            continue;
        }
        let agents = crate::relay::setup::agent_infos();
        let mut controller_package = None;
        for agent in agents {
            let behind = agent
                .version
                .as_deref()
                .is_some_and(|v| older(v, current()));
            observe(&agent.name, agent.version.as_deref());
            if !agent.connected || !agent.managed || !agent.update_capable || !behind {
                continue;
            }
            let now = crate::config::unix_now();
            let queued = {
                let mut entries = progress().lock().unwrap();
                let p = entries.entry(agent.name.clone()).or_default();
                (p.queued || settings.update_relay_agents_asap)
                    && !p.running
                    && now - p.attempted >= 300
            };
            if !queued {
                continue;
            }
            let through_controller = match pbsgui_core::proxy::load() {
                Ok(proxy) => proxy.url.is_some(),
                Err(error) => {
                    tracing::warn!("Relay update proxy settings: {error:#}");
                    continue;
                }
            };
            if through_controller && !agent.update_transfer_capable {
                let mut entries = progress().lock().unwrap();
                let p = entries.entry(agent.name.clone()).or_default();
                p.queued = false;
                p.attempted = now;
                p.message = "Install the current relay package locally or use Push upgrade once to enable updates through the controller proxy.".into();
                continue;
            }
            let Ok(_activity) = ACTIVITY.try_write() else {
                continue;
            };
            // The activity lock excludes job launches. Recheck settings after
            // acquiring it so disabling automatic relay updates takes effect.
            let latest = match load_settings() {
                Ok(s) => s,
                Err(_) => continue,
            };
            if latest.repository != settings.repository
                || source_switch_pending(&latest.repository).unwrap_or(true)
                || (!latest.update_relay_agents_asap
                    && !progress()
                        .lock()
                        .unwrap()
                        .get(&agent.name)
                        .is_some_and(|p| p.queued))
            {
                continue;
            }
            {
                let mut entries = progress().lock().unwrap();
                let p = entries.get_mut(&agent.name).unwrap();
                let (events, _) = tokio::sync::mpsc::channel(1);
                let task = match crate::tasks::Run::begin(
                    "relay_update",
                    &format!("Update relay {}", agent.name),
                    None,
                    &format!("{}:{}", agent.name, current()),
                    &[
                        ("install", "Download and install"),
                        ("reconnect", "Wait for verified reconnection"),
                    ],
                    events,
                ) {
                    Ok(task) => task,
                    Err(error) => {
                        p.message = format!(
                            "Update did not start: task history could not be retained: {error:#}"
                        );
                        continue;
                    }
                };
                task.stage(
                    "install",
                    "Downloading and installing the matching controller version",
                );
                p.task = Some(task);
                p.running = true;
                p.queued = false;
                p.attempted = now;
                p.expected = version(current());
                p.message =
                    "Downloading and installing the controller version; waiting for reconnection"
                        .into();
            }
            let tag = format!("v{}", version(current()).unwrap());
            let result = async {
                let server =
                    crate::relay::server::global().context("Relay listener is unavailable")?;
                if through_controller {
                    if controller_package.is_none() {
                        controller_package = Some(remote::package().await?);
                    }
                    let (path, hash, _) = controller_package
                        .as_ref()
                        .context("Relay package is unavailable")?;
                    server.send_update(&agent.name, path, hash, &tag).await
                } else {
                    server
                        .manage(
                            &agent.name,
                            crate::relay::proto::ManagedAction::Update {
                                repository: installed_repository(&settings.repository).to_owned(),
                                tag,
                            },
                        )
                        .await
                }
            }
            .await;
            let mut entries = progress().lock().unwrap();
            record_install_reply(entries.get_mut(&agent.name).unwrap(), result);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn transferred_update_requires_an_exact_length_checksum_and_success_frame() {
        use crate::relay::proto::{write_control, write_data, ControlMsg};
        let package = b"fixture update package";
        let hash = format!("{:x}", Sha256::digest(package));
        for (size, digest, finished, accepted) in [
            (package.len() as u64, hash.as_str(), true, true),
            (package.len() as u64 - 1, hash.as_str(), true, false),
            (package.len() as u64, hash.as_str(), false, false),
            (package.len() as u64, "different", true, false),
        ] {
            let (mut sender, mut receiver) = tokio::io::duplex(256);
            write_data(&mut sender, package).await.unwrap();
            if finished {
                write_control(
                    &mut sender,
                    &ControlMsg::End {
                        ok: true,
                        error: None,
                    },
                )
                .await
                .unwrap();
            }
            drop(sender);
            let mut output = Vec::new();
            let result = receive_update(&mut receiver, &mut output, size, digest).await;
            assert_eq!(result.is_ok(), accepted);
            if accepted {
                assert_eq!(output, package);
            }
        }
    }

    fn pending() -> Progress {
        Progress {
            running: true,
            attempted: 100,
            expected: version("0.4.0-cs.rc.40"),
            ..Progress::default()
        }
    }

    #[test]
    fn reset_waits_for_the_expected_relay_version() {
        let mut progress = pending();
        let reset = std::io::Error::new(std::io::ErrorKind::ConnectionReset, "test reset");
        record_install_reply(&mut progress, Err(reset.into()));
        assert!(progress.running);
        assert!(progress.message.contains("waiting for the relay"));
        observe_progress(&mut progress, None, 110);
        observe_progress(&mut progress, Some("0.4.0-cs.rc.39"), 120);
        assert!(progress.running);
        observe_progress(&mut progress, Some("0.4.0-cs.rc.40 (test build)"), 130);
        assert!(!progress.running);
        assert_eq!(progress.message, "Relay updated and reconnected");
    }

    #[test]
    fn late_reply_and_old_failure_do_not_override_verified_reconnection() {
        let mut progress = pending();
        observe_progress(&mut progress, Some("0.4.0-cs.rc.40"), 110);
        record_install_reply(&mut progress, Err(anyhow::anyhow!("late failure")));
        assert_eq!(progress.message, "Relay updated and reconnected");

        let mut progress = pending();
        record_install_reply(&mut progress, Err(anyhow::anyhow!("installer refused")));
        assert!(!progress.running);
        assert!(progress.message.contains("installer refused"));
        observe_progress(&mut progress, Some("0.4.0-cs.rc.40"), 120);
        assert_eq!(progress.message, "Relay updated and reconnected");
    }

    #[test]
    fn uncertain_updates_still_expire_without_a_matching_reconnection() {
        let mut progress = pending();
        record_install_reply(&mut progress, Ok(json!({})));
        observe_progress(&mut progress, Some("0.4.0-cs.rc.39"), 1301);
        assert!(!progress.running);
        assert!(progress.message.contains("did not reconnect"));
    }

    #[test]
    fn only_older_relays_are_update_candidates() {
        assert!(older("0.4.0-cs.rc.28 (hash)", "0.4.0-cs.rc.29"));
        assert!(!older("0.4.0-cs.rc.29", "0.4.0-cs.rc.29"));
        assert!(!older("0.4.0-cs.rc.30", "0.4.0-cs.rc.29"));
        assert!(!older("unknown", "0.4.0-cs.rc.29"));
    }
}
