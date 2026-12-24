//! Provider delivery and guided setup. Secrets never appear in the configuration view.
use anyhow::{ensure, Context};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

static WRITE_GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Integration {
    id: String,
    name: String,
    provider: String,
    region: String,
    enabled: bool,
    channels: Vec<Channel>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Channel {
    kind: String,
    enabled: bool,
    from: String,
    to: Vec<String>,
    template: Option<Value>,
    sequence: Option<Value>,
}
impl Default for Channel {
    fn default() -> Self {
        Self {
            kind: String::new(),
            enabled: true,
            from: String::new(),
            to: Vec::new(),
            template: None,
            sequence: None,
        }
    }
}
fn path() -> std::path::PathBuf {
    crate::config::config_dir().join("integrations.json")
}
fn key(id: &str) -> String {
    format!("integration:{id}:secret")
}
fn load() -> anyhow::Result<Vec<Integration>> {
    match pbsgui_core::storage::read(path()) {
        Ok(bytes) => {
            ensure!(
                bytes.len() <= 256 * 1024,
                "Integration configuration is too large"
            );
            crate::signed::deserialize(&bytes)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}
fn persist(items: &[Integration]) -> anyhow::Result<()> {
    crate::signed::write_atomic(&path(), &crate::signed::serialize(&items)?)
}
pub fn view() -> anyhow::Result<Value> {
    let items = load()?
        .into_iter()
        .map(|i| {
            let has_secret = crate::secrets::get(&key(&i.id))?.is_some();
            Ok(json!({"integration":i,"has_secret":has_secret}))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(json!({"items":items}))
}
fn parse(value: Value, complete: bool) -> anyhow::Result<Integration> {
    let i: Integration = serde_json::from_value(value).context("Invalid integration settings")?;
    uuid::Uuid::parse_str(&i.id).context("Invalid integration ID")?;
    ensure!(
        !i.name.trim().is_empty() && i.name.len() <= 100,
        "Enter an integration name (up to 100 bytes)"
    );
    ensure!(
        ["slack", "teams", "bird", "sparkpost"].contains(&i.provider.as_str()),
        "Choose a supported provider"
    );
    ensure!(
        ["us", "eu"].contains(&i.region.as_str()),
        "Choose the US or EU API region"
    );
    ensure!(
        i.channels.len() <= 5 && (!complete || !i.channels.is_empty()),
        "Select at least one delivery type (up to five)"
    );
    let mut seen = std::collections::HashSet::new();
    for c in &i.channels {
        ensure!(
            seen.insert(&c.kind),
            "Each delivery type can appear only once"
        );
        let allowed = match i.provider.as_str() {
            "slack" | "teams" => ["chat"].as_slice(),
            "sparkpost" => ["email"].as_slice(),
            _ => ["email", "sms", "whatsapp", "apple_messages", "voice"].as_slice(),
        };
        ensure!(
            allowed.contains(&c.kind.as_str()),
            "Unsupported delivery type for this provider"
        );
        ensure!(
            c.from.len() <= 320
                && c.to.len() <= 20
                && c.to.iter().all(|v| !v.trim().is_empty()
                    && v.len() <= 320
                    && !v.chars().any(char::is_control)),
            "Enter valid recipients (up to 20 per type)"
        );
        for v in [&c.template, &c.sequence].into_iter().flatten() {
            ensure!(
                v.is_object() && serde_json::to_vec(v)?.len() <= 16384,
                "Template/sequence must be a JSON object up to 16 KiB"
            );
        }
        if complete && c.enabled && c.kind != "chat" {
            ensure!(
                !c.from.trim().is_empty() && !c.to.is_empty(),
                "Enter the sender and recipients for each enabled type"
            );
            if c.kind == "whatsapp" {
                ensure!(
                    c.template
                        .as_ref()
                        .is_some_and(|v| v["id"].as_str().is_some_and(|s| !s.is_empty())),
                    "WhatsApp requires an approved notification template ID"
                );
            }
            if c.kind == "voice" {
                ensure!(
                    c.sequence.as_ref().is_some_and(|v| ["id", "entry_node_id"]
                        .iter()
                        .all(|k| v[k].as_str().is_some_and(|s| !s.is_empty()))
                        && v["trigger_data"].is_object()),
                    "Voice requires a published sequence ID, entry node and trigger data object"
                );
            }
        }
    }
    Ok(i)
}
fn webhook(provider: &str, secret: &str) -> anyhow::Result<url::Url> {
    let u = url::Url::parse(secret).context("Enter the provider's HTTPS webhook URL")?;
    let h = u.host_str().unwrap_or("");
    let valid = if provider == "slack" {
        ["hooks.slack.com", "hooks.slack-gov.com"].contains(&h)
            && u.path().starts_with("/services/")
    } else {
        [
            "logic.azure.com",
            "api.powerplatform.com",
            "powerautomate.com",
            "flow.microsoft.com",
            "webhook.office.com",
        ]
        .iter()
        .any(|d| h == *d || h.ends_with(&format!(".{d}")))
    };
    ensure!(
        valid
            && u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none(),
        "Use the official provider webhook URL; Teams uses a Workflows webhook"
    );
    Ok(u)
}
fn credential(i: &Integration, secret: Option<String>) -> anyhow::Result<String> {
    let secret = if let Some(s) = secret.filter(|s| !s.is_empty()) {
        s
    } else {
        ensure!(
            load()?
                .iter()
                .any(|old| old.id == i.id && old.provider == i.provider && old.region == i.region),
            "Enter a credential for this provider and region"
        );
        crate::secrets::get(&key(&i.id))?.context("Enter a provider credential")?
    };
    ensure!(
        !secret.is_empty() && secret.len() <= 8192 && !secret.chars().any(char::is_control),
        "Invalid provider credential"
    );
    if i.provider == "slack" || i.provider == "teams" {
        webhook(&i.provider, &secret)?;
    }
    if i.provider == "bird" {
        ensure!(
            secret.starts_with(if i.region == "eu" {
                "bk_eu1_"
            } else {
                "bk_us1_"
            }),
            "Use a Bird platform API key matching the selected region (bk_us1_ or bk_eu1_)"
        );
    }
    Ok(secret)
}
pub async fn save(value: Value, secret: Option<String>) -> anyhow::Result<Value> {
    let _guard = WRITE_GATE.lock().await;
    let i = parse(value, true)?;
    let mut items = load()?;
    let secret = credential(&i, secret)?;
    ensure!(
        items.len() < 32 || items.iter().any(|v| v.id == i.id),
        "Integration limit reached (32)"
    );
    let previous = crate::secrets::get(&key(&i.id))?;
    crate::secrets::set(&key(&i.id), &secret)?;
    items.retain(|old| old.id != i.id);
    items.push(i.clone());
    if let Err(error) = persist(&items) {
        if let Some(p) = previous {
            crate::secrets::set(&key(&i.id), &p)?;
        } else {
            crate::secrets::delete(&key(&i.id))?;
        }
        return Err(error);
    }
    view()
}
pub async fn enable(id: &str, enabled: bool) -> anyhow::Result<Value> {
    let _guard = WRITE_GATE.lock().await;
    let mut items = load()?;
    let i = items
        .iter_mut()
        .find(|i| i.id == id)
        .context("Integration not found")?;
    i.enabled = enabled;
    persist(&items)?;
    view()
}
fn client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()?)
}
fn bird_base(region: &str) -> &'static str {
    if region == "eu" {
        "https://eu1.platform.bird.com"
    } else {
        "https://us1.platform.bird.com"
    }
}
fn bird_product(kind: &str) -> &str {
    if kind == "apple_messages" {
        "amb"
    } else {
        kind
    }
}
pub async fn discover(value: Value, secret: Option<String>) -> anyhow::Result<Value> {
    let i = parse(value, false)?;
    ensure!(
        i.provider == "bird",
        "Access discovery is available for Bird; use the delivery test for other providers"
    );
    let secret = credential(&i, secret)?;
    let client = client()?;
    let mut channels = Vec::new();
    for kind in ["email", "sms", "whatsapp", "apple_messages", "voice"] {
        let product = bird_product(kind);
        let resource = if kind == "voice" { "legs" } else { "messages" };
        let result = client
            .get(format!(
                "{}/v1/{product}/{resource}?limit=1",
                bird_base(&i.region)
            ))
            .bearer_auth(&secret)
            .send()
            .await;
        let (readable, status) = match result {
            Ok(r) => (r.status().is_success(), r.status().as_u16().to_string()),
            Err(_) => (false, "unreachable".into()),
        };
        // Do not collect or return message history. Read access is not proof of send permission.
        channels.push(json!({"kind":kind,"readable":readable,"status":status}));
    }
    Ok(
        json!({"channels":channels,"message":"Read access checked without sending or retaining messages. Select the delivery types you need, then test each type to verify send permission and destination."}),
    )
}
fn substitute(value: &Value, message: &str) -> Value {
    match value {
        Value::String(s) => Value::String(s.replace("{{message}}", message)),
        Value::Array(a) => Value::Array(a.iter().map(|v| substitute(v, message)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, v)| (k.clone(), substitute(v, message)))
                .collect(),
        ),
        _ => value.clone(),
    }
}
fn payload(i: &Integration, c: &Channel, to: &str, subject: &str, body: &str) -> Value {
    let message = format!("{subject}\n{body}");
    match i.provider.as_str() {
        "slack" => json!({"text":message}),
        "teams" => {
            json!({"type":"message","attachments":[{"contentType":"application/vnd.microsoft.card.adaptive","content":{"type":"AdaptiveCard","version":"1.2","$schema":"http://adaptivecards.io/schemas/adaptive-card.json","body":[{"type":"TextBlock","text":subject,"weight":"Bolder","wrap":true},{"type":"TextBlock","text":body,"wrap":true}]}}]})
        }
        "sparkpost" => {
            json!({"recipients":[{"address":{"email":to}}],"content":{"from":c.from,"subject":subject,"text":body},"options":{"transactional":true}})
        }
        _ => match c.kind.as_str() {
            "email" => {
                json!({"from":c.from,"to":[to],"subject":subject,"text":body,"category":"transactional"})
            }
            "sms" => {
                json!({"from":c.from,"to":to,"text":message.chars().take(1200).collect::<String>(),"category":"transactional"})
            }
            "whatsapp" => {
                json!({"from":c.from,"to":to,"template":substitute(c.template.as_ref().unwrap(),&message)})
            }
            "apple_messages" => json!({"from":c.from,"to":to,"text":{"body":message}}),
            "voice" => {
                json!({"from":c.from,"to":to,"sequence":substitute(c.sequence.as_ref().unwrap(),&message)})
            }
            _ => unreachable!(),
        },
    }
}
async fn send(
    i: &Integration,
    c: &Channel,
    secret: &str,
    subject: &str,
    body: &str,
) -> anyhow::Result<()> {
    let client = client()?;
    let recipients = if c.kind == "chat" {
        vec![String::new()]
    } else {
        c.to.clone()
    };
    let mut failures = Vec::new();
    for to in recipients {
        let endpoint = match i.provider.as_str() {
            "slack" | "teams" => webhook(&i.provider, secret)?.to_string(),
            "sparkpost" => format!(
                "https://{}/api/v1/transmissions",
                if i.region == "eu" {
                    "api.eu.sparkpost.com"
                } else {
                    "api.sparkpost.com"
                }
            ),
            _ => format!(
                "{}/v1/{}/{}",
                bird_base(&i.region),
                bird_product(&c.kind),
                if c.kind == "voice" {
                    "calls"
                } else {
                    "messages"
                }
            ),
        };
        let mut request = client
            .post(endpoint)
            .json(&payload(i, c, &to, subject, body));
        if i.provider == "bird" {
            request = request
                .bearer_auth(secret)
                .header("Idempotency-Key", uuid::Uuid::new_v4().to_string());
        }
        if i.provider == "sparkpost" {
            request = request.header(reqwest::header::AUTHORIZATION, secret);
        }
        let result = post(request, &i.provider).await;
        if let Err(e) = result {
            failures.push(e.to_string());
        }
    }
    ensure!(
        failures.is_empty(),
        "{} delivery attempt(s) failed: {}",
        failures.len(),
        failures.first().unwrap_or(&String::new())
    );
    Ok(())
}
async fn post(request: reqwest::RequestBuilder, provider: &str) -> anyhow::Result<()> {
    let mut response = request.send().await.map_err(|_| {
        anyhow::anyhow!("Provider connection failed; check connectivity, TLS and API region")
    })?;
    let status = response.status();
    ensure!(status.is_success(), "Provider rejected delivery (HTTP {}); check permission, sender, recipient and provider dashboard",status.as_u16());
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| anyhow::anyhow!("Provider response interrupted"))?
    {
        ensure!(
            bytes.len() + chunk.len() <= 256 * 1024,
            "Provider response is too large"
        );
        bytes.extend_from_slice(&chunk);
    }
    if provider == "sparkpost" {
        let value: Value = serde_json::from_slice(&bytes).context("Invalid provider response")?;
        ensure!(
            value["results"]["total_accepted_recipients"]
                .as_u64()
                .unwrap_or(0)
                > 0,
            "SparkPost accepted no recipients; check the provider dashboard"
        );
    }
    Ok(())
}
pub async fn test(
    value: Value,
    secret: Option<String>,
    channel: &str,
    confirmed: bool,
) -> anyhow::Result<Value> {
    ensure!(
        confirmed,
        "Confirm sending a real test notification to the configured recipients"
    );
    let mut i = parse(value, false)?;
    i.channels.retain(|c| c.kind == channel);
    for c in &mut i.channels {
        c.enabled = true;
    }
    let i = parse(serde_json::to_value(i)?, true)?;
    let secret = credential(&i, secret)?;
    let c = i
        .channels
        .iter()
        .find(|c| c.kind == channel)
        .context("Choose a configured delivery type")?;
    send(
        &i,
        c,
        &secret,
        "[PBSGui] integration test",
        "This is a test notification from PBSGui.",
    )
    .await?;
    Ok(
        json!({"message":"Provider accepted the test request. Check the recipient and provider delivery status; acceptance is not final delivery confirmation."}),
    )
}
pub async fn dispatch(subject: &str, body: &str) {
    let items = match load() {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("Cannot load notification integrations: {e:#}");
            return;
        }
    };
    for i in items.into_iter().filter(|i| i.enabled) {
        let result = async {
            let value = serde_json::to_value(&i)?;
            let i = parse(value, true)?;
            let secret = credential(&i, None)?;
            for c in i.channels.iter().filter(|c| c.enabled) {
                if let Err(e) = send(&i, c, &secret, subject, body).await {
                    tracing::warn!("Integration {} / {}: {e:#}", i.id, c.kind);
                }
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        if let Err(e) = result {
            tracing::warn!("Integration {}: {e:#}", i.id);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn provider_responses_check_acceptance_and_never_echo_private_error_bodies() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for (status, body, accepted) in [
            (200, r#"{"results":{"total_accepted_recipients":1}}"#, true),
            (200, r#"{"results":{"total_accepted_recipients":0}}"#, false),
            (403, "private-token-and-recipient", false),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let task = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = vec![0; 8192];
                let count = stream.read(&mut request).await.unwrap();
                let request = String::from_utf8_lossy(&request[..count]);
                assert!(request.starts_with("POST /test "));
                assert!(request.contains("fixture-key"));
                stream.write_all(format!("HTTP/1.1 {status} Result\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
            });
            let result = post(
                reqwest::Client::new()
                    .post(format!("http://{address}/test"))
                    .header("Authorization", "fixture-key")
                    .json(&json!({"test":true})),
                "sparkpost",
            )
            .await;
            assert_eq!(result.is_ok(), accepted);
            if let Err(e) = result {
                assert!(!e.to_string().contains("private-token"));
            }
            task.await.unwrap();
        }
    }
    #[test]
    fn invalid_provider_types_and_incomplete_templates_are_rejected() {
        let value = json!({"id":uuid::Uuid::new_v4().to_string(),"name":"alerts","provider":"bird","region":"us","enabled":true,"channels":[{"kind":"whatsapp","from":"+15550101010","to":["+15550101011"]}]});
        assert!(parse(value.clone(), true).is_err());
        assert!(parse(value.clone(), false).is_ok());
        let mut wrong = value;
        wrong["channels"][0]["kind"] = json!("unsupported");
        assert!(parse(wrong, false).is_err());
    }
    #[test]
    fn provider_payloads_preserve_channels_and_substitute_only_message_values() {
        let mut i = Integration {
            id: uuid::Uuid::new_v4().to_string(),
            name: "alerts".into(),
            provider: "bird".into(),
            region: "us".into(),
            enabled: true,
            channels: vec![],
        };
        let mut c = Channel {
            kind: "email".into(),
            from: "sender@example.com".into(),
            to: vec!["recipient@example.com".into()],
            ..Default::default()
        };
        assert_eq!(
            payload(&i, &c, &c.to[0], "subject", "body")["to"],
            json!(["recipient@example.com"])
        );
        c.kind = "whatsapp".into();
        c.template = Some(json!({"id":"backup_alert","parameters":{"message":"{{message}}"}}));
        assert_eq!(
            payload(&i, &c, &c.to[0], "subject", "body")["template"]["parameters"]["message"],
            "subject\nbody"
        );
        i.provider = "teams".into();
        assert_eq!(
            payload(&i, &c, "", "subject", "body")["attachments"][0]["contentType"],
            "application/vnd.microsoft.card.adaptive"
        );
        assert!(webhook(
            "slack",
            "https://hooks.slack.com.evil.example/services/secret"
        )
        .is_err());
        assert!(webhook("teams", "https://example.com/webhook").is_err());
    }
}
