//! Local-account email recovery. Capabilities live only in memory and never in logs.
use super::*;

const LINK_ERROR: &str = "Link is invalid or expired; request another";
const ACK: &str = "If an eligible local account has a saved recovery email, a link will arrive shortly. Links expire after 10 minutes.";

struct Grant {
    user: LocalUser,
    binding: String,
    reset: bool,
    expires: Instant,
}
pub(super) struct EmailLinks {
    grants: HashMap<String, Grant>,
    recent: HashMap<String, Instant>,
    window: Instant,
    attempts: u32,
}
impl Default for EmailLinks {
    fn default() -> Self {
        Self {
            grants: HashMap::new(),
            recent: HashMap::new(),
            window: Instant::now(),
            attempts: 0,
        }
    }
}
impl EmailLinks {
    fn permit_request(&mut self) -> bool {
        if self.window.elapsed() >= Duration::from_secs(60) {
            self.window = Instant::now();
            self.attempts = 0;
        }
        self.attempts = self.attempts.saturating_add(1);
        self.grants
            .retain(|_, grant| grant.expires > Instant::now());
        self.recent
            .retain(|_, when| when.elapsed() < Duration::from_secs(60));
        self.attempts <= 6
    }
    fn issue(&mut self, user: LocalUser, binding: String, reset: bool) -> Option<String> {
        if self.recent.contains_key(&user.username) || self.grants.len() >= 128 {
            return None;
        }
        self.recent.insert(user.username.clone(), Instant::now());
        self.grants
            .retain(|_, grant| grant.user.username != user.username);
        let token = random_secret();
        self.grants.insert(
            digest(&token),
            Grant {
                user,
                binding,
                reset,
                expires: Instant::now() + Duration::from_secs(600),
            },
        );
        Some(token)
    }
    fn consume(&mut self, token: &str, reset: bool) -> anyhow::Result<Grant> {
        ensure!(
            token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()),
            LINK_ERROR
        );
        let key = digest(token);
        let grant = self.grants.get(&key).context(LINK_ERROR)?;
        ensure!(
            grant.expires > Instant::now() && grant.reset == reset,
            LINK_ERROR
        );
        Ok(self
            .grants
            .remove(&key)
            .expect("grant held under auth mutex"))
    }
}

