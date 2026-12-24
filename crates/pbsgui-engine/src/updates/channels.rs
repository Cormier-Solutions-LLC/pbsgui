//! Release provenance is independent of semantic version ordering.
use super::{version, UpdateSettings};
use pbsgui_ipc::{CS_RELEASE_REPOSITORY, UPSTREAM_RELEASE_REPOSITORY};

fn cs_version(value: &str) -> Option<bool> {
    let value = version(value)?;
    Some(
        value.pre.as_str().split('.').any(|part| {
            part.eq_ignore_ascii_case("cs") || part.eq_ignore_ascii_case("cormier-core")
        }),
    )
}

pub(super) fn installed_repository(installed: &str) -> Option<&'static str> {
    Some(if cs_version(installed)? {
        CS_RELEASE_REPOSITORY
    } else {
        UPSTREAM_RELEASE_REPOSITORY
    })
}

pub(super) fn source_switch(repository: &str, installed: &str) -> bool {
    let known = repository.eq_ignore_ascii_case(UPSTREAM_RELEASE_REPOSITORY)
        || repository.eq_ignore_ascii_case(CS_RELEASE_REPOSITORY);
    known
        && installed_repository(installed)
            .is_some_and(|source| !source.eq_ignore_ascii_case(repository))
}

pub(super) fn tag_matches_repository(repository: &str, tag: &str) -> bool {
    if repository.eq_ignore_ascii_case(UPSTREAM_RELEASE_REPOSITORY) {
        cs_version(tag) == Some(false)
    } else if repository.eq_ignore_ascii_case(CS_RELEASE_REPOSITORY) {
        cs_version(tag) == Some(true)
    } else {
        version(tag).is_some()
    }
}

pub(super) fn candidate_allowed(settings: &UpdateSettings, installed: &str, tag: &str) -> bool {
    let (Some(installed_version), Some(candidate)) = (version(installed), version(tag)) else {
        return false;
    };
    tag_matches_repository(&settings.repository, tag)
        && (source_switch(&settings.repository, installed) || candidate > installed_version)
}

pub(super) fn original_online_asset(tag: &str) -> Option<String> {
    let value = version(tag)?;
    Some(format!(
        "pbsgui_{}.{}.{}_x64-setup-online.exe",
        value.major, value.minor, value.patch
    ))
}

pub(super) fn supports_automatic_install(repository: &str, asset: &str) -> bool {
    // Original desktop installers do not implement the verified extraction-only
    // transport. Never run one with that switch or replace a headless deployment.
    !(repository.eq_ignore_ascii_case(UPSTREAM_RELEASE_REPOSITORY) && asset.ends_with(".exe"))
}

#[cfg(test)]
mod tests {
    use super::super::{
        bind_source, choose_release, current, install_inner, package_path, Release, State,
    };
    use super::*;

    fn settings(repository: &str) -> UpdateSettings {
        UpdateSettings {
            repository: repository.into(),
            ..Default::default()
        }
    }

    #[test]
    fn original_source_is_the_default_and_cs_versions_stay_in_their_channel() {
        assert_eq!(
            UpdateSettings::default().repository,
            UPSTREAM_RELEASE_REPOSITORY
        );
        assert!(tag_matches_repository(
            CS_RELEASE_REPOSITORY,
            "v0.4.0-cs.rc.36"
        ));
        assert!(!tag_matches_repository(
            CS_RELEASE_REPOSITORY,
            "v0.4.0-rc.36"
        ));
        assert!(!tag_matches_repository(
            UPSTREAM_RELEASE_REPOSITORY,
            "v0.4.0-cs.rc.36"
        ));
    }

    #[test]
    fn switching_sources_can_offer_an_equal_or_lower_version() {
        assert!(candidate_allowed(
            &settings(CS_RELEASE_REPOSITORY),
            "0.4.0",
            "v0.4.0-cs.rc.36"
        ));
        assert!(candidate_allowed(
            &settings(UPSTREAM_RELEASE_REPOSITORY),
            "0.4.0-cs.rc.35",
            "v0.3.0-rc.8"
        ));
        assert!(!candidate_allowed(
            &settings(CS_RELEASE_REPOSITORY),
            "0.4.0-cs.rc.35",
            "v0.4.0-cs.rc.34"
        ));
        assert!(!candidate_allowed(
            &settings(UPSTREAM_RELEASE_REPOSITORY),
            "0.4.0",
            "v0.4.0"
        ));
        assert!(candidate_allowed(
            &settings(CS_RELEASE_REPOSITORY),
            "0.4.0-cs.rc.9",
            "v0.4.0-cs.rc.36"
        ));
    }

