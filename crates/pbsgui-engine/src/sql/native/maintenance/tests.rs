use super::*;
#[test]
fn local_cleanup_removes_only_the_exact_regular_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("one.bak");
    let other = dir.path().join("two.bak");
    std::fs::write(&path, b"one").unwrap();
    std::fs::write(&other, b"two").unwrap();
    assert_eq!(remove_local(path.clone()).unwrap(), 3);
    assert_eq!(remove_local(path).unwrap(), 0);
    assert_eq!(std::fs::read(other).unwrap(), b"two");
    assert!(remove_local(dir.path().into()).is_err());
}

fn fixture(root: &Path) -> (SqlConnection, Journal, Task) {
    let operation = uuid::Uuid::new_v4().to_string();
    let connection:SqlConnection=serde_json::from_value(json!({"id":"fixture","name":"Fixture","server":"DB01","port":1433,"auth":{"kind":"integrated"},"staging":{"sql_path":"\\\\ENGINE\\SqlStage$","read_path":root,"databases":["db"]}})).unwrap();
    let journal:Journal=serde_json::from_value(json!({"version":1,"operation":operation,"connection_id":"fixture","job_id":"job","run_id":"current-run","database":"db","source":{"server":"DB01","port":1433},"sql_file":format!("\\\\ENGINE\\SqlStage$\\{operation}.bak"),"read_file":root.join(format!("{operation}.bak")),"kind":"full","copy_only":false,"snapshot_time":10,"pbs_server":"pbs","backup_id":"backup","output_file":null})).unwrap();
    let task = Task {
        version: 1,
        created: 20,
        mode: "cancel".into(),
        job_id: "job".into(),
        run_id: Some("current-run".into()),
        retain_incomplete: true,
        keep_finished: true,
        replacement: None,
        last_attempt: 0,
        done: Vec::new(),
        bytes_removed: 0,
        notes: Vec::new(),
        complete: false,
    };
    (connection, journal, task)
}
#[test]
fn source_validation_rejects_prefixes_changed_roots_and_unapproved_endpoints() {
    let dir = tempfile::tempdir().unwrap();
    let (c, j, _) = fixture(dir.path());
    valid_source(&c, &j).unwrap();
    let mut wrong = j.clone();
    wrong.read_file = dir
        .path()
        .join(format!("{}-other.bak", j.operation))
        .display()
        .to_string();
    assert!(valid_source(&c, &wrong).is_err());
    wrong = j.clone();
    wrong.kind = SqlBackupType::Log;
    assert!(valid_source(&c, &wrong).is_err());
    wrong = j.clone();
    wrong.source.server = "UNREVIEWED".into();
    assert!(valid_source(&c, &wrong).is_err());
    let mut c = c;
    c.staging.as_mut().unwrap().read_path = dir.path().join("another").display().to_string();
    assert!(valid_source(&c, &j).is_err());
}
#[test]
fn cancellation_matches_only_the_confirmed_job_and_run() {
    let dir = tempfile::tempdir().unwrap();
    let (c, j, mut task) = fixture(dir.path());
    assert!(selected(&task, &j, &c));
    task.run_id = Some("another-run".into());
    assert!(!selected(&task, &j, &c));
    task.run_id = None;
    assert!(!selected(&task, &j, &c));
    task.mode = "delete".into();
    assert!(selected(&task, &j, &c));
    task.job_id = "another-job".into();
    assert!(!selected(&task, &j, &c));
}
#[test]
fn successful_full_cleanup_is_opt_in_and_bound_to_same_database_and_destination() {
    let dir = tempfile::tempdir().unwrap();
    let (mut c, j, mut task) = fixture(dir.path());
    let mut replacement = j.clone();
    replacement.operation = uuid::Uuid::new_v4().to_string();
    replacement.snapshot_time = 15;
    replacement.uploaded = true;
    replacement.meta = Some(json!({"operation_id":replacement.operation}));
    task.mode = "after_full".into();
    task.replacement = Some(replacement);
    assert!(!selected(&task, &j, &c));
    c.recovery_policy.cleanup_after_full = true;
    assert!(selected(&task, &j, &c));
    c.recovery_policy.cleanup_retained = false;
    assert!(!selected(&task, &j, &c));
    c.recovery_policy.cleanup_retained = true;
    task.replacement.as_mut().unwrap().pbs_server = Some("different-pbs".into());
    assert!(!selected(&task, &j, &c));
    task.replacement.as_mut().unwrap().pbs_server = Some("pbs".into());
    task.replacement.as_mut().unwrap().database = "other-db".into();
    assert!(!selected(&task, &j, &c));
}
#[tokio::test]
async fn an_uncommitted_or_changed_replacement_never_authorizes_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let (_, mut j, _) = fixture(dir.path());
    let store = crate::jobstore::JobStore::with_path(dir.path().join("jobs.json"));
    assert!(replacement_present(&j, &store).await.is_err());
    let path = dir.path().join("replacement.bak");
    std::fs::write(&path, b"new").unwrap();
    j.pbs_server = None;
    j.output_file = Some(path.display().to_string());
    j.uploaded = true;
    j.bytes = 3;
    j.meta = Some(json!({"operation_id":j.operation}));
    std::fs::write(
        format!("{}.meta.json", path.display()),
        serde_json::to_vec(&json!({"operation_id":"different-operation"})).unwrap(),
    )
    .unwrap();
    assert!(replacement_present(&j, &store).await.is_err());
    std::fs::write(
        format!("{}.meta.json", path.display()),
        serde_json::to_vec(&json!({"operation_id":j.operation})).unwrap(),
    )
    .unwrap();
    replacement_present(&j, &store).await.unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"new");
}

#[test]
fn missing_payload_check_requires_the_exact_operation_filename() {
    let directory = tempfile::tempdir().unwrap();
    let (_, mut journal, _) = fixture(directory.path());
    assert!(payload_missing(&journal).unwrap());
    std::fs::write(&journal.read_file, b"staged").unwrap();
    assert!(!payload_missing(&journal).unwrap());
    journal.read_file = directory.path().join("other.bak").display().to_string();
    assert!(payload_missing(&journal).is_err());
}