impl Auth {
    fn email_origin(&self) -> Option<url::Url> {
        let value: serde_json::Value = serde_json::from_slice(
            &pbsgui_core::storage::read(self.store.directory().join("web.json")).ok()?,
        )
        .ok()?;
        if value["enabled"] != true || value["enforce_tls"] != true {
            return None;
        }
        let origin = url::Url::parse(value["public_url"].as_str()?).ok()?;
        if origin.scheme() != "https"
            || origin.host_str().is_none()
            || !origin.username().is_empty()
            || origin.password().is_some()
            || origin.path() != "/"
            || origin.query().is_some()
            || origin.fragment().is_some()
        {
            return None;
        }
        Some(origin)
    }
    pub(super) fn email_available(&self) -> bool {
        crate::notify::account_email_configured() && self.email_origin().is_some()
    }
    fn email_eligible(&self, user: &LocalUser) -> bool {
        user.enabled
            && user.email.is_some()
            && (!self.store.directory().join("proxmox-auth.json").exists()
                || user.role == UserRole::Admin)
    }
    pub(super) fn email_start(self: &Arc<Self>, name: &str, reset: bool) -> anyhow::Result<Reply> {
        ensure!(
            self.email_available(),
            "Email sign-in requires enabled SMTP and a configured HTTPS public URL in Settings"
        );
        let permitted = self.email_links.lock().unwrap().permit_request();
        let user = if permitted && name.len() <= 254 {
            self.store.users()?.into_iter().find(|u| {
                self.email_eligible(u)
                    && (u.username.eq_ignore_ascii_case(name.trim())
                        || u.email
                            .as_ref()
                            .is_some_and(|e| e.eq_ignore_ascii_case(name.trim())))
            })
        } else {
            None
        };
        // SMTP runs in the background for both request types. Public replies reveal neither
        // account existence, saved address, delivery failure nor throttling state.
        if let Some(user) = user {
            if let Ok(slot) = self.email_slots.clone().try_acquire_owned() {
                let token = self.email_links.lock().unwrap().issue(
                    user.clone(),
                    self.store.recovery_binding(&user.username)?,
                    reset,
                );
                if let Some(token) = token {
                    let mut link = self.email_origin().context("Email recovery URL changed")?;
                    link.set_fragment(Some(&format!(
                        "pbsgui-recovery={}.{}",
                        if reset { "reset" } else { "login" },
                        token
                    )));
                    let auth = self.clone();
                    tokio::spawn(async move {
                        let _slot = slot;
                        let action = if reset {
                            "reset your password"
                        } else {
                            "sign in"
                        };
                        let body = format!("Use this link to {action} to PBSGui:\n\n{link}\n\nThis link expires after 10 minutes and can be used once. Open it only if you requested it. If you did not request it, ignore this message. Your existing password is unchanged.");
                        let result = tokio::time::timeout(
                            Duration::from_secs(12),
                            crate::notify::send_account_email(
                                user.email.as_deref().unwrap(),
                                if reset {
                                    "Reset your PBSGui password"
                                } else {
                                    "Your PBSGui magic login link"
                                },
                                &body,
                            ),
                        )
                        .await;
                        if !matches!(result, Ok(Ok(()))) {
                            auth.email_links
                                .lock()
                                .unwrap()
                                .grants
                                .remove(&digest(&token));
                            tracing::warn!(
                                "Account email could not be delivered; check SMTP configuration"
                            );
                        }
                    });
                }
            }
        }
        Ok(Reply::Finished {
            success: true,
            message: ACK.into(),
        })
    }
    pub(super) async fn email_finish(
        &self,
        token: String,
        password: Option<String>,
    ) -> anyhow::Result<Reply> {
        ensure!(
            self.email_available(),
            "Email sign-in is unavailable; use password sign-in or local admin recovery"
        );
        if let Some(password) = &password {
            ensure!(
                (12..=256).contains(&password.len()),
                "Password must be 12–256 UTF-8 bytes"
            );
        }
        let grant = self
            .email_links
            .lock()
            .unwrap()
            .consume(&token, password.is_some())?;
        let user = self.store.user(&grant.user.username).context(LINK_ERROR)?;
        ensure!(
            self.email_eligible(&user)
                && user == grant.user
                && self.store.recovery_binding(&user.username)? == grant.binding,
            LINK_ERROR
        );
        if let Some(password) = password {
            let accounts = self.store.clone();
            tokio::task::spawn_blocking(move || {
                accounts.reset_password(&user.username, &grant.binding, &password)
            })
            .await??;
            Ok(Reply::Finished { success: true, message: "Password reset. Sign in with your new password; previous sessions have been revoked.".into() })
        } else {
            self.issue(user, Identity::Local)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn user() -> LocalUser {
        LocalUser {
            username: "fixture".into(),
            role: UserRole::ReadOnly,
            enabled: true,
            master: false,
            revision: 7,
            email: Some("fixture@example.invalid".into()),
        }
    }
    #[test]
    fn links_are_hashed_single_use_expiring_and_bound_to_purpose() {
        let mut links = EmailLinks::default();
        let token = links.issue(user(), "fixture".into(), true).unwrap();
        assert!(!links.grants.contains_key(&token));
        assert!(links.consume(&token, false).is_err());
        assert_eq!(links.consume(&token, true).unwrap().user.revision, 7);
        assert!(links.consume(&token, true).is_err());
        links.recent.clear();
        let token = links.issue(user(), "fixture".into(), false).unwrap();
        links.grants.get_mut(&digest(&token)).unwrap().expires = Instant::now();
        assert!(links.consume(&token, false).is_err());
    }
    #[test]
    fn request_limits_and_replacement_bound_memory_and_email_volume() {
        let mut links = EmailLinks::default();
        for _ in 0..6 {
            assert!(links.permit_request());
        }
        assert!(!links.permit_request());
        let first = links.issue(user(), "fixture".into(), true).unwrap();
        assert!(links.issue(user(), "fixture".into(), true).is_none());
        links.recent.clear();
        assert!(links.issue(user(), "fixture".into(), false).is_some());
        assert!(links.consume(&first, true).is_err());
    }
    #[tokio::test]
    async fn smtp_reset_and_magic_login_preserve_account_and_session_boundaries() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let smtp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = smtp.local_addr().unwrap().port();
        let delivery = tokio::spawn(async move {
            let (socket, _) = smtp.accept().await.unwrap();
            let mut socket = BufReader::new(socket);
            socket
                .get_mut()
                .write_all(b"220 fixture SMTP\r\n")
                .await
                .unwrap();
            let mut transcript = String::new();
            let mut data = false;
            loop {
                let mut line = String::new();
                if socket.read_line(&mut line).await.unwrap() == 0 {
                    break;
                }
                transcript.push_str(&line);
                let response = if data {
                    if line == ".\r\n" {
                        data = false;
                        Some("250 accepted\r\n")
                    } else {
                        None
                    }
                } else if line.starts_with("EHLO") {
                    Some("250-fixture\r\n250 8BITMIME\r\n")
                } else if line.starts_with("DATA") {
                    data = true;
                    Some("354 send message\r\n")
                } else if line.starts_with("QUIT") {
                    socket
                        .get_mut()
                        .write_all(b"221 goodbye\r\n")
                        .await
                        .unwrap();
                    break;
                } else {
                    Some("250 OK\r\n")
                };
                if let Some(response) = response {
                    socket
                        .get_mut()
                        .write_all(response.as_bytes())
                        .await
                        .unwrap();
                }
            }
            transcript
        });
        let mut settings = crate::notify::load();
        settings.email = pbsgui_ipc::EmailSettings {
            enabled: true,
            host: "127.0.0.1".into(),
            port,
            security: pbsgui_ipc::EmailSecurity::None,
            username: String::new(),
            from: "pbsgui@example.invalid".into(),
            to: vec!["operations@example.invalid".into()],
        };
        crate::notify::save(&settings).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("users.json"));
        let key = store.setup_key().unwrap();
        store
            .bootstrap(&key, "master", "original fixture password")
            .unwrap();
        store
            .save_with_email(
                "master",
                UserRole::Admin,
                true,
                None,
                Some("owner@example.invalid"),
            )
            .unwrap();
        std::fs::write(dir.path().join("web.json"), br#"{"enabled":true,"enforce_tls":true,"public_url":"https://backup.example.invalid:8079"}"#).unwrap();
        let auth = Auth::with_store(store.clone());
        let Reply::AuthSession {
            token: old_session, ..
        } = auth
            .credentials(Request::AuthLogin {
                username: "master".into(),
                password: "original fixture password".into(),
            })
            .await
            .unwrap()
        else {
            panic!()
        };
        let absent = auth.email_start("absent", true).unwrap();
        let present = auth.email_start("MASTER", true).unwrap();
        assert_eq!(
            serde_json::to_value(absent).unwrap(),
            serde_json::to_value(present).unwrap()
        );
        let message = tokio::time::timeout(Duration::from_secs(15), delivery)
            .await
            .unwrap()
            .unwrap()
            .replace("=\r\n", "")
            .replace("=3D", "=");
        assert!(message.contains("RCPT TO:<owner@example.invalid>"));
        assert!(!message.contains("operations@example.invalid"));
        assert!(message.contains("https://backup.example.invalid:8079/#pbsgui-recovery=reset."));
        let token = message.split("#pbsgui-recovery=reset.").nth(1).unwrap()[..64].to_owned();
        assert!(matches!(
            auth.credentials(Request::AuthEmailFinish {
                token: token.clone(),
                password: Some("replacement fixture password".into())
            })
            .await
            .unwrap(),
            Reply::Finished { success: true, .. }
        ));
        assert!(auth.validate(&old_session).await.is_err());
        assert!(store.verify("master", "original fixture password").is_err());
        assert!(store
            .verify("master", "replacement fixture password")
            .is_ok());
        assert!(auth
            .email_finish(token, Some("another fixture password".into()))
            .await
            .is_err());
        auth.email_links.lock().unwrap().recent.clear();
        let token = auth
            .email_links
            .lock()
            .unwrap()
            .issue(
                store.user("master").unwrap(),
                store.recovery_binding("master").unwrap(),
                false,
            )
            .unwrap();
        let Reply::AuthSession {
            token: session,
            user,
            ..
        } = auth.email_finish(token.clone(), None).await.unwrap()
        else {
            panic!()
        };
        assert_eq!(user.role, UserRole::Admin);
        assert!(auth.validate(&session).await.is_ok());
        assert!(auth.email_finish(token, None).await.is_err());
        auth.email_links.lock().unwrap().recent.clear();
        let token = auth
            .email_links
            .lock()
            .unwrap()
            .issue(
                store.user("master").unwrap(),
                store.recovery_binding("master").unwrap(),
                false,
            )
            .unwrap();
        store
            .save_with_email(
                "master",
                UserRole::Admin,
                true,
                None,
                Some("replacement@example.invalid"),
            )
            .unwrap();
        assert!(auth.email_finish(token, None).await.is_err());
        store
            .save_with_email(
                "reader",
                UserRole::ReadOnly,
                true,
                Some("reader fixture password"),
                Some("reader@example.invalid"),
            )
            .unwrap();
        let token = auth
            .email_links
            .lock()
            .unwrap()
            .issue(
                store.user("reader").unwrap(),
                store.recovery_binding("reader").unwrap(),
                false,
            )
            .unwrap();
        store.delete("reader").unwrap();
        store
            .save_with_email(
                "reader",
                UserRole::ReadOnly,
                true,
                Some("reader fixture password"),
                Some("reader@example.invalid"),
            )
            .unwrap();
        assert!(auth.email_finish(token, None).await.is_err());
        auth.email_links.lock().unwrap().recent.clear();
        let token = auth
            .email_links
            .lock()
            .unwrap()
            .issue(
                store.user("reader").unwrap(),
                store.recovery_binding("reader").unwrap(),
                false,
            )
            .unwrap();
        std::fs::write(dir.path().join("proxmox-auth.json"), b"provider fixture").unwrap();
        assert!(auth.email_finish(token, None).await.is_err());
        auth.email_links.lock().unwrap().recent.clear();
        let token = auth
            .email_links
            .lock()
            .unwrap()
            .issue(
                store.user("master").unwrap(),
                store.recovery_binding("master").unwrap(),
                true,
            )
            .unwrap();
        std::fs::write(dir.path().join("web.json"), br#"{"enabled":true,"enforce_tls":false,"public_url":"http://backup.example.invalid:8079"}"#).unwrap();
        assert!(auth
            .email_finish(token, Some("another fixture password".into()))
            .await
            .is_err());
    }
}
