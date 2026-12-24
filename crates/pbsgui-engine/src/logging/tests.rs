use super::*;
use tokio::io::AsyncReadExt;
fn event() -> Event {
    Event {
        job: "job".into(),
        run: "run".into(),
        time: 1,
        kind: "log".into(),
        level: "warning".into(),
        line: "Hello\nSQL 🙂".into(),
    }
}
#[test]
fn settings_reject_invalid_targets_limits_and_private_keys() {
    let mut settings = Settings::default();
    assert!(validate(&settings).is_ok());
    settings.capture.heartbeat_seconds = 0;
    assert!(validate(&settings).is_err());
    settings = Settings::default();
    settings.syslog.enabled = true;
    settings.syslog.host = "https://host/path".into();
    assert!(validate(&settings).is_err());
    settings.syslog.host = "localhost".into();
    settings.syslog.facility = 24;
    assert!(validate(&settings).is_err());
    settings.syslog.facility = 16;
    settings.syslog.ca_pem = rcgen::KeyPair::generate().unwrap().serialize_pem();
    assert!(validate(&settings).is_err());
}
#[test]
fn syslog_format_has_priority_timestamp_utf8_and_no_embedded_line_breaks() {
    let config = Syslog {
        protocol: "udp".into(),
        ..Default::default()
    };
    let value = syslog::message(&config, &event());
    assert!(value.starts_with("<132>1 1970-01-01T00:00:01Z "));
    assert!(value.contains("\u{feff}job=job run=run Hello SQL 🙂"));
    assert!(!value.contains('\n'));
    let mut long = event();
    long.line = "🙂".repeat(3000);
    let output = syslog::message(&config, &long);
    assert!(output.len() <= 1024);
    assert!(std::str::from_utf8(output.as_bytes()).is_ok());
}
#[tokio::test]
async fn udp_and_octet_counted_tcp_forward_only_to_loopback_fixtures() {
    let listener = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let config = Syslog {
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
        protocol: "udp".into(),
        ..Default::default()
    };
    syslog::send(&config, &event(), None).await.unwrap();
    let mut bytes = [0; 4096];
    let count = listener.recv(&mut bytes).await.unwrap();
    assert!(std::str::from_utf8(&bytes[..count])
        .unwrap()
        .contains("Hello SQL"));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let config = Syslog {
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
        protocol: "tcp".into(),
        ..Default::default()
    };
    let receive = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).await.unwrap();
        bytes
    });
    syslog::send(&config, &event(), None).await.unwrap();
    let bytes = receive.await.unwrap();
    let split = bytes.iter().position(|b| *b == b' ').unwrap();
    let len = std::str::from_utf8(&bytes[..split])
        .unwrap()
        .parse::<usize>()
        .unwrap();
    assert_eq!(len, bytes.len() - split - 1);
    assert!(std::str::from_utf8(&bytes[split + 1..])
        .unwrap()
        .contains("Hello SQL 🙂"));
}
#[tokio::test]
async fn tls_syslog_verifies_the_configured_ca_and_server_name() {
    use tokio_rustls::{rustls, TlsAcceptor};
    let ca_key = rcgen::KeyPair::generate().unwrap();
    let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca_params.not_before = rcgen::date_time_ymd(2020, 1, 1);
    ca_params.not_after = rcgen::date_time_ymd(2099, 1, 1);
    let ca = ca_params.self_signed(&ca_key).unwrap();
    let key = rcgen::KeyPair::generate().unwrap();
    let mut params = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
    params.not_before = rcgen::date_time_ymd(2020, 1, 1);
    params.not_after = rcgen::date_time_ymd(2099, 1, 1);
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let cert = params.signed_by(&key, &ca, &ca_key).unwrap();
    let server = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![cert.der().clone()],
        rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()),
    )
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let acceptor = TlsAcceptor::from(Arc::new(server));
    let task = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = acceptor.accept(stream).await.unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).await.unwrap();
        bytes
    });
    let config = Syslog {
        host: "localhost".into(),
        port,
        protocol: "tls".into(),
        ca_pem: ca.pem(),
        ..Default::default()
    };
    syslog::send(&config, &event(), None).await.unwrap();
    assert!(!task.await.unwrap().is_empty());
    // A listener using an expired, wrong-host certificate is always rejected.
    let (server, _) = crate::test_tls::identity();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let _ = TlsAcceptor::from(server).accept(stream).await;
    });
    let bad = Syslog {
        host: "localhost".into(),
        port,
        protocol: "tls".into(),
        ..Default::default()
    };
    assert!(syslog::send(&bad, &event(), None).await.is_err());
    task.await.unwrap();
}

#[tokio::test]
async fn explicit_purge_requires_exact_confirmation_before_touching_files() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(crate::jobstore::JobStore::with_path(
        dir.path().join("jobs.json"),
    ));
    for confirmation in [None, Some("confirm".into()), Some("CONFIRM ".into())] {
        assert!(cleanup(store.clone(), None, true, confirmation)
            .await
            .unwrap_err()
            .to_string()
            .contains("CONFIRM"));
    }
    assert!(!dir.path().join("jobs.json").exists());
}
