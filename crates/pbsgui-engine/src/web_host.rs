//! Authenticated desktop access to the running web host's existing settings endpoints.
use anyhow::{ensure, Context};
use pbsgui_ipc::WebHostAction;
use serde::Deserialize;
use serde_json::Value;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Connection {
    listen: std::net::SocketAddr,
    enforce_tls: bool,
    public_url: String,
    restrict_public_url: bool,
    sha256: Option<String>,
}
impl Connection {
    fn target(&self) -> anyhow::Result<(String, String, String)> {
        ensure!(self.listen.port() != 0, "Invalid web host listener");
        let mut target = self.listen;
        if target.ip().is_unspecified() {
            target.set_ip(if target.is_ipv4() {
                std::net::Ipv4Addr::LOCALHOST.into()
            } else {
                std::net::Ipv6Addr::LOCALHOST.into()
            });
        }
        let base = format!(
            "{}://{target}",
            if self.enforce_tls { "https" } else { "http" }
        );
        let origin = if self.restrict_public_url {
            let url = url::Url::parse(&self.public_url)?;
            ensure!(
                url.scheme() == if self.enforce_tls { "https" } else { "http" }
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.path() == "/"
                    && url.query().is_none()
                    && url.fragment().is_none(),
                "Invalid web host browser origin"
            );
            url.origin().ascii_serialization()
        } else {
            base.clone()
        };
        let parsed = url::Url::parse(&origin)?;
        let host = parsed[url::Position::BeforeHost..url::Position::AfterPort].to_owned();
        Ok((base, origin, host))
    }
}
pub async fn request(action: WebHostAction, data: Value, token: &str) -> anyhow::Result<Value> {
    let path = crate::config::config_dir().join("web-host-runtime.json");
    crate::sql::native::no_reparse(&path)?;
    let bytes=std::fs::read(path).context("Start the matching PBSGui web service to manage its listener, certificates and firewall from desktop")?;
    ensure!(
        bytes.len() <= 65536,
        "Web host runtime information is too large"
    );
    let connection: Connection = serde_json::from_slice(&bytes)?;
    let (base, origin, host) = connection.target()?;
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(20));
    if connection.enforce_tls {
        let sha = connection
            .sha256
            .as_deref()
            .context("The running web host has no recorded certificate fingerprint")?;
        ensure!(
            sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid web host certificate fingerprint"
        );
        builder =
            builder.use_preconfigured_tls((*pbs_client::session::pinned_tls_config(sha)?).clone());
    }
    let client = builder.build()?;
    let (method, path) = match action {
        WebHostAction::Get => (reqwest::Method::GET, "/api/settings"),
        WebHostAction::Save => (reqwest::Method::PUT, "/api/settings"),
        WebHostAction::Certificate => (reqwest::Method::POST, "/api/settings/certificate"),
        WebHostAction::MachineCertificate => {
            (reqwest::Method::POST, "/api/settings/certificate/machine")
        }
        WebHostAction::Restart => (reqwest::Method::POST, "/api/settings/restart"),
        WebHostAction::Test => (reqwest::Method::POST, "/api/settings/test"),
        WebHostAction::Firewall => (reqwest::Method::POST, "/api/settings/firewall"),
    };
    let mut request = client
        .request(method.clone(), format!("{base}{path}"))
        .bearer_auth(token)
        .header("X-PBSGui-Client", "web")
        .header(reqwest::header::ORIGIN, origin)
        .header(reqwest::header::HOST, host);
    if method != reqwest::Method::GET {
        request = request.json(&data);
    }
    let mut response = request.send().await.context(
        "The web host is unavailable; check its service and listener using pbsgui-config",
    )?;
    let success = response.status().is_success();
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= 1024 * 1024,
            "Web settings response is too large"
        );
        bytes.extend_from_slice(&chunk);
    }
    let result: Value = serde_json::from_slice(&bytes)?;
    ensure!(
        success,
        "{}",
        result["error"]
            .as_str()
            .unwrap_or("Web settings operation failed")
    );
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_settings_target_the_owned_listener_and_preserve_restricted_origin() {
        let c = Connection {
            listen: "0.0.0.0:8877".parse().unwrap(),
            enforce_tls: true,
            public_url: "https://backup.example:8877".into(),
            restrict_public_url: true,
            sha256: Some("a".repeat(64)),
        };
        let (base, origin, host) = c.target().unwrap();
        assert_eq!(base, "https://127.0.0.1:8877");
        assert_eq!(origin, "https://backup.example:8877");
        assert_eq!(host, "backup.example:8877");
        let mut bad = c;
        bad.public_url = "https://user:secret@backup.example:8877".into();
        assert!(bad.target().is_err());
    }
}
