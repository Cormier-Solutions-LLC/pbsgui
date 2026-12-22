use super::*;
fn fixture(
    root: &Path,
) -> (
    Journal,
    PathBuf,
    PathBuf,
    PathBuf,
    PathBuf,
    Vec<u8>,
    Vec<u8>,
) {
    let operation = uuid::Uuid::new_v4().to_string();
    let staged = root.join(format!("{operation}.bak"));
    std::fs::write(&staged, b"preserved incomplete or unverified backup").unwrap();
    let journal:Journal=serde_json::from_value(json!({"version":1,"operation":operation,"connection_id":"fixture","job_id":"nightly","database":"ARGOSY_SITE","source":{"server":"DB02","port":1433},"sql_file":staged.display().to_string(),"read_file":staged.display().to_string(),"kind":"log","copy_only":false,"snapshot_time":1,"pbs_server":"pbs","backup_id":"db","output_file":null})).unwrap();
    let active = root.join("active.pending.json");
    let checkpoint = root.join("active.checkpoint.json");
    let archived = root
        .join("retained")
        .join(format!("{operation}.pending.json"));
    let bytes = crate::signed::serialize(&journal).unwrap();
    std::fs::write(&active, &bytes).unwrap();
    let chain = Checkpoint {
        job_id: "nightly".into(),
        full_uploaded: true,
        fork: "original-fork".into(),
        last_time: 123,
        pbs_server: Some("pbs".into()),
        backup_id: "db".into(),
        ..Default::default()
    };
    let chain_bytes = crate::signed::serialize(&chain).unwrap();
    std::fs::write(&checkpoint, &chain_bytes).unwrap();
    (
        journal,
        active,
        checkpoint,
        archived,
        staged,
        bytes,
        chain_bytes,
    )
}
#[test]
fn completed_active_or_unverifiable_sql_operations_cannot_be_retained() {
    assert!(may_retain(false, false));
    assert!(!may_retain(true, false));
    assert!(!may_retain(false, true));
    assert!(!may_retain(true, true));
    assert!(activity_flag(None).is_err());
    assert!(activity_flag(Some(-1)).is_err());
    assert!(!activity_flag(Some(0)).unwrap());
    assert!(activity_flag(Some(1)).unwrap());
}
#[test]
fn retaining_an_interrupted_operation_preserves_the_file_and_original_signed_records() {
    let dir = tempfile::tempdir().unwrap();
    let (j, active, checkpoint, archive, staged, bytes, chain_bytes) = fixture(dir.path());
    let before = std::fs::read(&staged).unwrap();
    assert_eq!(inspect_file(&j).unwrap()["state"], "present");
    retain_record(&active, &checkpoint, &archive, &bytes, &j).unwrap();
    assert!(!active.exists());
    assert_eq!(std::fs::read(&archive).unwrap(), bytes);
    assert_eq!(std::fs::read(&staged).unwrap(), before);
    let archived_checkpoint = archive.with_file_name(format!("{}.checkpoint.json", j.operation));
    assert_eq!(std::fs::read(archived_checkpoint).unwrap(), chain_bytes);
    let reset = load::<Checkpoint>(&checkpoint).unwrap().unwrap();
    assert!(!reset.full_uploaded);
    assert!(reset.recovery_full_required);
    assert_eq!(reset.last_time, 123);
    assert_eq!(reset.fork, "original-fork");
    let saved = load::<Journal>(&archive).unwrap().unwrap();
    assert_eq!(saved.operation, j.operation);
    assert_eq!(saved.database, j.database);
    let decision =
        load::<Value>(&archive.with_file_name(format!("{}.reconciliation.json", j.operation)))
            .unwrap()
            .unwrap();
    assert_eq!(decision["job_id"], "nightly");
    // Only the original active pointer was removed, so normal routing now takes
    // a new full rather than adding log backups to an uncertain chain.
    assert!(!reset.full_uploaded);
    assert!(reset.recovery_full_required);
}
#[test]
fn a_missing_staged_file_can_be_retained_without_creating_or_deleting_backup_data() {
    let dir = tempfile::tempdir().unwrap();
    let (j, active, checkpoint, archive, staged, bytes, _) = fixture(dir.path());
    std::fs::remove_file(&staged).unwrap();
    assert!(inspect_file(&j).unwrap()["state"]
        .as_str()
        .unwrap()
        .starts_with("missing"));
    retain_record(&active, &checkpoint, &archive, &bytes, &j).unwrap();
    assert!(!staged.exists());
    assert!(archive.exists());
    assert!(!active.exists());
}
#[test]
fn interrupted_archiving_is_retryable_after_the_checkpoint_was_reset() {
    let dir = tempfile::tempdir().unwrap();
    let (j, active, checkpoint, archive, staged, bytes, chain_bytes) = fixture(dir.path());
    retain_exact(&archive, &bytes).unwrap();
    retain_exact(
        &archive.with_file_name(format!("{}.checkpoint.json", j.operation)),
        &chain_bytes,
    )
    .unwrap();
    let mut interrupted = load::<Checkpoint>(&checkpoint).unwrap().unwrap();
    interrupted.full_uploaded = false;
    durable_write(
        &checkpoint,
        &crate::signed::serialize(&interrupted).unwrap(),
    )
    .unwrap();
    retain_record(&active, &checkpoint, &archive, &bytes, &j).unwrap();
    assert!(!active.exists());
    assert!(staged.exists());
    assert_eq!(std::fs::read(&archive).unwrap(), bytes);
    assert_eq!(
        std::fs::read(archive.with_file_name(format!("{}.checkpoint.json", j.operation))).unwrap(),
        chain_bytes
    );
}
#[test]
fn changed_active_records_and_archive_collisions_never_remove_pending_work() {
    let dir = tempfile::tempdir().unwrap();
    let (j, active, checkpoint, archive, staged, bytes, chain_bytes) = fixture(dir.path());
    retain_exact(&archive, b"different retained record").unwrap();
    assert!(retain_record(&active, &checkpoint, &archive, &bytes, &j).is_err());
    assert_eq!(std::fs::read(&active).unwrap(), bytes);
    assert_eq!(std::fs::read(&checkpoint).unwrap(), chain_bytes);
    assert!(staged.exists());
    std::fs::remove_file(&archive).unwrap();
    std::fs::write(&active, b"changed active record").unwrap();
    assert!(retain_record(&active, &checkpoint, &archive, &bytes, &j).is_err());
    assert_eq!(std::fs::read(&active).unwrap(), b"changed active record");
}
#[test]
fn an_unrelated_checkpoint_cannot_be_overwritten_during_recovery_retry() {
    let dir = tempfile::tempdir().unwrap();
    let (j, active, checkpoint, archive, staged, bytes, chain_bytes) = fixture(dir.path());
    retain_exact(&archive, &bytes).unwrap();
    retain_exact(
        &archive.with_file_name(format!("{}.checkpoint.json", j.operation)),
        &chain_bytes,
    )
    .unwrap();
    let mut changed = load::<Checkpoint>(&checkpoint).unwrap().unwrap();
    changed.last_time = 456;
    let changed_bytes = crate::signed::serialize(&changed).unwrap();
    std::fs::write(&checkpoint, &changed_bytes).unwrap();
    assert!(retain_record(&active, &checkpoint, &archive, &bytes, &j).is_err());
    assert_eq!(std::fs::read(&active).unwrap(), bytes);
    assert_eq!(std::fs::read(&checkpoint).unwrap(), changed_bytes);
    assert!(staged.exists());
}

