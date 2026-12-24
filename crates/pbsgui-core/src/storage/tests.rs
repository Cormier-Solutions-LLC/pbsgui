use super::*;

#[test]
fn ciphertext_hides_data_is_randomized_and_is_bound_to_its_filename() {
    let key = pbs_client::random_key().unwrap();
    let private = br#"{"server":"database.example.invalid","password":"fixture-token"}"#;
    let first = encrypted(&key, "sql-connections.json", private).unwrap();
    let second = encrypted(&key, "sql-connections.json", private).unwrap();
    assert_ne!(first, second);
    assert!(!String::from_utf8_lossy(&first).contains("database.example.invalid"));
    assert!(!String::from_utf8_lossy(&first).contains("fixture-token"));
    assert_eq!(
        decrypted(&key, "sql-connections.json", &first).unwrap(),
        private
    );
    assert!(decrypted(&key, "pbs-servers.json", &first).is_err());
    assert!(decrypted(
        &pbs_client::random_key().unwrap(),
        "sql-connections.json",
        &first
    )
    .is_err());
    let mut damaged = first.clone();
    let end = damaged.len() - 1;
    damaged[end] ^= 1;
    assert!(decrypted(&key, "sql-connections.json", &damaged).is_err());
    assert!(decrypted(&key, "sql-connections.json", &first[..MAGIC.len() + 10]).is_err());
}

#[test]
fn operating_system_key_wrap_round_trips_without_using_credential_manager() {
    let key = pbs_client::random_key().unwrap();
    let wrapped = protect(&key).unwrap();
    assert_eq!(unprotect(&wrapped).unwrap(), key);
    #[cfg(windows)]
    {
        assert_ne!(wrapped, key);
        assert!(unprotect(b"not DPAPI").is_err());
    }
}

#[test]
fn configuration_inventory_excludes_payloads_logs_and_update_helper_reports() {
    let root = Path::new("config");
    for name in [
        "jobs.json",
        "users.json",
        "sql-connections.json",
        "web.json",
        "bootstrap-key.txt",
        "web-tls/installed-fixture-key.pem",
        "relay/relay-key.der",
    ] {
        assert!(managed_name(root, &root.join(name)).is_some(), "{name}");
    }
    for name in [
        MARKER,
        "web-host-runtime.json",
        "managed-service.json",
        "updates-state.json",
        "pending-sql/retained.pending.json",
        "job-logs/run.json",
        "SQL/backup.bak",
        "../outside.json",
    ] {
        assert!(managed_name(root, &root.join(name)).is_none(), "{name}");
    }
}

#[test]
#[cfg_attr(
    windows,
    ignore = "requires elevated Windows ACL fixture; run explicitly in Windows CI"
)]
fn migration_and_reinstall_reuse_the_same_key_and_never_write_plaintext_backups() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("application");
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("jobs.json");
    std::fs::write(&file, br#"{"private":"configuration"}"#).unwrap();
    initialize_at(&root).unwrap();
    let key = load_key(&root).unwrap();
    let first = std::fs::read(&file).unwrap();
    assert!(first.starts_with(MAGIC));
    assert_eq!(
        decrypted(&key, "jobs.json", &first).unwrap(),
        br#"{"private":"configuration"}"#
    );
    assert_eq!(read(&file).unwrap(), br#"{"private":"configuration"}"#);
    let updated = seal_for_path(&file, br#"{"private":"changed"}"#).unwrap();
    atomic_raw(&file, &updated).unwrap();
    assert_eq!(read(&file).unwrap(), br#"{"private":"changed"}"#);
    atomic_raw(&file, &first).unwrap();
    initialize_at(&root).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), first);
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 2);
    // A crash before writing the marker can leave a mixture of encrypted/legacy files.
    std::fs::remove_file(root.join(MARKER)).unwrap();
    std::fs::write(root.join("metrics.json"), br#"{"enabled":false}"#).unwrap();
    initialize_at(&root).unwrap();
    assert_eq!(load_key(&root).unwrap(), key);
    assert_eq!(std::fs::read(&file).unwrap(), first);
    assert!(std::fs::read(root.join("metrics.json"))
        .unwrap()
        .starts_with(MAGIC));
    // Simulate removing settings/application files. The sibling key directory is retained.
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(root.join("metrics.json")).unwrap();
    std::fs::remove_file(root.join(MARKER)).unwrap();
    initialize_at(&root).unwrap();
    assert_eq!(load_key(&root).unwrap(), key);
}

#[test]
#[cfg_attr(
    windows,
    ignore = "requires elevated Windows ACL fixture; run explicitly in Windows CI"
)]
fn lost_key_cannot_be_silently_regenerated_and_password_backup_recovers_exact_key() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("application");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("jobs.json"), br#"{"private":"configuration"}"#).unwrap();
    initialize_at(&root).unwrap();
    let key = load_key(&root).unwrap();
    let password = crate::accounts::random_secret();
    let backup = export_key(&root, &password).unwrap();
    assert!(!backup.contains(&STANDARD.encode(key)));
    let original = std::fs::read(root.join("jobs.json")).unwrap();
    std::fs::remove_file(key_path(&root).unwrap()).unwrap();
    assert!(initialize_at(&root).is_err());
    assert!(!key_path(&root).unwrap().exists());
    assert!(restore_key(&root, &backup, &crate::accounts::random_secret()).is_err());
    assert!(!key_path(&root).unwrap().exists());
    assert_eq!(std::fs::read(root.join("jobs.json")).unwrap(), original);
    assert_eq!(restore_key(&root, &backup, &password).unwrap(), id(&key));
    initialize_at(&root).unwrap();
    assert_eq!(load_key(&root).unwrap(), key);
    let other = temp.path().join("other-machine");
    std::fs::create_dir_all(&other).unwrap();
    restore_key(&other, &backup, &password).unwrap();
    initialize_at(&other).unwrap();
    assert_eq!(load_key(&other).unwrap(), key);
}

