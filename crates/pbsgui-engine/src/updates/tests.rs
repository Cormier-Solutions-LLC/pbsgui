use super::*;

#[test]
fn helper_completion_releases_an_installation_loaded_after_service_restart() {
    let dir = tempfile::tempdir().unwrap();
    let result = dir.path().join("result-test.json");
    std::fs::write(
        dir.path().join("install-manifest.json"),
        serde_json::to_vec(&json!({"result_path":result})).unwrap(),
    )
    .unwrap();
    let mut state = State {
        installing: true,
        downloaded_sha256: Some("downloaded".into()),
        ..State::default()
    };

    assert!(!reconcile_helper_result(&mut state, dir.path()).unwrap());
    assert!(state.installing);
    std::fs::write(&result, br#"{"success":true,"message":"Updated"}"#).unwrap();
    assert!(reconcile_helper_result(&mut state, dir.path()).unwrap());
    assert!(!state.installing);
    assert_eq!(state.message, "Updated");
    assert!(state.downloaded_sha256.is_none());

    state.installing = true;
    state.last_install_slot = Some("maintenance window".into());
    std::fs::write(
        &result,
        br#"{"success":false,"deferred":true,"message":"Deferred"}"#,
    )
    .unwrap();
    assert!(reconcile_helper_result(&mut state, dir.path()).unwrap());
    assert!(!state.installing);
    assert!(state.last_install_slot.is_none());
    assert_eq!(state.message, "Deferred");
}

#[tokio::test]
#[ignore = "Read-only live GitHub release download into the isolated test configuration directory"]
async fn live_github_download_verifies_the_canonical_repository_package() {
    crate::config::ensure_dirs().unwrap();
    let mut state = State::default();
    let settings = UpdateSettings::default();
    check_inner(&settings, &mut state).await.unwrap();
    let release = state
        .available
        .as_ref()
        .expect("A completed published release must be available")
        .clone();
    download_inner(&settings, &mut state).await.unwrap();
    assert_eq!(
        file_hash(&package_path(&release).unwrap()).unwrap(),
        state.downloaded_sha256.unwrap()
    );
    assert!(!state.installing);
}
fn at(value: &str) -> i64 {
    value.parse::<Timestamp>().unwrap().as_second()
}
#[test]
fn weekly_windows_include_selected_days_and_expire_without_late_installation() {
    let mut settings = UpdateSettings {
        schedule: UpdateSchedule::Weekly {
            days: vec![1, 3],
            hour: 3,
            minute: 0,
        },
        ..Default::default()
    };
    let zone = TimeZone::get("America/Chicago").unwrap();
    assert!(install_slot_in(&settings, at("2026-12-21T09:00:00Z"), &zone).is_some());
    assert!(install_slot_in(&settings, at("2026-12-22T09:00:00Z"), &zone).is_none());
    assert!(install_slot_in(&settings, at("2026-12-21T08:59:59Z"), &zone).is_none());
    assert!(install_slot_in(&settings, at("2026-12-21T11:00:00Z"), &zone).is_none());
    settings.schedule = UpdateSchedule::Weekly {
        days: vec![1],
        hour: 23,
        minute: 30,
    };
    assert!(install_slot_in(&settings, at("2026-12-22T06:00:00Z"), &zone).is_some());
}
#[test]
fn monthly_dates_and_first_or_last_weekdays_handle_short_months() {
    let zone = TimeZone::UTC;
    let mut settings = UpdateSettings {
        schedule: UpdateSchedule::Monthly {
            day: 1,
            hour: 3,
            minute: 0,
        },
        ..Default::default()
    };
    assert!(install_slot_in(&settings, at("2027-02-01T03:00:00Z"), &zone).is_some());
    settings.schedule = UpdateSchedule::MonthlyWeekday {
        week: 1,
        weekday: 1,
        hour: 3,
        minute: 0,
    };
    assert!(install_slot_in(&settings, at("2027-03-01T03:00:00Z"), &zone).is_some());
    assert!(install_slot_in(&settings, at("2027-03-08T03:00:00Z"), &zone).is_none());
    settings.schedule = UpdateSchedule::MonthlyWeekday {
        week: -1,
        weekday: 1,
        hour: 3,
        minute: 0,
    };
    assert!(install_slot_in(&settings, at("2027-03-29T03:00:00Z"), &zone).is_some());
    assert!(install_slot_in(&settings, at("2027-03-22T03:00:00Z"), &zone).is_none());
    settings.schedule = UpdateSchedule::Monthly {
        day: 31,
        hour: 3,
        minute: 0,
    };
    assert!(install_slot_in(&settings, at("2027-02-28T03:00:00Z"), &zone).is_some());
}
#[test]
fn daylight_saving_windows_have_one_slot_per_local_date() {
    let settings = UpdateSettings {
        schedule: UpdateSchedule::Daily {
            hour: 1,
            minute: 30,
        },
        install_window_minutes: 180,
        ..Default::default()
    };
    let zone = TimeZone::get("America/Chicago").unwrap();
    assert!(install_slot_in(&settings, at("2027-11-07T06:30:00Z"), &zone).is_some());
    assert_eq!(
        install_slot_in(&settings, at("2027-11-07T06:30:00Z"), &zone),
        install_slot_in(&settings, at("2027-11-07T07:30:00Z"), &zone)
    );
}
fn release(tag: &str, prerelease: bool, complete: bool) -> Value {
    let asset = format!("pbsgui-windows-{tag}-windows-x64.zip");
    let mut assets = vec![json!({"name":asset,"state":"uploaded","size":100})];
    if complete {
        assets.push(json!({"name":format!("{asset}.sha256"),"state":"uploaded","size":100}));
    }
    json!({"tag_name":tag,"draft":false,"prerelease":prerelease,"assets":assets})
}
#[test]
fn installer_only_releases_require_a_valid_github_digest_and_support_legacy_archives() {
    let tag = "v0.4.0-cs.rc.34";
    let mut metadata = release(tag, true, true);
    let installer = json!({"name":online_asset(tag),"state":"uploaded","size":123,"digest":format!("sha256:{}", "a".repeat(64))});
    metadata["assets"]
        .as_array_mut()
        .unwrap()
        .push(installer.clone());
    let settings = UpdateSettings {
        repository: EXPERIMENTAL_UPDATE_REPOSITORY.into(),
        ..Default::default()
    };
    let selected = choose_release(&json!([metadata.clone()]), &settings, "0.4.0-cs.rc.31").unwrap();
    assert_eq!(selected.asset, "pbsgui_0.4.0-cs.rc.34_x64-setup-online.exe");
    assert!(package_path(&selected).is_ok());
    metadata["assets"] = json!([installer]);
    let selected = choose_release(&json!([metadata.clone()]), &settings, "0.4.0-cs.rc.31").unwrap();
    assert_eq!(selected.asset, online_asset(tag));
    assert!(package_path(&selected).is_ok());
    for bad in [
        "",
        "sha256:bad",
        "sha256:../../payload",
        "sha512:unsupported",
    ] {
        metadata["assets"][0]["digest"] = json!(bad);
        assert!(choose_release(&json!([metadata.clone()]), &settings, "0.4.0-cs.rc.31").is_none());
    }
    let legacy = choose_release(
        &json!([release(tag, true, true)]),
        &settings,
        "0.4.0-cs.rc.31",
    )
    .unwrap();
    assert!(legacy.asset.ends_with(".zip"));
    assert!(package_path(&legacy).is_ok());
    let invalid = Release {
        asset: "other.exe".into(),
        ..selected
    };
    assert!(package_path(&invalid).is_err());
}
#[test]
fn installer_selection_tracks_the_release_version_and_ignores_service_installers() {
    for number in [34, 35] {
        let tag = format!("v0.4.0-cs.rc.{number}");
        let metadata = json!({"tag_name":tag,"draft":false,"prerelease":true,"assets":[
            {"name":format!("pbsgui-service_0.4.0-cs.rc.{number}_x64-setup.exe"),"state":"uploaded","size":100,"digest":format!("sha256:{}", "a".repeat(64))},
            {"name":format!("pbsgui_0.4.0-cs.rc.{number}_x64-setup-online.exe"),"state":"uploaded","size":123,"digest":format!("sha256:{}", "b".repeat(64))}
        ]});
        let chosen = choose_release(
            &json!([metadata]),
            &UpdateSettings::default(),
            "0.4.0-cs.rc.33",
        )
        .unwrap();
        assert_eq!(chosen.tag, tag);
        assert_eq!(
            chosen.asset,
            format!("pbsgui_0.4.0-cs.rc.{number}_x64-setup-online.exe")
        );
    }
}
#[test]
fn changing_selected_asset_or_digest_invalidates_cached_download_even_for_the_same_tag() {
    let legacy = Release {
        tag: "v0.4.0-cs.rc.34".into(),
        prerelease: true,
        asset: "pbsgui-windows-v0.4.0-cs.rc.34-windows-x64.zip".into(),
        size: 100,
        digest: None,
    };
    let mut state = State {
        available: Some(legacy.clone()),
        downloaded_sha256: Some("a".repeat(64)),
        ..Default::default()
    };
    let installer = Release {
        asset: online_asset(&legacy.tag),
        digest: Some(format!("sha256:{}", "b".repeat(64))),
        ..legacy
    };
    select_available(&mut state, Some(installer.clone()));
    assert!(state.downloaded_sha256.is_none());
    state.downloaded_sha256 = Some("b".repeat(64));
    select_available(&mut state, Some(installer.clone()));
    assert!(state.downloaded_sha256.is_some());
    select_available(
        &mut state,
        Some(Release {
            digest: Some(format!("sha256:{}", "c".repeat(64))),
            ..installer
        }),
    );
    assert!(state.downloaded_sha256.is_none());
}
#[test]
fn discovery_uses_numeric_versions_and_only_completed_assets_in_the_selected_channel() {
    let settings = UpdateSettings::default();
    let releases = json!([
        release("v0.4.0-cs.rc.9", true, true),
        release("v0.4.0-cs.rc.20", true, false),
        release("v0.4.0-cs.rc.19", true, true)
    ]);
    assert_eq!(
        choose_release(&releases, &settings, "0.4.0-cs.rc.18 (build)")
            .unwrap()
            .tag,
        "v0.4.0-cs.rc.19"
    );
    assert!(choose_release(
        &releases,
        &UpdateSettings {
            include_prereleases: false,
            ..settings
        },
        "0.4.0-cs.rc.18"
    )
    .is_none());
    assert!(choose_release(&releases, &UpdateSettings::default(), "0.4.0").is_none());
    assert!(choose_release(&releases, &UpdateSettings::default(), "unknown").is_none());
}
#[test]
fn checksum_is_bound_to_the_exact_asset_and_invalid_settings_are_rejected() {
    assert!(checksum(
        format!("{}  expected.zip", "a".repeat(64)).as_bytes(),
        "expected.zip"
    )
    .is_ok());
    assert!(checksum(
        format!("{}  other.zip", "a".repeat(64)).as_bytes(),
        "expected.zip"
    )
    .is_err());
    assert!(checksum(b"bad  expected.zip", "expected.zip").is_err());
    assert!(validate(&UpdateSettings {
        auto_install: true,
        ..Default::default()
    })
    .is_err());
    assert!(validate(&UpdateSettings {
        schedule: UpdateSchedule::Weekly {
            days: vec![],
            hour: 3,
            minute: 0
        },
        ..Default::default()
    })
    .is_err());
    assert!(validate(&UpdateSettings {
        auto_install: true,
        auto_download: true,
        ..Default::default()
    })
    .is_ok());
}

#[test]
fn repository_sources_are_normalized_and_changes_discard_cached_install_selections() {
    assert_eq!(
        repository("https://github.com/Cormier-Solutions-LLC/pbsgui.git/").unwrap(),
        "Cormier-Solutions-LLC/pbsgui"
    );
    for bad in [
        "https://example.com/a/b",
        "a/b/extra",
        "a/..",
        "a/b?token=secret",
        "a/b#fragment",
        "",
    ] {
        assert!(repository(bad).is_err(), "{bad}");
    }
    let mut state = State {
        checked_at: 123,
        downloaded_sha256: Some("old package".into()),
        ..State::default()
    };
    bind_source(&mut state, "Cormier-Solutions-LLC/pbsgui");
    assert_eq!(state.checked_at, 123);
    bind_source(&mut state, "another-owner/pbsgui");
    assert_eq!(state.checked_at, 0);
    assert!(state.available.is_none() && state.downloaded_sha256.is_none());
}

#[test]
fn first_install_checks_automatically_without_downloading_or_installing() {
    let settings: UpdateSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(settings.repository, DEFAULT_UPDATE_REPOSITORY);
    assert!(settings.enabled);
    assert!(!settings.auto_download && !settings.auto_install && !settings.auto_install_when_idle);
    assert!(settings.update_relay_agents_asap);
    assert!(validate(&UpdateSettings {
        auto_install_when_idle: true,
        ..settings
    })
    .is_err());
}

#[test]
fn update_source_defaults_to_upstream_and_preserves_the_installed_selection() {
    assert_eq!(
        resolve_settings(None, || None).unwrap().repository,
        DEFAULT_UPDATE_REPOSITORY
    );
    for state in [
        State {
            repository: EXPERIMENTAL_UPDATE_REPOSITORY.into(),
            ..State::default()
        },
        State {
            checked_at: 123,
            ..State::default()
        },
    ] {
        assert_eq!(
            resolve_settings(Some(json!({"enabled":false})), || Some(state))
                .unwrap()
                .repository,
            EXPERIMENTAL_UPDATE_REPOSITORY
        );
    }
    for source in [
        DEFAULT_UPDATE_REPOSITORY,
        EXPERIMENTAL_UPDATE_REPOSITORY,
        "someone/pbsgui",
    ] {
        let settings = resolve_settings(Some(json!({"repository":source,"enabled":false})), || {
            panic!("An explicit source takes priority")
        })
        .unwrap();
        assert_eq!(settings.repository, source);
        assert!(!settings.enabled);
    }
}

#[test]
fn switching_sources_selects_the_exact_tag_even_when_versions_are_older_or_equal() {
    let mut settings = UpdateSettings::default();
    let tag = "v0.3.0-rc.8";
    let listing = json!([{
        "tag_name":tag,"prerelease":true,"draft":false,
        "assets":[{"name":"pbsgui_0.3.0_x64-setup-online.exe","state":"uploaded","size":123,"digest":format!("sha256:{}", "b".repeat(64))}]
    }]);
    assert!(choose_release(&listing, &settings, "0.4.0-cs.rc.46").is_none());
    assert!(choose_release(&listing, &settings, tag).is_none());
    let chosen = select_source_release(&listing, tag, &settings).unwrap();
    assert!(needs_manual_installer(&settings.repository, &chosen));
    assert!(package_path(&chosen).is_ok());
    assert!(select_source_release(&listing, "v0.3.0-rc.7", &settings).is_none());
    settings.include_prereleases = false;
    assert!(select_source_release(&listing, tag, &settings).is_none());
    settings.include_prereleases = true;
    settings.repository = EXPERIMENTAL_UPDATE_REPOSITORY.into();
    assert!(select_source_release(&listing, tag, &settings).is_none());
}
#[tokio::test]
async fn idle_installation_defers_until_active_work_has_released_the_engine() {
    let _running_job = ACTIVITY.read().await;
    let settings = UpdateSettings {
        auto_install: true,
        auto_download: true,
        auto_install_when_idle: true,
        ..Default::default()
    };
    let error = install_inner(&settings, &mut State::default(), None)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("operations are active"));
    jobs_completed();
    tokio::time::timeout(Duration::from_millis(100), JOBS_COMPLETED.notified())
        .await
        .unwrap();
}

