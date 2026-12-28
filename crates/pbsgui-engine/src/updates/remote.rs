//! Reviewed one-time WinRM bootstrap. No Windows password is persisted or logged.
use super::*;
pub mod batch;
use pbsgui_ipc::{RemoteServiceOptions, RemoteServiceTarget};
use std::{
    collections::BTreeMap,
    sync::{Mutex, OnceLock},
};
#[cfg(windows)]
use tokio::io::{AsyncReadExt, AsyncWriteExt};
#[derive(Clone)]
struct Review {
    binding: String,
    machine: String,
    existing_sha: Option<String>,
    computer: String,
    firewall_address: Option<std::net::IpAddr>,
    options: RemoteServiceOptions,
    repository: String,
    expires: i64,
}
static REVIEWS: OnceLock<Mutex<BTreeMap<String, Review>>> = OnceLock::new();
static RESULTS: OnceLock<Mutex<BTreeMap<String, Value>>> = OnceLock::new();
static PREVIEWS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
static INSTALLS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
fn reviews() -> &'static Mutex<BTreeMap<String, Review>> {
    REVIEWS.get_or_init(Default::default)
}
fn results() -> &'static Mutex<BTreeMap<String, Value>> {
    RESULTS.get_or_init(Default::default)
}
fn binding(t: &RemoteServiceTarget) -> String {
    format!(
        "{}|{}|{}|{}|{:?}",
        t.server.to_ascii_lowercase(),
        t.port,
        t.kerberos,
        t.credentials.username,
        t.upgrade_agent
    )
}
static UPGRADING: AtomicBool = AtomicBool::new(false);
pub fn upgrading() -> bool {
    UPGRADING.load(Ordering::SeqCst)
}
struct UpgradeFlag(bool);
impl Drop for UpgradeFlag {
    fn drop(&mut self) {
        if self.0 {
            UPGRADING.store(false, Ordering::SeqCst);
        }
    }
}
fn upgrade_agent(
    target: &RemoteServiceTarget,
) -> anyhow::Result<Option<pbsgui_ipc::RelayAgentInfo>> {
    let Some(name) = &target.upgrade_agent else {
        return Ok(None);
    };
    crate::relay::management::validate_name(name)?;
    let agent = crate::relay::setup::agent_infos()
        .into_iter()
        .find(|a| a.name == *name)
        .context("Select an existing enrolled relay")?;
    ensure!(
        agent.connected && agent.managed,
        "The enrolled service must be connected before a push upgrade"
    );
    ensure!(
        agent
            .version
            .as_deref()
            .and_then(version)
            .zip(version(current()))
            .is_some(),
        "The relay and controller must report known versions"
    );
    Ok(Some(agent))
}
fn upgrade_identity(agent: &pbsgui_ipc::RelayAgentInfo, computer: &str) -> anyhow::Result<()> {
    ensure!(
        agent
            .host
            .as_deref()
            .is_some_and(|host| host.eq_ignore_ascii_case(computer)),
        "WinRM target does not match the connected relay host; no upgrade was started"
    );
    Ok(())
}
fn validate(t: &RemoteServiceTarget) -> anyhow::Result<()> {
    ensure!(
        cfg!(windows),
        "Remote service installation requires a Windows PBSGui controller"
    );
    ensure!(
        !t.server.is_empty()
            && t.server.len() <= 253
            && t.server
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
            && !t.server.starts_with('-')
            && !t.server.contains("..")
            && t.port > 0,
        "Enter the remote server DNS name and WinRM port"
    );
    ensure!(
        !t.credentials.username.is_empty()
            && t.credentials.username.len() <= 256
            && !t.credentials.username.chars().any(char::is_control)
            && !t.credentials.password.is_empty()
            && t.credentials.password.len() <= 8192
            && !t.credentials.password.contains('\0'),
        "Enter the one-time Windows administrator credentials"
    );
    Ok(())
}
fn validate_options(o: &RemoteServiceOptions) -> anyhow::Result<()> {
    crate::relay::management::validate_name(&o.name)?;
    crate::relay::management::check_enrollment(&o.name, &o.controller)?;
    ensure!(
        o.install_directory.len() <= 240
            && o.staging_directory.len() <= 240
            && o.writer_identities.len() <= 64
            && o.writer_identities
                .iter()
                .all(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)),
        "Invalid installation or staging options"
    );
    Ok(())
}
#[cfg(windows)]
async fn limited<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut R,
    limit: u64,
) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit + 1).read_to_end(&mut bytes).await?;
    if bytes.len() as u64 > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Remoting output exceeded its limit",
        ));
    }
    Ok(bytes)
}
#[cfg(windows)]
async fn invoke(data: &Value, seconds: u64) -> anyhow::Result<Value> {
    crate::config::ensure_dirs()?;
    let helper = directory().join("remote-bootstrap/Remote-PBSGuiService.ps1");
    crate::sql::native::no_reparse(&helper)?;
    std::fs::create_dir_all(helper.parent().unwrap())?;
    let script = include_bytes!("../../../../scripts/Remote-PBSGuiService.ps1");
    if std::fs::read(&helper).ok().as_deref() != Some(script.as_slice()) {
        crate::signed::write_atomic(&helper, script)?;
    }
    let mut command = tokio::process::Command::new(
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    );
    command
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(&helper)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .creation_flags(0x08000000);
    let mut child = command
        .spawn()
        .context("Starting the Windows remoting helper")?;
    let mut input = child
        .stdin
        .take()
        .context("Remoting helper input is unavailable")?;
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let body = serde_json::to_vec(data)?;
    let work = async {
        input.write_all(&body).await?;
        drop(input);
        let (output, errors, status) = tokio::try_join!(
            limited(&mut stdout, 131072),
            limited(&mut stderr, 32768),
            child.wait()
        )?;
        if !status.success()
            && (String::from_utf8_lossy(&errors).contains("PSSecurityException")
                || String::from_utf8_lossy(&errors).contains("running scripts is disabled"))
        {
            anyhow::bail!("Windows PowerShell policy blocked the bundled helper. Use an approved installation policy; PBSGui did not change execution policy");
        }
        let value: Value = serde_json::from_slice(&output)
            .context("Remoting helper returned an invalid result")?;
        if let Some(error) = value["error"].as_str() {
            anyhow::bail!("{}", error);
        }
        ensure!(
            status.success(),
            "Remote access or installation failed; review target service status before retrying"
        );
        Ok(value)
    };
    tokio::time::timeout(Duration::from_secs(seconds),work).await.context("Remote operation timed out. If installation had started, inspect the target before retrying; enrollment and staged data were retained")?
}
#[cfg(not(windows))]
async fn invoke(_: &Value, _: u64) -> anyhow::Result<Value> {
    anyhow::bail!("Remote deployment requires Windows")
}
fn inspected(
    review: &Review,
    target: &RemoteServiceTarget,
    options: &RemoteServiceOptions,
    source: &str,
) -> anyhow::Result<()> {
    ensure!(
        review.expires >= crate::config::unix_now()
            && review.binding == binding(target)
            && review.options == *options
            && review.repository == source,
        "The reviewed target or options changed or expired. Verify access again"
    );
    Ok(())
}
pub async fn preview(
    target: RemoteServiceTarget,
    options: Option<RemoteServiceOptions>,
    previous: Option<String>,
) -> anyhow::Result<Value> {
    validate(&target)?;
    let agent = upgrade_agent(&target)?;
    if agent.is_none() {
        if let Some(o) = &options {
            validate_options(o)?;
        }
    }
    let _permit = PREVIEWS
        .try_acquire()
        .context("Other access checks are running; retry shortly")?;
    let firewall_address = match options.as_ref().filter(|_| agent.is_none()) {
        Some(options) => {
            let host = options.sql_host.as_deref().unwrap_or(&target.server);
            Some(crate::relay::firewall::resolve_sql_host(host).await?)
        }
        None => None,
    };
    let options = if let Some(agent) = &agent {
        let view = crate::relay::server::global()
            .context("Relay listener unavailable")?
            .manage(&agent.name, crate::relay::proto::ManagedAction::Status)
            .await?;
        let defaults = RemoteServiceOptions {
            name: agent.name.clone(),
            controller: String::new(),
            sql_host: None,
            install_directory: String::new(),
            staging_directory: view["staging_root"]
                .as_str()
                .context("Relay staging root unavailable")?
                .into(),
            add_to_path: false,
            writer_identities: vec![],
        };
        if let Some(selected) = options {
            ensure!(
                selected.name == defaults.name
                    && selected.controller.is_empty()
                    && selected.sql_host.is_none()
                    && selected.staging_directory == defaults.staging_directory
                    && !selected.add_to_path
                    && selected.writer_identities.is_empty(),
                "Push upgrades preserve enrollment, staging and access settings"
            );
            Some(selected)
        } else {
            Some(defaults)
        }
    } else {
        options
    };
    let password = &target.credentials.password;
    let inspection = invoke(
        &json!({"action":"preview","target":target,"options":options,"check_controller":false}),
        90,
    )
    .await
    .map_err(|e| anyhow::anyhow!("{}", format!("{e:#}").replace(password, "[redacted]")))?;
    let selected: RemoteServiceOptions = serde_json::from_value(inspection["options"].clone())?;
    let machine = inspection["machine_id"]
        .as_str()
        .context("Remote machine identity is unavailable")?
        .to_owned();
    let computer = inspection["computer_name"]
        .as_str()
        .context("Remote computer name is unavailable")?
        .to_owned();
    if let Some(agent) = &agent {
        upgrade_identity(agent, &computer)?;
    }
    let existing_sha = inspection["existing_sha"].as_str().map(str::to_owned);
    ensure!(
        agent.is_none()
            || existing_sha
                .as_ref()
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
        "Existing relay executable identity is unavailable"
    );
    let source = load_settings()?.repository;
    let mut leases = reviews().lock().unwrap();
    let now = crate::config::unix_now();
    leases.retain(|_, r| r.expires >= now);
    if let Some(previous) = previous {
        let old = leases
            .get(&previous)
            .context("Previous access review expired; start again")?;
        ensure!(
            old.binding == binding(&target) && old.machine == machine && old.computer == computer,
            "Remote identity changed; start a new access review"
        );
        leases.remove(&previous);
    }
    ensure!(
        leases.len() < 64,
        "Too many active installation reviews; retry after they expire"
    );
    let token = uuid::Uuid::new_v4().to_string();
    leases.insert(
        token.clone(),
        Review {
            binding: binding(&target),
            machine,
            existing_sha,
            computer,
            firewall_address,
            options: selected.clone(),
            repository: source,
            expires: now + 600,
        },
    );
    let mut public = inspection;
    public.as_object_mut().unwrap().remove("machine_id");
    Ok(
        json!({"preview_token":token,"inspection":public,"options":selected,"version":current(),"can_install":options.is_some(),"firewall_address":firewall_address,"message":"Access verified. No remote files, services, firewall or trust settings were changed."}),
    )
}
fn update(id: &str, phase: &str, message: &str, done: bool, success: bool) {
    let mut all = results().lock().unwrap();
    if let Some(v) = all.get_mut(id) {
        if let Some(group) = v["task_group"].as_str() {
            crate::joblog::logs().phase(group, phase, message);
            crate::tasks::external_event(
                group,
                &pbsgui_ipc::Reply::Log {
                    line: message.into(),
                },
            );
        }
        v["phase"] = json!(phase);
        v["message"] = json!(message);
        v["done"] = json!(done);
        v["success"] = json!(success);
        v["updated_at"] = json!(crate::config::unix_now());
    }
}
pub fn status(id: &str) -> anyhow::Result<Value> {
    let all = results().lock().unwrap();
    let mut value = all.get(id).cloned().context("Installation status expired. Check the target and Relay agents before retrying; this never retries an installation automatically")?;
    if let Some(rows) = value["agents"].as_array_mut() {
        for row in rows {
            if let Some(child) = row["id"].as_str().and_then(|id| all.get(id)) {
                *row = child.clone();
            }
        }
    }
    Ok(value)
}
pub(super) async fn package() -> anyhow::Result<(PathBuf, String, String)> {
    let _operation = OPERATIONS.lock().await;
    let mut settings = load_settings()?;
    settings.repository = installed_repository(&settings.repository).to_owned();
    settings.include_prereleases = true;
    let tag = format!(
        "v{}",
        version(current())
            .context("Remote installation requires a published controller release")?
    );
    let metadata: Value = serde_json::from_slice(
        &bytes(
            &format!(
                "https://api.github.com/repos/{}/releases/tags/{tag}",
                settings.repository
            ),
            4 * 1024 * 1024,
        )
        .await?,
    )?;
    let release = choose_release(&json!([metadata]), &settings, "0.0.0")
        .context("Matching Windows package is not published yet")?;
    ensure!(
        release.tag == tag,
        "Remote service version must match the controller"
    );
    let mut state = State {
        repository: settings.repository.clone(),
        available: Some(release),
        transient: true,
        ..Default::default()
    };
    download_inner(&settings, &mut state).await?;
    let (package, sha) = transport_package(&state).await?;
    Ok((package, sha, tag.trim_start_matches('v').into()))
}
pub async fn start(
    target: RemoteServiceTarget,
    options: RemoteServiceOptions,
    token: String,
    confirmed: bool,
) -> anyhow::Result<Value> {
    ensure!(
        confirmed,
        "Confirm the reviewed remote service installation first"
    );
    validate(&target)?;
    let upgrade = upgrade_agent(&target)?.is_some();
    if !upgrade {
        validate_options(&options)?;
    }
    let permit = INSTALLS
        .try_acquire()
        .context("Another remote installation is active")?;
    let source = load_settings()?.repository;
    let review = {
        let mut leases = reviews().lock().unwrap();
        let r = leases
            .get(&token)
            .context("Verify access and options before installing")?;
        inspected(r, &target, &options, &source)?;
        leases.remove(&token).unwrap()
    };
    let id = uuid::Uuid::new_v4().to_string();
    {
        let mut all = results().lock().unwrap();
        let now = crate::config::unix_now();
        all.retain(|_, v| v["done"] != true || v["updated_at"].as_i64().unwrap_or(0) > now - 3600);
        ensure!(
            all.len() < 256,
            "Too many recent installation records; retry later"
        );
        all.insert(id.clone(),json!({"id":id,"server":target.server,"name":options.name,"phase":"preparing","message":"Preparing the matching verified service package","done":false,"success":false,"updated_at":now}));
    }
    let result = status(&id)?;
    tokio::spawn(async move {
        let _permit = permit;
        let (events, _) = tokio::sync::mpsc::channel(1);
        let task = match crate::tasks::Run::begin(
            if upgrade {
                "relay_update"
            } else {
                "remote_install"
            },
            &format!(
                "{} on {}",
                if upgrade {
                    "Push relay upgrade"
                } else {
                    "Install backup service"
                },
                target.server
            ),
            None,
            &format!("{}:{}", target.server, current()),
            &[
                ("preparing", "Prepare package"),
                ("verifying", "Verify target"),
                ("enrolling", "Reserve enrollment"),
                ("installing", "Install service"),
                ("connecting", "Verify connection"),
                ("finished", "Complete"),
            ],
            events,
        ) {
            Ok(task) => task,
            Err(error) => {
                update(
                    &id,
                    "needs_attention",
                    &format!(
                        "No installation started: task history could not be retained: {error:#}"
                    ),
                    true,
                    false,
                );
                return;
            }
        };
        if let Some(result) = results().lock().unwrap().get_mut(&id) {
            result["task_group"] = json!(task.record.group);
        }
        let work=async{
   let _exclusive = if upgrade { Some(tokio::time::timeout(Duration::from_secs(5), ACTIVITY.write()).await.context("Push upgrade deferred: wait for active jobs, restores and transfers to finish")?) } else { None };
   let _normal = if upgrade { None } else { Some(ACTIVITY.read().await) };
   let _upgrade_flag = UpgradeFlag(upgrade);
   if upgrade {
    UPGRADING.store(true, Ordering::SeqCst);
    ensure!(!installing() && !crate::engine_control::restarting() && !crate::configuration::restore_pending(), "Application maintenance is active; retry the relay upgrade later");
    let live=upgrade_agent(&target)?.context("Relay upgrade selection missing")?;upgrade_identity(&live,&review.computer)?;
   }

   let bundle=package().await?;
   deploy(&id, &target, &options, &review, upgrade, &bundle).await
  }.await;
        match work {
            Ok(message) => {
                update(&id, "finished", message, true, true);
                let _ = task.finish(true, message);
            }
            Err(e) => {
                let message = format!("{e:#}").replace(&target.credentials.password, "[redacted]");
                let message = if upgrade {
                    format!("{message}. Inspect the existing relay {} before retrying. Configuration, encryption keys, enrollment and staged backups were retained; installation is never replayed automatically.",options.name)
                } else {
                    format!("{message}. Inspect the target and reserved enrollment {} before retrying. Existing backups were not removed.",options.name)
                };
                update(&id, "needs_attention", &message, true, false);
                let _ = task.finish(false, &message);
            }
        }
    });
    Ok(result)
}
// Both single and batch upgrades use the same identity checks and installer.
// The caller holds INSTALLS and the appropriate ACTIVITY guard for this entire call.
async fn deploy(
    id: &str,
    target: &RemoteServiceTarget,
    options: &RemoteServiceOptions,
    review: &Review,
    upgrade: bool,
    bundle: &(PathBuf, String, String),
) -> anyhow::Result<&'static str> {
    let (package, sha, version) = bundle;
    if upgrade {
        let live = upgrade_agent(target)?.context("Relay disconnected before upgrade")?;
        upgrade_identity(&live, &review.computer)?;
    }
    let latest = load_settings()?.repository;
    ensure!(
        latest == review.repository,
        "Repository changed; verify the deployment again"
    );
    update(
        id,
        "verifying",
        "Rechecking the reviewed host and installation",
        false,
        false,
    );
    let check = invoke(
        &json!({"action":"preview","target":target,"options":options,"check_controller":false}),
        90,
    )
    .await?;
    ensure!(
        check["machine_id"] == review.machine && check["computer_name"] == review.computer,
        "Remote machine changed after review; no installation started"
    );
    let prior_connection = if upgrade {
        ensure!(
            check["existing_sha"].as_str() == review.existing_sha.as_deref(),
            "Installed relay changed after review; verify it again"
        );
        let live = upgrade_agent(target)?.context("Relay disconnected before upgrade")?;
        upgrade_identity(&live, &review.computer)?;
        let server = crate::relay::server::global().context("Relay listener unavailable")?;
        let registered = server
            .agents()
            .into_iter()
            .find(|agent| agent.name == options.name)
            .context(
                "The existing enrollment is offline. Reconnect the relay before replacing it",
            )?;
        server.manage(&options.name, crate::relay::proto::ManagedAction::Status).await
            .context("The existing enrollment could not be verified. Reconnect the relay before replacing it")?;
        update(id,"installing","Pushing verified service components; preserving existing enrollment, configuration, keys and staged backups",false,false);
        invoke(&json!({"action":"install","target":target,"options":options,"confirmed":true,"check_controller":false,"machine_id":review.machine,"computer_name":review.computer,"package":package,"sha256":sha,"version":version,"existing_sha":review.existing_sha}),900).await?;
        Some(registered.connection_id)
    } else {
        let host = options.sql_host.as_deref().unwrap_or(&target.server);
        let firewall_address = crate::relay::firewall::resolve_sql_host(host).await?;
        ensure!(
            review.firewall_address == Some(firewall_address),
            "The SQL host address changed after review. Verify access again"
        );
        update(
            id,
            "enrolling",
            "Reserving a dedicated enrollment for this SQL host",
            false,
            false,
        );
        let enrolled = {
            let _configuration = crate::configuration::GATE.write().await;
            crate::relay::management::enroll(
                options.name.clone(),
                options.controller.clone(),
                true,
                Some(firewall_address),
            )
            .await?
        };
        update(
            id,
            "installing",
            "Transferring verified components and installing the backup service",
            false,
            false,
        );
        invoke(&json!({"action":"install","target":target,"options":options,"confirmed":true,"check_controller":true,"machine_id":review.machine,"computer_name":review.computer,"package":package,"sha256":sha,"version":version,"enrollment":enrolled["enrollment"]}),900).await?;
        None
    };
    update(
        id,
        "connecting",
        "Service installed. Waiting for its authenticated relay connection",
        false,
        false,
    );
    for _ in 0..30 {
        let connected = crate::relay::server::global().is_some_and(|server| {
            server.agents().into_iter().any(|a| {
                a.name == options.name
                    && a.managed
                    && !a.incompatible
                    && a.host.eq_ignore_ascii_case(&review.computer)
                    && prior_connection != Some(a.connection_id)
                    && (!upgrade || super::version(&a.version) == super::version(current()))
            })
        });
        if connected {
            if !options.writer_identities.is_empty() {
                crate::relay::server::global()
                    .context("Relay listener is unavailable")?
                    .manage(
                        &options.name,
                        crate::relay::proto::ManagedAction::Configure {
                            writer_identities: options.writer_identities.clone(),
                            staging: None,
                        },
                    )
                    .await?;
            }
            return Ok::<_, anyhow::Error>(if upgrade {
                "Relay upgraded and reconnected at the controller version. Existing configuration, keys, enrollment and staged backups were preserved."
            } else {
                "Service installed and connected. Configure its SQL connection and backup jobs in PBSGui."
            });
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    ensure!(!upgrade, "Service installation finished, but the upgraded relay did not reconnect at the controller version; inspect it before retrying");
    Ok("Service installed; its relay connection is not ready yet. Check the controller address, certificate and outbound relay access. Enrollment is retained; do not reinstall automatically.")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review_is_bound_to_target_options_source_and_expiry() {
        let target = RemoteServiceTarget {
            upgrade_agent: None,
            server: "db.example.test".into(),
            credentials: pbsgui_ipc::DestCredentials {
                username: "DOMAIN\\admin".into(),
                password: "DO-NOT-LOG".into(),
            },
            kerberos: false,
            port: 5986,
        };
        let options = RemoteServiceOptions {
            name: "DB01".into(),
            controller: "manager:8317".into(),
            sql_host: Some("192.0.2.5".into()),
            install_directory: "C:\\Program Files\\PBSGui".into(),
            staging_directory: "D:\\PBSGuiSqlStaging".into(),
            add_to_path: false,
            writer_identities: vec![],
        };
        let mut r = Review {
            binding: binding(&target),
            machine: "machine".into(),
            existing_sha: None,
            computer: "DB01".into(),
            firewall_address: Some("192.0.2.5".parse().unwrap()),
            options: options.clone(),
            repository: "owner/repo".into(),
            expires: crate::config::unix_now() + 60,
        };
        assert!(inspected(&r, &target, &options, "owner/repo").is_ok());
        let mut changed = options.clone();
        changed.add_to_path = true;
        assert!(inspected(&r, &target, &changed, "owner/repo").is_err());
        assert!(inspected(&r, &target, &options, "other/repo").is_err());
        let mut upgrade_target = target.clone();
        upgrade_target.upgrade_agent = Some("DB01".into());
        assert_ne!(binding(&target), binding(&upgrade_target));
        assert!(inspected(&r, &upgrade_target, &options, "owner/repo").is_err());
        r.expires = 0;
        assert!(inspected(&r, &target, &options, "owner/repo").is_err());
        assert!(!format!("{target:?}").contains("DO-NOT-LOG"));
    }
    #[test]
    fn push_upgrade_requires_the_connected_relay_host_identity() {
        let agent = pbsgui_ipc::RelayAgentInfo {
            name: "relay".into(),
            host: Some("DB01".into()),
            version: Some("0.4.0-cs.rc.31".into()),
            connected: true,
            managed: true,
            update_capable: false,
            update_transfer_capable: false,
            incompatible: false,
            update_status: None,
        };
        assert!(upgrade_identity(&agent, "db01").is_ok());
        assert!(upgrade_identity(&agent, "OTHER").is_err());
        assert!(upgrade_identity(
            &pbsgui_ipc::RelayAgentInfo {
                host: None,
                ..agent
            },
            "DB01"
        )
        .is_err());
    }
}