    #[test]
    fn original_names_are_discovered_without_claiming_extraction_support() {
        assert_eq!(
            original_online_asset("v0.4.0-rc.8").unwrap(),
            "pbsgui_0.4.0_x64-setup-online.exe"
        );
        assert!(!supports_automatic_install(
            UPSTREAM_RELEASE_REPOSITORY,
            "pbsgui_0.4.0_x64-setup-online.exe"
        ));
        assert!(supports_automatic_install(
            CS_RELEASE_REPOSITORY,
            "pbsgui_0.4.0-cs.rc.36_x64-setup-online.exe"
        ));
        assert!(supports_automatic_install(
            UPSTREAM_RELEASE_REPOSITORY,
            "pbsgui-windows-v0.4.0-windows-x64.zip"
        ));
    }

    #[test]
    fn original_installer_names_and_cs_names_are_selected_from_their_own_repository() {
        let upstream = serde_json::json!({"tag_name":"v0.4.0-rc.8","draft":false,"prerelease":true,"assets":[{"name":"pbsgui_0.4.0_x64-setup-online.exe","state":"uploaded","size":100,"digest":format!("sha256:{}","a".repeat(64))}]});
        let selected = choose_release(
            &serde_json::json!([upstream]),
            &settings(UPSTREAM_RELEASE_REPOSITORY),
            "0.4.0-cs.rc.35",
        )
        .unwrap();
        assert_eq!(selected.asset, "pbsgui_0.4.0_x64-setup-online.exe");
        assert!(package_path(UPSTREAM_RELEASE_REPOSITORY, &selected).is_ok());
        let cs_with_nonunique_name = serde_json::json!({"tag_name":"v0.4.0-cs.rc.36","draft":false,"prerelease":true,"assets":[{"name":"pbsgui_0.4.0_x64-setup-online.exe","state":"uploaded","size":100,"digest":format!("sha256:{}","a".repeat(64))}]});
        assert!(choose_release(
            &serde_json::json!([cs_with_nonunique_name]),
            &settings(CS_RELEASE_REPOSITORY),
            "0.4.0-cs.rc.35"
        )
        .is_none());
    }

    #[test]
    fn upstream_prefers_a_compatible_archive_over_a_desktop_installer() {
        let archive = "pbsgui-windows-v0.4.0-rc.8-windows-x64.zip";
        let release = serde_json::json!({"tag_name":"v0.4.0-rc.8","draft":false,"prerelease":true,"assets":[
            {"name":"pbsgui_0.4.0_x64-setup-online.exe","state":"uploaded","size":100,"digest":format!("sha256:{}","a".repeat(64))},
            {"name":archive,"state":"uploaded","size":100},
            {"name":format!("{archive}.sha256"),"state":"uploaded","size":100}
        ]});
        let selected = choose_release(
            &serde_json::json!([release]),
            &settings(UPSTREAM_RELEASE_REPOSITORY),
            "0.4.0-cs.rc.35",
        )
        .unwrap();
        assert_eq!(selected.asset, archive);
        assert!(supports_automatic_install(
            UPSTREAM_RELEASE_REPOSITORY,
            &selected.asset
        ));
    }

    #[test]
    fn identical_tags_and_names_in_different_repositories_have_separate_cache_paths() {
        let release = Release {
            tag: "v0.4.0".into(),
            prerelease: false,
            asset: "pbsgui_0.4.0_x64-setup-online.exe".into(),
            size: 100,
            digest: None,
        };
        let first = package_path("first-owner/pbsgui", &release).unwrap();
        let second = package_path("second-owner/pbsgui", &release).unwrap();
        assert_ne!(first, second);
        assert!(package_path("../pbsgui", &release).is_err());
    }

    #[test]
    fn legacy_unbound_downloads_are_discarded_without_losing_transient_mode() {
        let mut state = State {
            checked_at: 123,
            downloaded_sha256: Some("a".repeat(64)),
            transient: true,
            ..Default::default()
        };
        bind_source(&mut state, CS_RELEASE_REPOSITORY);
        assert_eq!(state.repository, CS_RELEASE_REPOSITORY);
        assert!(state.transient);
        assert!(state.available.is_none() && state.downloaded_sha256.is_none());
        assert_eq!(state.checked_at, 0);
    }

    #[tokio::test]
    async fn background_installation_refuses_a_cross_channel_switch_before_touching_the_installation(
    ) {
        let opposite = if installed_repository(current()) == Some(CS_RELEASE_REPOSITORY) {
            UPSTREAM_RELEASE_REPOSITORY
        } else {
            CS_RELEASE_REPOSITORY
        };
        let mut state = State::default();
        let error = install_inner(&settings(opposite), &mut state, None, false)
            .await
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("requires a manual installation request"),
            "{error}"
        );
        assert!(!state.installing);
    }
}