#[tokio::test]
async fn replaying_an_archived_operation_never_changes_a_newer_active_operation() {
    let dir = tempfile::tempdir().unwrap();
    let (mut old, _, _, _, _, _, _) = fixture(dir.path());
    old.connection_id = uuid::Uuid::new_v4().to_string();
    let archived = root()
        .join("retained")
        .join(format!("{}.pending.json", old.operation));
    retain_exact(&archived, &crate::signed::serialize(&old).unwrap()).unwrap();
    let mut newer = old.clone();
    newer.operation = uuid::Uuid::new_v4().to_string();
    store(&newer).unwrap();
    let active = journal_path(&old.connection_id, &old.database);
    let before = std::fs::read(&active).unwrap();
    let checkpoint = checkpoint_path(&old.connection_id, &old.database);
    let chain = Checkpoint {
        full_uploaded: true,
        last_time: 999,
        ..Default::default()
    };
    let chain_bytes = crate::signed::serialize(&chain).unwrap();
    durable_write(&checkpoint, &chain_bytes).unwrap();
    let connection:SqlConnection=serde_json::from_value(json!({"id":old.connection_id,"name":"SQL","server":"DB02","port":1433,"auth":{"kind":"sql_login","username":"backup"},"failover_cluster":false})).unwrap();
    let result = reconcile_inner(&connection, None, &old.operation, Some("old-review"), true)
        .await
        .unwrap();
    assert!(matches!(result, Reply::Finished { success: true, .. }));
    assert_eq!(std::fs::read(&active).unwrap(), before);
    assert_eq!(std::fs::read(&checkpoint).unwrap(), chain_bytes);
    for path in [active, checkpoint, archived] {
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn full_recovery_requirement_survives_method_changes_until_a_full_commits() {
    let connection = uuid::Uuid::new_v4().to_string();
    let database = "ARGOSY_SITE";
    let path = checkpoint_path(&connection, database);
    assert!(!recovery_requires_full(&connection, database).unwrap());
    save(
        &path,
        &Checkpoint {
            recovery_full_required: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(recovery_requires_full(&connection, database).unwrap());
    // Merely reading or taking a failed backup never clears the durable flag.
    assert!(recovery_requires_full(&connection, database).unwrap());
    recovery_full_committed(&connection, database).unwrap();
    assert!(!recovery_requires_full(&connection, database).unwrap());
    assert!(!load::<Checkpoint>(&path).unwrap().unwrap().full_uploaded);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn completion_during_the_first_history_read_cannot_be_retained() {
    for evidence in [(true, false), (false, true)] {
        let (complete, active) = confirm_inactive(false, false, || async { Ok(evidence) })
            .await
            .unwrap();
        assert!(!may_retain(complete, active));
    }
    assert!(confirm_inactive(false, false, || async {
        anyhow::bail!("history unavailable")
    })
    .await
    .is_err());
    assert_eq!(
        confirm_inactive(false, false, || async { Ok((false, false)) })
            .await
            .unwrap(),
        (false, false)
    );
    for evidence in [(true, false), (false, true)] {
        assert_eq!(
            confirm_inactive(evidence.0, evidence.1, || async {
                panic!("already blocked")
            })
            .await
            .unwrap(),
            evidence
        );
    }
}
