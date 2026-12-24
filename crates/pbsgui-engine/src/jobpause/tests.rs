use super::*;
fn job() -> Job {
    serde_json::from_value(json!({"id":uuid::Uuid::new_v4().to_string(),"name":"Nightly","source":{"type":"sql","connection_id":"fixture","databases":["A","B"],"protection":{"plan":"daily_restore_points","schedule":{"kind":"manual"}}},"destination":{"type":"folder","path":"C:/fixture/backups"},"schedule":{"kind":"manual"},"encrypted":false,"compress":true})).unwrap()
}
#[tokio::test]
async fn pause_waits_for_commit_then_resumes_remaining_databases_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let store = Pauses::at(dir.path().join("job-pauses"));
    let job = job();
    store
        .begin(&job, crate::backup::SqlRun::Log, "run-one")
        .unwrap();
    let entered = tokio::sync::Notify::new();
    let release = tokio::sync::Notify::new();
    let backup = store.database(&job.id, "A", async {
        entered.notify_one();
        release.notified().await;
        Ok(Some(BackupStats {
            bytes: 42,
            ..Default::default()
        }))
    });
    let pause = async {
        entered.notified().await;
        store.request(&job).unwrap();
        assert!(store.requested(&job.id).unwrap());
        release.notify_one();
    };
    let (result, _) = tokio::join!(backup, pause);
    assert_eq!(result.unwrap().unwrap().bytes, 42);
    let failure = store
        .database(&job.id, "B", async {
            panic!("the next SQL command must not start")
        })
        .await
        .unwrap_err();
    assert!(is_paused(&failure));
    store.note_warning(&job.id).unwrap();
    store.finish(&job, false, true).unwrap();
    let reopened = Pauses::at(dir.path().join("job-pauses"));
    assert!(reopened.requested(&job.id).unwrap());
    assert!(reopened.warning(&job.id).unwrap());
    assert!(reopened
        .begin(&job, crate::backup::SqlRun::Full, "blocked")
        .is_err());
    assert_eq!(reopened.resume(&job).unwrap()["continuation"], true);
    assert!(matches!(
        reopened
            .begin(&job, crate::backup::SqlRun::Full, "run-two")
            .unwrap(),
        crate::backup::SqlRun::Log
    ));
    let cached = reopened
        .database(&job.id, "A", async {
            panic!("committed database must not be backed up twice")
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cached.bytes, 42);
    let next = reopened
        .database(&job.id, "B", async {
            Ok(Some(BackupStats {
                bytes: 84,
                ..Default::default()
            }))
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(next.bytes, 84);
    reopened.finish(&job, true, false).unwrap();
    assert!(!reopened.pending(&job.id).unwrap());
}
#[tokio::test]
async fn a_crash_after_pause_request_retains_commits_and_failed_operations_are_retried() {
    let dir = tempfile::tempdir().unwrap();
    let store = Pauses::at(dir.path().into());
    let job = job();
    store
        .begin(&job, crate::backup::SqlRun::Full, "one")
        .unwrap();
    store
        .database(&job.id, "A", async { Ok(Some(BackupStats::default())) })
        .await
        .unwrap();
    store.request(&job).unwrap();
    let reopened = Pauses::at(dir.path().into());
    assert_eq!(reopened.resume(&job).unwrap()["continuation"], true);
    reopened
        .begin(&job, crate::backup::SqlRun::Full, "two")
        .unwrap();
    assert!(reopened
        .database(&job.id, "B", async { anyhow::bail!("SQL failed") })
        .await
        .is_err());
    assert!(!reopened
        .load(&job.id)
        .unwrap()
        .unwrap()
        .completed
        .contains_key("B"));
}
#[test]
fn changed_workloads_and_tampered_checkpoints_fail_closed_without_deleting_payloads() {
    let dir = tempfile::tempdir().unwrap();
    let store = Pauses::at(dir.path().join("state"));
    let mut job = job();
    store
        .begin(&job, crate::backup::SqlRun::Full, "one")
        .unwrap();
    store.request(&job).unwrap();
    store.finish(&job, false, true).unwrap();
    let payload = dir.path().join("existing.bak");
    std::fs::write(&payload, b"preserved").unwrap();
    job.compress = false;
    assert!(store.resume(&job).is_err());
    assert!(store.cancel(&job.id).unwrap());
    assert!(store.requested(&job.id).unwrap());
    store.resume(&job).unwrap();
    store
        .begin(&job, crate::backup::SqlRun::Full, "new")
        .unwrap();
    assert!(store.load(&job.id).unwrap().unwrap().completed.is_empty());
    let path = store.path(&job.id);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[20] ^= 1;
    std::fs::write(path, bytes).unwrap();
    assert!(store.requested(&job.id).is_err());
    assert!(store
        .begin(&job, crate::backup::SqlRun::Full, "blocked")
        .is_err());
    assert_eq!(std::fs::read(payload).unwrap(), b"preserved");
}

#[tokio::test]
async fn pause_blocks_new_runs_and_resume_waits_for_the_active_claim_to_release() {
    let job = job();
    let store = pauses();
    let guard = crate::backup::hold_run_for_test(&job.id);
    store
        .begin(&job, crate::backup::SqlRun::Full, "active")
        .unwrap();
    assert_eq!(store.request(&job).unwrap()["pausing"], true);
    assert!(store.resume(&job).is_err());
    drop(guard);
    store.finish(&job, false, true).unwrap();
    let (events, _rx) = tokio::sync::mpsc::channel(8);
    let report = crate::backup::run_job(&job, events).await.unwrap();
    assert!(!report.attempted);
    assert!(!crate::backup::is_running(&job.id));
    assert!(store.requested(&job.id).unwrap());
    store.resume(&job).unwrap();
    assert!(!store.requested(&job.id).unwrap());
    store.cancel(&job.id).unwrap();
}