#[test]
#[cfg_attr(
    windows,
    ignore = "requires elevated Windows ACL fixture; run explicitly in Windows CI"
)]
fn wrong_key_and_plaintext_downgrade_leave_installed_files_and_key_unchanged() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("application");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("jobs.json"), br#"{"private":"configuration"}"#).unwrap();
    initialize_at(&root).unwrap();
    let other = temp.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    initialize_at(&other).unwrap();
    let password = crate::accounts::random_secret();
    let wrong = export_key(&other, &password).unwrap();
    let before = std::fs::read(key_path(&root).unwrap()).unwrap();
    assert!(restore_key(&root, &wrong, &password).is_err());
    assert_eq!(std::fs::read(key_path(&root).unwrap()).unwrap(), before);
    let file = root.join("jobs.json");
    std::fs::write(&file, b"replacement plaintext").unwrap();
    assert!(initialize_at(&root).is_err());
    assert_eq!(std::fs::read(file).unwrap(), b"replacement plaintext");
    assert_eq!(std::fs::read(key_path(&root).unwrap()).unwrap(), before);
}

#[test]
#[cfg_attr(
    windows,
    ignore = "requires elevated Windows ACL fixture; run explicitly in Windows CI"
)]
fn concurrent_initialization_retains_one_identity_and_active_readers_block_key_import() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("application");
    std::fs::create_dir_all(&root).unwrap();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let root = &root;
            scope.spawn(move || initialize_at(root).unwrap());
        }
    });
    let password = crate::accounts::random_secret();
    let backup = export_key(&root, &password).unwrap();
    let reader = usage_file(&root).unwrap();
    reader.lock_shared().unwrap();
    assert!(restore_key(&root, &backup, &password).is_err());
    drop(reader);
    restore_key(&root, &backup, &password).unwrap();
}

#[test]
#[cfg_attr(
    windows,
    ignore = "requires elevated Windows ACL fixture; run explicitly in CI"
)]
fn bootstrap_and_account_updates_remain_encrypted_and_allow_local_login() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("application");
    std::fs::create_dir_all(&root).unwrap();
    initialize_at(&root).unwrap();
    let accounts = crate::accounts::Store::at(root.join("users.json"));
    let bootstrap = accounts.setup_key().unwrap();
    assert!(std::fs::read(root.join("bootstrap-key.txt"))
        .unwrap()
        .starts_with(MAGIC));
    assert!(
        !String::from_utf8_lossy(&std::fs::read(root.join("bootstrap-key.txt")).unwrap())
            .contains(&bootstrap)
    );
    let password = crate::accounts::random_secret();
    accounts.bootstrap(&bootstrap, "admin", &password).unwrap();
    assert!(std::fs::read(root.join("users.json"))
        .unwrap()
        .starts_with(MAGIC));
    assert_eq!(
        accounts.verify("admin", &password).unwrap().role,
        crate::accounts::Role::Admin
    );
    assert!(accounts
        .verify("admin", &crate::accounts::random_secret())
        .is_err());
}
