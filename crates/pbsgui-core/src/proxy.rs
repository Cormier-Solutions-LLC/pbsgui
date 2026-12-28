//! Outbound HTTP routing for the engine's service account.
use anyhow::{ensure, Context};
use reqwest::{Client, ClientBuilder, NoProxy, Proxy, Url};
use serde::{Deserialize, Serialize};

const FILE: &str = "proxy-settings.json";
const LOOPBACK: &str = "localhost,127.0.0.0/8,::1";

#[derive(Clone, Default, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub url: Option<String>,
    pub bypass: String,
}

impl Settings {
    fn validate(&self) -> anyhow::Result<()> {
        if let Some(url) = &self.url {
            endpoint(url)?;
        }
        ensure!(
            self.bypass.len() <= 2048 && !self.bypass.chars().any(char::is_control),
            "Enter proxy bypass hosts as a comma-separated list"
        );
        Ok(())
    }
}

fn endpoint(value: &str) -> anyhow::Result<Url> {
    let url = Url::parse(value).map_err(|_| anyhow::anyhow!("Enter an HTTP or HTTPS proxy URL"))?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        "Enter an HTTP or HTTPS proxy origin without a path or credentials"
    );
    Ok(url)
}

pub fn load() -> anyhow::Result<Settings> {
    let path = crate::config::config_dir().join(FILE);
    let settings: Settings = match crate::storage::read(path) {
        Ok(bytes) => {
            ensure!(bytes.len() <= 8192, "Proxy settings are too large");
            serde_json::from_slice(&bytes).context("Invalid saved proxy settings")?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(error) => return Err(error).context("Could not read proxy settings"),
    };
    settings.validate()?;
    Ok(settings)
}

pub fn save(mut settings: Settings) -> anyhow::Result<Settings> {
    settings.url = settings
        .url
        .map(|value| endpoint(value.trim()).map(|url| url.origin().ascii_serialization()))
        .transpose()?;
    settings.bypass = settings.bypass.trim().to_owned();
    settings.validate()?;
    crate::signed::write_atomic(
        &crate::config::config_dir().join(FILE),
        &serde_json::to_vec_pretty(&settings)?,
    )?;
    Ok(settings)
}

pub fn client_builder() -> anyhow::Result<ClientBuilder> {
    let settings = load()?;
    let builder = Client::builder();
    if let Some(url) = settings.url {
        let bypass = format!("{LOOPBACK},{}", settings.bypass);
        return Ok(
            builder.proxy(Proxy::all(endpoint(&url)?)?.no_proxy(NoProxy::from_string(&bypass)))
        );
    }
    system_builder(builder)
}

#[cfg(not(windows))]
fn system_builder(builder: ClientBuilder) -> anyhow::Result<ClientBuilder> {
    Ok(builder)
}

#[cfg(windows)]
fn system_builder(mut builder: ClientBuilder) -> anyhow::Result<ClientBuilder> {
    use windows::Win32::{
        Foundation::{GlobalFree, HGLOBAL},
        Networking::WinHttp::{
            WinHttpGetDefaultProxyConfiguration, WINHTTP_ACCESS_TYPE_NAMED_PROXY,
            WINHTTP_PROXY_INFO,
        },
    };
    // Environment proxy overrides also carry the service's NO_PROXY policy.
    if ["http_proxy", "https_proxy", "all_proxy"]
        .iter()
        .any(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty()))
    {
        return Ok(builder);
    }
    let mut config = WINHTTP_PROXY_INFO::default();
    if unsafe { WinHttpGetDefaultProxyConfiguration(&mut config) }.is_err() {
        return Ok(builder);
    }
    // WinHTTP allocates each string separately using GlobalAlloc.
    let take = |pointer: windows::core::PWSTR| {
        if pointer.is_null() {
            return String::new();
        }
        let value = unsafe { pointer.to_string() }.unwrap_or_default();
        let _ = unsafe { GlobalFree(HGLOBAL(pointer.0.cast())) };
        value
    };
    let servers = take(config.lpszProxy);
    let exclusions = take(config.lpszProxyBypass);
    if config.dwAccessType != WINHTTP_ACCESS_TYPE_NAMED_PROXY || servers.is_empty() {
        return Ok(builder);
    }
    let bypass = format!("{LOOPBACK},{}", exclusions.replace(';', ","));
    let bypass_local = exclusions
        .split(';')
        .any(|name| name.trim().eq_ignore_ascii_case("<local>"));
    for server in servers
        .split([';', ' '])
        .filter(|server| !server.is_empty())
    {
        let (scheme, address) = server.split_once('=').unwrap_or(("", server));
        if !matches!(scheme, "" | "http" | "https") {
            continue;
        }
        let url = endpoint(&if address.contains("://") {
            address.to_owned()
        } else {
            format!("http://{address}")
        })?;
        let scheme = scheme.to_owned();
        let proxy = Proxy::custom(move |destination| {
            let local = destination
                .host_str()
                .is_some_and(|host| !host.contains(['.', ':']));
            ((scheme.is_empty() || destination.scheme() == scheme) && !(bypass_local && local))
                .then(|| url.clone())
        });
        builder = builder.proxy(proxy.no_proxy(NoProxy::from_string(&bypass)));
    }
    Ok(builder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_proxy_origins_without_accepting_secret_or_route_components() {
        assert!(endpoint("http://proxy.example:3128").is_ok());
        assert!(endpoint("https://[::1]:8443").is_ok());
        for invalid in [
            "file:///",
            "http://user:secret@proxy.example",
            "http://proxy.example/path",
            "http://proxy.example/?key=value",
        ] {
            assert!(endpoint(invalid).is_err(), "{invalid}");
        }
    }
}
