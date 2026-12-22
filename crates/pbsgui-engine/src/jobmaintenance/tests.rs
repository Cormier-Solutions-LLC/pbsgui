use super::*;
fn fixture() -> (tempfile::TempDir, crate::jobstore::JobStore, Job) {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::jobstore::JobStore::with_path(dir.path().join("jobs.json"));
    let id = uuid::Uuid::new_v4().to_string();
    let job:Job=serde_json::from_value(serde_json::json!({"id":id,"name":"Fixture","source":{"type":"files","sources":["C:\\source"],"excludes":[]},"destination":{"type":"pbs","server_id":"fixture","backup_id":"job"},"schedule":{"kind":"manual"},"enabled":false,"encrypted":false,"compress":true})).unwrap();
    store.save_job(job.clone()).unwrap();
    (dir, store, job)
}
#[tokio::test]
async fn deletion_requires_exact_confirmation_rejects_active_jobs_and_keeps_history() {
    let (_dir, store, job) = fixture();
    store.record_run(&job.id, 123, "cancelled".into()).unwrap();
    for word in ["", "yes", "DELETE"] {
        assert!(delete(&store, &job.id, word, false).await.is_err());
        assert!(store.get(&job.id).is_some());
    }
    let held = crate::backup::hold_run_for_test(&job.id);
    assert!(delete(&store, &job.id, "delete", false).await.is_err());
    drop(held);
    let result = delete(&store, &job.id, "delete", false).await.unwrap();
    assert_eq!(result["cleanup_queued"], false);
    assert!(store.get(&job.id).is_none());
    assert!(deleted(&job.id));
    assert_eq!(
        store.archived_history(&job.id).unwrap()[0].status,
        "cancelled"
    );
    assert!(crate::backup::claim_maintenance(&job.id).is_none());
    assert!(archived().unwrap().iter().any(|j| j.id == job.id));
}
