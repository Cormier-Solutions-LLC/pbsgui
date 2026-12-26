//! One confirmed batch, one maintenance window, and separate outcomes per relay.
use super::*;
use pbsgui_ipc::RemoteServiceUpgrade;
use std::collections::BTreeSet;

fn take_reviews(
    upgrades: &[RemoteServiceUpgrade],
    leases: &mut BTreeMap<String, Review>,
    source: &str,
) -> anyhow::Result<Vec<Review>> {
    ensure!(
        !upgrades.is_empty() && upgrades.len() <= 64,
        "Select 1–64 reviewed relay upgrades"
    );
    let mut names = BTreeSet::new();
    let mut tokens = BTreeSet::new();
    // Validate the whole batch before consuming any one-time review.
    for item in upgrades {
        let name = item
            .target
            .upgrade_agent
            .as_deref()
            .context("Batches only upgrade existing relays")?;
        ensure!(
            names.insert(name.to_ascii_lowercase()) && tokens.insert(&item.preview_token),
            "A relay or access review appears more than once in the batch"
        );
        let review = leases
            .get(&item.preview_token)
            .context("A relay access review expired; verify the batch again")?;
        inspected(review, &item.target, &item.options, source)?;
    }
    Ok(upgrades
        .iter()
        .map(|item| leases.remove(&item.preview_token).unwrap())
        .collect())
}