#[test]
fn pending_sql_recovery_is_informational_and_idle_updates_are_allowed() {
    let pending = vec![
        json!({"database":"ARGOSY_SITE","job_id":"nightly","operation":"pending-one","completed":false,"uploaded":false}),
        json!({"database":"ASPState","job_id":"nightly","operation":"pending-two","completed":true,"uploaded":false}),
    ];
    assert!(describe_blockers(&[], false).is_empty());
    let notes = describe_pending_recovery(&pending);
    assert_eq!(notes.len(), 2);
    assert!(
        notes[0].contains("ARGOSY_SITE")
            && notes[0].contains("pending-one")
            && notes[0].contains("completion verification")
    );
    assert!(notes[1].contains("upload/confirmation"));
    assert!(notes
        .iter()
        .all(|note| note.contains("preserved across updates") && note.contains("resume the job")));
    let active = pbsgui_ipc::RunningJob {
        name: None,
        timing: None,
        phase: None,
        job_id: "nightly".into(),
        run_id: "running-one".into(),
        started: 1,
        fraction: 0.5,
        message: "uploading".into(),
    };
    let blockers = describe_blockers(&[active], true);
    assert_eq!(blockers.len(), 2);
    assert!(blockers[0].contains("nightly") && blockers[1].contains("restore"));
}

#[test]
fn a_cancellable_or_pausing_job_still_blocks_installation() {
    for message in [
        "Cancellation remains available",
        "Pause requested: completing current database",
        "Uploading before pause",
    ] {
        let run = pbsgui_ipc::RunningJob {
            name: None,
            job_id: "nightly".into(),
            run_id: "active".into(),
            started: 1,
            fraction: 0.5,
            message: message.into(),
            timing: None,
            phase: None,
        };
        assert!(!describe_blockers(&[run], false).is_empty());
    }
    assert!(describe_blockers(&[], false).is_empty());
}
