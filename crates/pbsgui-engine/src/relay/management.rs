//! Authenticated controller-side enrollment and bounded service configuration.
use super::{firewall, proto::ManagedAction, server, setup};
use anyhow::{ensure, Context};
use pbsgui_ipc::Request;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::IpAddr;

static GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enrollment {
    pub schema: u32,
    pub agent_name: String,
    pub proxy_addr: String,
    pub proxy_fingerprint: String,
    pub token: String,
}
impl Enrollment {
    pub fn validate(&self) -> anyhow::Result<()> {
        ensure!(self.schema == 1, "Unsupported service enrollment format");
        validate_name(&self.agent_name)?;
        validate_controller(&self.proxy_addr)?;
        ensure!(
            (self.proxy_fingerprint.len() == 64
                && self.proxy_fingerprint.bytes().all(|c| c.is_ascii_hexdigit()))
                || (self.proxy_fingerprint.len() == 95
                    && self.proxy_fingerprint.bytes().enumerate().all(|(i, c)| {
                        if i % 3 == 2 { c == b':' } else { c.is_ascii_hexdigit() }
                    })),
            "Invalid controller certificate fingerprint: expected a SHA-256 fingerprint (64 hex digits or 32 colon-separated bytes)"
        );
        ensure!(
            self.token.len() == 64 && self.token.bytes().all(|c| c.is_ascii_hexdigit()),
            "Invalid service enrollment credential"
        );
        Ok(())
    }
}
pub(crate) fn validate_name(name: &str) -> anyhow::Result<()> {
    ensure!(
        !name.is_empty()
            && name.len() <= 64
            && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'),
        "Service names use 1-64 letters, digits or dashes"
    );
    Ok(())
}
pub(crate) fn validate_controller(address: &str) -> anyhow::Result<u16> {
    ensure!(
        address.len() <= 255
            && !address.chars().any(char::is_whitespace)
            && !address.contains(['@', '/', '\\', '?', '#']),
        "Enter the reachable controller hostname:port"
    );
    let url = url::Url::parse(&format!("https://{address}"))?;
    ensure!(
        url.host_str()
            .is_some_and(|h| !matches!(h, "0.0.0.0" | "::" | "[::]" | "*")),
        "Use a reachable controller hostname, not an all-interface listen address"
    );
    let port = address
        .rsplit_once(':')
        .and_then(|(_, p)| p.parse::<u16>().ok())
        .context("Include the controller relay port, normally 8317")?;
    ensure!(port > 0, "Invalid controller port");
    Ok(port)
}
fn read_registry(path: &std::path::Path) -> anyhow::Result<setup::ServerFile> {
    match pbsgui_core::storage::read(path) {
        Ok(bytes) => {
            ensure!(
                bytes.len() <= 131072,
                "Controller service registry is too large"
            );
            let file: setup::ServerFile = serde_json::from_slice(&bytes)
                .context("Invalid controller service registry; existing settings were preserved")?;
            ensure!(
                file.port > 0 && file.agents.len() <= 256,
                "Invalid controller service registry"
            );
            let mut names = std::collections::HashSet::new();
            for name in &file.agents {
                validate_name(name)?;
                ensure!(
                    names.insert(name.to_ascii_lowercase()),
                    "Duplicate service names in the controller registry"
                );
            }
            ensure!(
                file.firewall_rules
                    .keys()
                    .all(|name| file.agents.contains(name)),
                "Controller firewall rule has no corresponding relay registration"
            );
            Ok(file)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(setup::ServerFile {
            enabled: true,
            bind: "0.0.0.0".into(),
            port: 8317,
            agents: vec![],
            firewall_rules: Default::default(),
        }),
        Err(e) => Err(e).context(
            "Could not read the controller service registry; existing settings were preserved",
        ),
    }
}
pub(crate) fn file() -> anyhow::Result<setup::ServerFile> {
    read_registry(&setup::server_file_path())
}
fn registered_name(name: &str) -> anyhow::Result<String> {
    file()?
        .agents
        .into_iter()
        .find(|n| n.eq_ignore_ascii_case(name))
        .context("Backup service is not enrolled")
}
fn view() -> anyhow::Result<Value> {
    let f = file()?;
    Ok(
        json!({"bind":f.bind,"port":f.port,"enabled":f.enabled,"listening":server::global().is_some(),"agents":setup::agent_infos(),"build":option_env!("PBSGUI_BUILD").unwrap_or("development"),"controller_firewall":cfg!(windows)}),
    )
}
pub(crate) fn check_enrollment(name: &str, controller: &str) -> anyhow::Result<()> {
    validate_name(name)?;
    let port = validate_controller(controller)?;
    let f = file()?;
    ensure!(
        !f.agents.iter().any(|n| n.eq_ignore_ascii_case(name)),
        "This relay name is already enrolled; choose an unused name"
    );
    ensure!(
        !setup::server_file_path().exists() || (f.enabled && f.port == port),
        "Use the enabled controller relay port {}",
        f.port
    );
    Ok(())
}
pub(crate) async fn enroll(
    name: String,
    controller: String,
    confirmed: bool,
    sql_host_address: Option<IpAddr>,
) -> anyhow::Result<Value> {
    ensure!(confirmed, "Review and confirm this service enrollment");
    validate_name(&name)?;
    let port = validate_controller(&controller)?;
    let _guard = GATE.lock().await;
    crate::config::ensure_dirs()?;
    let mut f = file()?;
    ensure!(!f.agents.iter().any(|n|n.eq_ignore_ascii_case(&name)),"This service name is already enrolled; unlink the old registration before enrolling a replacement");
    ensure!(
        f.agents.len() < 256,
        "Controller service registration limit reached"
    );
    if !setup::server_file_path().exists() {
        f.port = port;
    }
    ensure!(
        f.enabled && f.port == port,
        "The reachable controller address must use its enabled relay port {}",
        f.port
    );
    let tls = super::tls::server_tls(&setup::tls_dir())?;
    if server::global().is_none() {
        setup::start_server(&f).await?;
    }
    ensure!(
        !server::global().unwrap().has_credential(&name)
            && crate::secrets::get(&setup::agent_token_key(&name))?.is_none(),
        "An existing service credential needs local review; no credential was replaced"
    );
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let token_key = setup::agent_token_key(&name);
    crate::secrets::set(&token_key, &token)?;
    f.agents.push(name.clone());
    let rule = sql_host_address.map(firewall::Grant::new);
    let persist = async {
        if let Some(rule) = &rule {
            rule.install(port).await?;
            f.firewall_rules.insert(name.clone(), rule.clone());
        }
        crate::signed::write_atomic(&setup::server_file_path(), &serde_json::to_vec_pretty(&f)?)
    };
    if let Err(error) = persist.await {
        if let Err(cleanup) = crate::secrets::delete(&token_key) {
            tracing::warn!("Failed to discard unused relay credential: {cleanup:#}");
        }
        if let Some(rule) = &rule {
            rule.remove(port).await.with_context(|| {
                format!("{error:#}. The attempted controller firewall rule also needs cleanup")
            })?;
        }
        return Err(error);
    }
    server::global()
        .context("Relay listener did not start")?
        .add_credential(name.clone(), token.clone())?;
    let enrollment = Enrollment {
        schema: 1,
        agent_name: name,
        proxy_addr: controller,
        proxy_fingerprint: tls.fingerprint,
        token,
    };
    Ok(json!({"enrollment":enrollment,"setup":view()?,"firewall_address":sql_host_address}))
}

pub async fn handle(request: Request) -> anyhow::Result<Value> {
    match request {
        Request::GetBackupServiceSetup => view(),
        Request::PreviewRemoteService {
            target,
            options,
            previous_preview,
        } => crate::updates::remote::preview(target, options, previous_preview).await,
        Request::InstallRemoteService {
            target,
            options,
            preview_token,
            confirmed,
        } => crate::updates::remote::start(target, options, preview_token, confirmed).await,
        Request::GetRemoteServiceInstall { id } => crate::updates::remote::status(&id),
        Request::InstallRemoteServiceUpgrades {
            upgrades,
            confirmed,
        } => crate::updates::remote::batch::start(upgrades, confirmed).await,
        Request::UpdateRelayAgent { name } => {
            let name = registered_name(&name)?;
            crate::updates::relays::enqueue(&name)?;
            Ok(
                json!({"message":"Relay update queued. It will begin when jobs and transfers are idle; staged backups and enrollment are preserved.","setup":view()?}),
            )
        }
        Request::EnrollBackupService {
            name,
            controller,
            sql_host,
            confirmed,
        } => {
            ensure!(confirmed, "Review and confirm this service enrollment");
            let address = if let Some(host) = sql_host {
                ensure!(
                    cfg!(windows),
                    "Automatic relay firewall rules require a Windows controller"
                );
                Some(firewall::resolve_sql_host(&host).await?)
            } else {
                None
            };
            enroll(name, controller, confirmed, address).await
        }
        Request::RemoveBackupService { name } => {
            validate_name(&name)?;
            let _guard = GATE.lock().await;
            let name = registered_name(&name)?;
            ensure!(
                !crate::connstore::sql_connections().list().iter().any(|c| c
                    .relay_agent
                    .as_deref()
                    == Some(name.as_str())
                    || c.replicas
                        .iter()
                        .any(|r| r.relay_agent.as_deref() == Some(name.as_str()))),
                "Remove this service's SQL connection/replica bindings before unlinking it"
            );
            let mut f = file()?;
            let listener = server::global();
            let token_key = setup::agent_token_key(&name);
            let token = crate::secrets::get(&token_key)?;
            if let Some(server) = &listener {
                server.remove_credential(&name)?;
            }
            f.agents.retain(|n| n != &name);
            let rule = f.firewall_rules.remove(&name);
            let mut removed_rule = false;
            let persist = async {
                if let Some(rule) = &rule {
                    rule.remove(f.port).await?;
                    removed_rule = true;
                }
                crate::signed::write_atomic(
                    &setup::server_file_path(),
                    &serde_json::to_vec_pretty(&f)?,
                )
            };
            if let Err(error) = persist.await {
                if let (Some(server), Some(token)) = (listener, token) {
                    server.add_credential(name, token)?;
                }
                if let Some(rule) = rule.filter(|_| removed_rule) {
                    rule.install(f.port).await.with_context(|| {
                        format!("{error:#}. The controller firewall rule also needs restoration")
                    })?;
                }
                return Err(error);
            }
            crate::secrets::delete(&token_key)?;
            Ok(
                json!({"message":"Service registration revoked. No remote software or staged backup files were removed.","setup":view()?}),
            )
        }
        Request::GetBackupServiceConfig { name } => {
            let name = registered_name(&name)?;
            server::global()
                .context("Relay listener is not running")?
                .manage(&name, ManagedAction::Status)
                .await
        }
        Request::ConfigureBackupService {
            name,
            writer_identities,
            staging,
        } => {
            let _activity = if staging.is_some() {
                let guard = crate::updates::ACTIVITY.try_write().map_err(|_| {
                    anyhow::anyhow!("Wait for active jobs, transfers and updates before changing the staging folder")
                })?;
                ensure!(
                    !crate::updates::installing() && !crate::engine_control::restarting(),
                    "Application maintenance is in progress; retry after it finishes"
                );
                Some(guard)
            } else {
                None
            };
            let name = registered_name(&name)?;
            let connections = crate::connstore::sql_connections().list();
            let bound: Vec<_> = connections
                .iter()
                .filter(|c| {
                    c.relay_agent.as_deref() == Some(name.as_str())
                        || c.replicas
                            .iter()
                            .any(|r| r.relay_agent.as_deref() == Some(name.as_str()))
                })
                .map(|c| c.id.as_str())
                .collect();
            ensure!(
                !crate::sql::native::has_pending_relay(&name, &bound)?,
                "Finish or recover pending SQL backups before changing service staging access"
            );
            server::global()
                .context("Relay listener is not running")?
                .manage(
                    &name,
                    ManagedAction::Configure {
                        writer_identities,
                        staging,
                    },
                )
                .await
        }
        _ => anyhow::bail!("Unsupported backup service operation"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg_attr(windows, ignore = "requires an elevated Windows ACL fixture")]
    fn registry_reads_existing_encrypted_registrations_and_preserves_invalid_data() {
        use pbsgui_core::storage;

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("config");
        std::fs::create_dir(&root).unwrap();
        let path = root.join("relay-server.json");
        assert!(super::read_registry(&path).unwrap().agents.is_empty());
        let json = br#"{"port":8431,"agents":["DB01","DB02"]}"#;
        std::fs::write(&path, json).unwrap();
        assert_eq!(super::read_registry(&path).unwrap().agents.len(), 2);
        storage::initialize_at(&root).unwrap();
        assert_ne!(std::fs::read(&path).unwrap(), json);
        let registry = super::read_registry(&path).unwrap();
        assert_eq!(registry.port, 8431);
        assert_eq!(registry.agents, ["DB01", "DB02"]);
        let bad = storage::seal_for_path(&path, b"invalid JSON").unwrap();
        storage::atomic_raw(&path, &bad).unwrap();
        assert!(super::read_registry(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bad);
    }

    #[test]
    fn enrollment_accepts_the_exported_fingerprint_and_rejects_malformed_pins() {
        let dir = tempfile::tempdir().unwrap();
        let tls = super::super::tls::server_tls(dir.path()).unwrap();
        let mut enrollment = super::Enrollment {
            schema: 1,
            agent_name: "DB01".into(),
            proxy_addr: "controller.example:8317".into(),
            proxy_fingerprint: tls.fingerprint.clone(),
            token: uuid::Uuid::new_v4().simple().to_string().repeat(2),
        };
        for fingerprint in [
            tls.fingerprint.clone(),
            tls.fingerprint.to_lowercase(),
            tls.fingerprint.replace(':', ""),
        ] {
            enrollment.proxy_fingerprint = fingerprint;
            let exported = serde_json::to_vec(&enrollment).unwrap();
            serde_json::from_slice::<super::Enrollment>(&exported)
                .unwrap()
                .validate()
                .unwrap();
        }
        for fingerprint in [
            String::new(),
            "AA:".repeat(32),
            "a".repeat(63),
            "a".repeat(65),
            "zz".repeat(32),
            format!("{}:", "a".repeat(64)),
        ] {
            enrollment.proxy_fingerprint = fingerprint;
            assert!(enrollment.validate().is_err());
        }
    }
    #[test]
    fn enrollment_rejects_shell_fragments_bad_ports_and_wildcard_hosts() {
        for name in ["", "a b", "a;Write-Host", "../agent"] {
            assert!(super::validate_name(name).is_err());
        }
        for host in [
            "0.0.0.0:8317",
            "[::]:8317",
            "host",
            "host:99999",
            "user@host:8317",
            "host:8317/path",
        ] {
            assert!(super::validate_controller(host).is_err(), "{host}");
        }
        assert_eq!(super::validate_controller("dbproxy:8317").unwrap(), 8317);
    }
}