pub async fn start(upgrades: Vec<RemoteServiceUpgrade>, confirmed: bool) -> anyhow::Result<Value> {
    ensure!(confirmed, "Confirm the reviewed relay upgrade batch first");
    ensure!(
        !upgrades.is_empty() && upgrades.len() <= 64,
        "Select 1–64 reviewed relay upgrades"
    );
    for item in &upgrades {
        validate(&item.target)?;
        ensure!(
            upgrade_agent(&item.target)?.is_some(),
            "Batches only upgrade existing relays"
        );
    }
    let permit = INSTALLS
        .try_acquire()
        .context("Another remote installation is active")?;
    let source = load::<UpdateSettings>(SETTINGS)?.repository;
    let reviews = take_reviews(&upgrades, &mut reviews().lock().unwrap(), &source)?;
    let id = uuid::Uuid::new_v4().to_string();
    let children: Vec<_> = upgrades.iter().map(|item| {
        json!({"id":uuid::Uuid::new_v4().to_string(),"name":item.options.name,"server":item.target.server,"phase":"queued","message":"Waiting for this relay's turn","done":false,"success":false,"updated_at":crate::config::unix_now()})
    }).collect();
    {
        let mut all = results().lock().unwrap();
        let now = crate::config::unix_now();
        all.retain(|_, v| v["done"] != true || v["updated_at"].as_i64().unwrap_or(0) > now - 3600);
        ensure!(
            all.len() + children.len() < 256,
            "Too many recent installation records; retry later"
        );
        for child in &children {
            all.insert(child["id"].as_str().unwrap().into(), child.clone());
        }
        all.insert(id.clone(), json!({"id":id,"phase":"queued","message":"Preparing relay upgrade batch","done":false,"success":false,"agents":children,"updated_at":now}));
    }
    let result = status(&id)?;
    tokio::spawn(async move {
        let _permit = permit;
        let (events, _) = tokio::sync::mpsc::channel(1);
        let task = crate::tasks::Run::begin(
            "relay_update",
            "Push upgrade all relay agents",
            None,
            current(),
            &[
                ("preparing", "Prepare package"),
                ("installing", "Upgrade relays"),
                ("finished", "Complete"),
            ],
            events,
        );
        let task = match task {
            Ok(task) => task,
            Err(error) => {
                fail_unfinished(
                    &id,
                    &children,
                    &format!("No upgrade started: task history could not be retained: {error:#}"),
                );
                return;
            }
        };
        results().lock().unwrap().get_mut(&id).unwrap()["task_group"] = json!(task.record.group);
        task.emit(pbsgui_ipc::Reply::Log {
            line: format!(
                "Reviewed relay queue: {}",
                upgrades
                    .iter()
                    .map(|item| item.options.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
        let work = async {
            let _exclusive = tokio::time::timeout(Duration::from_secs(5), ACTIVITY.write()).await.context("Batch deferred: wait for active jobs, restores and transfers to finish")?;
            let _flag = UpgradeFlag(true);
            UPGRADING.store(true, Ordering::SeqCst);
            ensure!(!installing() && !crate::engine_control::restarting() && !crate::configuration::restore_pending(), "Application maintenance is active; retry the relay upgrade later");
            update(&id, "preparing", "Preparing one matching verified package for the relay batch", false, false);
            let bundle = package().await?;
            let total = upgrades.len();
            let mut succeeded = 0usize;
            for (index, ((item, review), child)) in upgrades.into_iter().zip(reviews).zip(&children).enumerate() {
                let child_id = child["id"].as_str().unwrap();
                update(&id, "installing", &format!("Relay {}/{}: {}", index + 1, total, item.options.name), false, false);
                let (events, _) = tokio::sync::mpsc::channel(1);
                let child_task = crate::tasks::Run::begin("relay_update", &format!("Push relay upgrade on {}", item.target.server), None, current(), &[("verifying","Verify target"),("installing","Install service"),("connecting","Verify connection"),("finished","Complete")], events);
                let child_task = match child_task {
                    Ok(task) => task,
                    Err(error) => {
                        update(child_id, "needs_attention", &format!("No upgrade started: task history could not be retained: {error:#}"), true, false);
                        continue;
                    }
                };
                results().lock().unwrap().get_mut(child_id).unwrap()["task_group"] = json!(child_task.record.group);
                // Reviews were consumed at confirmation; machine, binary and enrollment
                // identities are rechecked immediately before each actual installation.
                let outcome = deploy(child_id, &item.target, &item.options, &review, true, &bundle).await;
                let (success, message) = match outcome {
                    Ok(message) => (true, message.to_owned()),
                    Err(error) => (false, format!("{error:#}. Inspect this relay before retrying; configuration, keys, enrollment and staged backups were retained.").replace(&item.target.credentials.password, "[redacted]")),
                };
                update(child_id, if success { "finished" } else { "needs_attention" }, &message, true, success);
                let _ = child_task.finish(success, &message);
                succeeded += usize::from(success);
                let progress = pbsgui_ipc::Reply::Progress { fraction: (index + 1) as f32 / total as f32, message: format!("{}: {}", item.options.name, if success { "upgraded" } else { "needs attention" }) };
                crate::tasks::external_event(&task.record.group, &progress);
            }
            Ok::<_, anyhow::Error>((succeeded == total, format!("Relay batch finished: {succeeded}/{total} upgraded; {} need attention. Failed installations were not retried automatically.", total - succeeded)))
        }.await;
        match work {
            Ok((success, message)) => {
                update(
                    &id,
                    if success {
                        "finished"
                    } else {
                        "needs_attention"
                    },
                    &message,
                    true,
                    success,
                );
                let _ = task.finish(success, &message);
            }
            Err(error) => {
                let message = format!("{error:#}. No remaining relay upgrades were started. Review the batch before retrying.");
                fail_unfinished(&id, &children, &message);
                let _ = task.finish(false, &message);
            }
        }
    });
    Ok(result)
}

fn fail_unfinished(id: &str, children: &[Value], message: &str) {
    for child in children {
        let child_id = child["id"].as_str().unwrap();
        if status(child_id).is_ok_and(|value| value["done"] != true) {
            update(child_id, "not_started", message, true, false);
        }
    }
    update(id, "needs_attention", message, true, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(name: &str) -> (RemoteServiceUpgrade, Review) {
        let target = RemoteServiceTarget {
            upgrade_agent: Some(name.into()),
            server: format!("{name}.example.test"),
            credentials: pbsgui_ipc::DestCredentials {
                username: "DOMAIN\\admin".into(),
                password: "redacted-fixture".into(),
            },
            kerberos: false,
            port: 5986,
        };
        let options = RemoteServiceOptions {
            name: name.into(),
            controller: String::new(),
            sql_host: None,
            install_directory: "C:\\Program Files\\PBSGui".into(),
            staging_directory: "D:\\Staging".into(),
            add_to_path: false,
            writer_identities: vec![],
        };
        let review = Review {
            binding: binding(&target),
            machine: name.into(),
            existing_sha: Some("a".repeat(64)),
            computer: name.into(),
            firewall_address: None,
            options: options.clone(),
            repository: "owner/repo".into(),
            expires: crate::config::unix_now() + 600,
        };
        (
            RemoteServiceUpgrade {
                target,
                options,
                preview_token: name.into(),
            },
            review,
        )
    }
    #[test]
    fn batch_reviews_are_consumed_once_only_after_every_target_matches() {
        let (first, a) = fixture("DB01");
        let (second, b) = fixture("DB02");
        let mut leases = BTreeMap::from([("DB01".into(), a), ("DB02".into(), b)]);
        let mut changed = second.clone();
        changed.target.server = "other.example.test".into();
        assert!(take_reviews(&[first.clone(), changed], &mut leases, "owner/repo").is_err());
        assert_eq!(leases.len(), 2);
        assert!(take_reviews(&[first.clone(), first.clone()], &mut leases, "owner/repo").is_err());
        assert_eq!(leases.len(), 2);
        assert_eq!(
            take_reviews(&[first.clone(), second.clone()], &mut leases, "owner/repo")
                .unwrap()
                .len(),
            2
        );
        assert!(leases.is_empty());
        assert!(take_reviews(&[first, second], &mut leases, "owner/repo").is_err());
    }
    #[test]
    fn batches_reject_new_installations_and_changed_sources() {
        let (mut item, review) = fixture("DB01");
        let mut leases = BTreeMap::from([("DB01".into(), review)]);
        assert!(take_reviews(std::slice::from_ref(&item), &mut leases, "other/repo").is_err());
        item.target.upgrade_agent = None;
        assert!(take_reviews(&[item], &mut leases, "owner/repo").is_err());
        assert!(take_reviews(&[], &mut leases, "owner/repo").is_err());
        assert_eq!(leases.len(), 1);
    }

    #[test]
    fn batch_status_exposes_live_children_and_preserves_completed_outcomes_on_abort() {
        let parent = uuid::Uuid::new_v4().to_string();
        let first = uuid::Uuid::new_v4().to_string();
        let second = uuid::Uuid::new_v4().to_string();
        let children = vec![json!({"id":first}), json!({"id":second})];
        {
            let mut all = results().lock().unwrap();
            all.insert(
                parent.clone(),
                json!({"id":parent,"agents":children,"done":false}),
            );
            all.insert(
                first.clone(),
                json!({"id":first,"name":"DB01","phase":"finished","done":true,"success":true}),
            );
            all.insert(
                second.clone(),
                json!({"id":second,"name":"DB02","phase":"queued","done":false,"success":false}),
            );
        }
        fail_unfinished(&parent, &children, "Maintenance unavailable");
        let value = status(&parent).unwrap();
        assert_eq!(value["agents"][0]["success"], true);
        assert_eq!(value["agents"][0]["phase"], "finished");
        assert_eq!(value["agents"][1]["phase"], "not_started");
        assert_eq!(value["done"], true);
        assert_eq!(value["success"], false);
        let mut all = results().lock().unwrap();
        for id in [parent, first, second] {
            all.remove(&id);
        }
    }
}
