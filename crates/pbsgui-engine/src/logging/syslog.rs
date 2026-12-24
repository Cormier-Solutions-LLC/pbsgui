//! RFC 5424 messages; octet-counted framing for TCP/TLS. Forwarding is bounded.
use super::*;
use tokio::io::AsyncWriteExt;
use tokio_rustls::{rustls, TlsConnector};
fn header(text: &str, max: usize) -> String {
    let s = text
        .chars()
        .filter(|c| c.is_ascii_graphic())
        .take(max)
        .collect::<String>();
    if s.is_empty() {
        "-".into()
    } else {
        s
    }
}
fn truncate(text: &mut String, max: usize) {
    if text.len() > max {
        let mut end = max;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
}
pub(super) fn message(config: &Syslog, event: &Event) -> String {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "-".into());
    let stamp = jiff::Timestamp::from_second(event.time)
        .map(|s| s.to_string())
        .unwrap_or_else(|_| "-".into());
    let body = event
        .line
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>();
    let mut value = format!(
        "<{}>1 {} {} PBSGui {} {} - \u{feff}job={} run={} {}",
        config.facility * 8 + severity(&event.level),
        stamp,
        header(&host, 255),
        std::process::id(),
        header(&event.kind, 32),
        header(&event.job, 120),
        header(&event.run, 64),
        body
    );
    truncate(
        &mut value,
        if config.protocol == "udp" { 1024 } else { 8192 },
    );
    value
}
pub(super) fn tls_config(config: &Syslog) -> anyhow::Result<Arc<rustls::ClientConfig>> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if !config.ca_pem.is_empty() {
        let mut count = 0;
        for cert in x509_parser::pem::Pem::iter_from_buffer(config.ca_pem.as_bytes()) {
            let cert = cert
                .map_err(|_| anyhow::anyhow!("Cannot parse the syslog trusted CA certificate"))?;
            ensure!(
                cert.label == "CERTIFICATE",
                "Use public CA certificates only, never private keys"
            );
            roots.add(rustls::pki_types::CertificateDer::from(cert.contents))?;
            count += 1;
        }
        ensure!(count > 0, "No trusted CA certificate was found");
    }
    let client = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(Arc::new(client))
}
fn current(revision: Option<u64>) -> anyhow::Result<()> {
    if let Some(revision) = revision {
        ensure!(
            settings().syslog.enabled && REVISION.load(Ordering::Relaxed) == revision,
            "Syslog settings changed; queued message was dropped"
        );
    }
    Ok(())
}
pub(super) async fn send(
    config: &Syslog,
    event: &Event,
    revision: Option<u64>,
) -> anyhow::Result<()> {
    let text = message(config, event);
    let frame = format!("{} {}", text.len(), text);
    let send = async {
        if config.protocol == "udp" {
            let target = tokio::net::lookup_host((config.host.as_str(), config.port))
                .await?
                .next()
                .context("Syslog hostname returned no addresses")?;
            let bind = if target.is_ipv6() {
                "[::]:0"
            } else {
                "0.0.0.0:0"
            };
            let socket = tokio::net::UdpSocket::bind(bind).await?;
            socket.connect(target).await?;
            current(revision)?;
            socket.send(text.as_bytes()).await?;
        } else {
            let stream =
                tokio::net::TcpStream::connect((config.host.as_str(), config.port)).await?;
            if config.protocol == "tls" {
                let name = rustls::pki_types::ServerName::try_from(config.host.clone())
                    .context("Invalid syslog TLS server name")?;
                let mut stream = TlsConnector::from(tls_config(config)?)
                    .connect(name, stream)
                    .await?;
                current(revision)?;
                stream.write_all(frame.as_bytes()).await?;
                stream.shutdown().await?;
            } else {
                let mut stream = stream;
                current(revision)?;
                stream.write_all(frame.as_bytes()).await?;
                stream.shutdown().await?;
            }
        }
        Ok::<_, anyhow::Error>(())
    };
    tokio::time::timeout(std::time::Duration::from_secs(3), send)
        .await
        .context("Syslog delivery timed out after 3 seconds")?
}
