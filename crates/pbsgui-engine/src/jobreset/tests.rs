use super::*;
fn fixture() -> (tempfile::TempDir, JobStore, Job) {
    let dir = tempfile::tempdir().unwrap();
    let store = JobStore::with_path(dir.path().join("jobs.json"));
    let job:Job=serde_json::from_value(json!({"id":uuid::Uuid::new_v4().to_string(),"name":"Nightly","source":{"type":"files","sources":["D:/Data"],"change_detection":true},"destination":{"type":"folder","path":dir.path().join("destination")},"schedule":{"kind":"manual"},"last_run":123,"last_status":"failed","encrypted":true,"compress":true})).unwrap();
    store.save_job(job.clone()).unwrap();
    (dir, store, job)
}
#[tokio::test]
async fn preview_and_exact_confirmation_preserve_destination_and_other_job_state() {
    let (dir, store, job) = fixture();
    let root = crate::config::config_dir();
    let fp = root.join("state").join(format!("{}.fp", job.id));
    std::fs::create_dir_all(fp.parent().unwrap()).unwrap();
    std::fs::write(&fp, b"fingerprint").unwrap();
    let destination = dir.path().join("existing-backup.bak");
    std::fs::write(&destination, b"backup data").unwrap();
    let history_before = store.history(&job.id).unwrap();
    let preview = reset(&store, &job.id, None, None).await.unwrap();
    let token = preview["preview_token"].as_str().unwrap();
    assert!(fp.exists());
    for confirmation in ["confirm", "CONFIRM ", "", "yes"] {
        assert!(reset(&store, &job.id, Some(token), Some(confirmation))
            .await
            .is_err());
        assert!(fp.exists());
    }
    assert!(reset(&store, &job.id, Some("stale"), Some("CONFIRM"))
        .await
        .is_err());
    reset(&store, &job.id, Some(token), Some("CONFIRM"))
        .await
        .unwrap();
    assert!(!fp.exists());
    assert!(force_full(&job.id).unwrap());
    assert_eq!(std::fs::read(&destination).unwrap(), b"backup data");
    let saved = store.get(&job.id).unwrap();
    assert_eq!(store.history(&job.id).unwrap(), history_before);
    assert!(saved.last_run.is_none());
    assert!(saved.last_status.is_none());
    assert!(same_job(&job, &saved));
    let state = load(&job.id).unwrap().unwrap();
    let item = state
        .files
        .iter()
        .find(|item| item.relative.to_string_lossy().ends_with(".fp"))
        .unwrap();
    assert_eq!(
        std::fs::read(archive(&state, item).unwrap()).unwrap(),
        b"fingerprint"
    );
    completed(&saved).unwrap();
    assert!(!force_full(&job.id).unwrap());
    std::fs::remove_file(marker(&job.id)).unwrap();
    std::fs::remove_dir_all(root.join("job-resets/archive").join(state.id)).unwrap();
}
#[tokio::test]
async fn changed_state_invalidates_review_and_interrupted_reset_blocks_runs_until_resumed() {
    let (_dir, store, job) = fixture();
    let mut reviewed = inventory(&store, &job).await.unwrap();
    let path = target(&reviewed.files[0].relative).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"old").unwrap();
    let preview = reset(&store, &job.id, None, None).await.unwrap();
    std::fs::write(&path, b"changed").unwrap();
    assert!(reset(
        &store,
        &job.id,
        preview["preview_token"].as_str(),
        Some("CONFIRM")
    )
    .await
    .is_err());
    assert!(load(&job.id).unwrap().is_none());
    reviewed = inventory(&store, &job).await.unwrap();
    save(&reviewed).unwrap();
    assert!(force_full(&job.id).is_err());
    // Simulate interruption after the first original was retained and its pointer removed.
    let item = &reviewed.files[0];
    durable(&archive(&reviewed, item).unwrap(), b"changed").unwrap();
    std::fs::remove_file(&path).unwrap();
    let preview = reset(&store, &job.id, None, None).await.unwrap();
    assert_eq!(preview["resuming"], true);
    reset(
        &store,
        &job.id,
        preview["preview_token"].as_str(),
        Some("CONFIRM"),
    )
    .await
    .unwrap();
    assert!(force_full(&job.id).unwrap());
    std::fs::remove_file(marker(&job.id)).unwrap();
    std::fs::remove_dir_all(
        crate::config::config_dir()
            .join("job-resets/archive")
            .join(reviewed.id),
    )
    .unwrap();
}
#[test]
fn unsafe_paths_and_unsigned_markers_cannot_clear_local_configuration() {
    for path in [
        "../accounts.json",
        "C:/outside",
        "C:outside",
        "\\\\host\\share",
        "state\\..\\accounts.json",
        "/outside",
    ] {
        assert!(target(Path::new(path)).is_err(), "{path}");
    }
    assert!(target(Path::new("state/job.fp")).is_ok());
    let id = uuid::Uuid::new_v4().to_string();
    let path = marker(&id);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{}").unwrap();
    assert!(force_full(&id).is_err());
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn shared_sql_state_is_refused_before_any_network_or_state_change() {
    let (_dir, store, mut job) = fixture();
    let connection_id = uuid::Uuid::new_v4().to_string();
    job.source=serde_json::from_value(json!({"type":"sql","connection_id":connection_id,"databases":["Sales"],"protection":{"plan":"daily_restore_points","schedule":{"kind":"manual"}}})).unwrap();
    store.save_job(job.clone()).unwrap();
    let mut other = job.clone();
    other.id = uuid::Uuid::new_v4().to_string();
    other.name = "Other".into();
    if let JobSource::Sql { databases, .. } = &mut other.source {
        *databases = vec!["sales".into()];
    }
    store.save_job(other).unwrap();
    let error = reset(&store, &job.id, None, None).await.unwrap_err();
    assert!(error.to_string().contains("shared"));
    assert!(load(&job.id).unwrap().is_none());
}
#[tokio::test]
async fn reset_keeps_history_and_rejects_late_completion_from_an_old_run() {
    let (_dir, store, job) = fixture();
    let run = uuid::Uuid::new_v4().to_string();
    store
        .record_run_with_id(&job.id, 100, "failed".into(), Some(run.clone()))
        .unwrap();
    let before = store.history(&job.id).unwrap();
    let view = reset(&store, &job.id, None, None).await.unwrap();
    reset(
        &store,
        &job.id,
        view["preview_token"].as_str(),
        Some("CONFIRM"),
    )
    .await
    .unwrap();
    assert_eq!(store.history(&job.id).unwrap(), before);
    store
        .record_run_with_id(&job.id, 999, "old tail".into(), Some(run))
        .unwrap();
    assert!(store.get(&job.id).unwrap().last_run.is_none());
    assert_eq!(store.history(&job.id).unwrap(), before);
    let state = load(&job.id).unwrap().unwrap();
    std::fs::remove_file(marker(&job.id)).unwrap();
    let base = crate::config::config_dir().join("job-resets/archive");
    let archive = base.join(&state.id);
    assert_eq!(archive.parent(), Some(base.as_path()));
    assert_eq!(
        uuid::Uuid::parse_str(&state.id).unwrap().to_string(),
        state.id
    );
    if archive.exists() {
        std::fs::remove_dir_all(archive).unwrap();
    }
}
