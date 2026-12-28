//! Round-trip the IPC transport over a real local socket on the test machine.

use std::time::Duration;

use pbsgui_ipc::transport::{self, Responder};
use pbsgui_ipc::{Job, JobDestination, JobSource, Reply, Request, Schedule};

async fn demo_handler(request: Request, mut responder: Responder) {
    match request {
        Request::GetJobHistory { .. }
        | Request::GetJobRunLog { .. }
        | Request::AuthStatus
        | Request::GetUpdates
        | Request::SaveUpdateSettings { .. }
        | Request::GetProxySettings
        | Request::SaveProxySettings { .. }
        | Request::ListUpdateReleases { .. }
        | Request::GetConfigurationSchedule
        | Request::SaveConfigurationSchedule { .. }
        | Request::GetIntegrations
        | Request::SaveIntegration { .. }
        | Request::SetIntegrationEnabled { .. }
        | Request::DiscoverIntegration { .. }
        | Request::TestIntegration { .. }
        | Request::SetProxmoxAccess { .. }
        | Request::WebHostSettings { .. }
        | Request::GetCliComponent
        | Request::PrepareCliComponent
        | Request::InstallCliComponent
        | Request::DownloadAndInstallUpdate
        | Request::GetEngineControl
        | Request::RestartEngine { .. }
        | Request::CheckUpdates
        | Request::DownloadUpdate
        | Request::InstallUpdate
        | Request::GetTlsSettings
        | Request::GetSqlBackupSettings
        | Request::SaveSqlBackupSettings { .. }
        | Request::SaveTlsSettings { .. }
        | Request::AuthEmailStart { .. }
        | Request::AuthEmailFinish { .. }
        | Request::AuthProvider
        | Request::AuthOpenIdStart { .. }
        | Request::AuthOpenIdFinish { .. }
        | Request::AuthProxmox { .. }
        | Request::GetProxmoxAuth
        | Request::PreviewProxmoxCertificate { .. }
        | Request::TrustProxmoxCertificate { .. }
        | Request::JoinProxmox { .. }
        | Request::SetProxmoxRole { .. }
        | Request::AuthUnlock { .. }
        | Request::AuthLogin { .. }
        | Request::AuthBootstrap { .. }
        | Request::Authenticated { .. }
        | Request::AuthWhoami
        | Request::AuthLogout
        | Request::ListUsers
        | Request::SaveUser { .. }
        | Request::DeleteUser { .. }
        | Request::ChangePassword { .. }
        | Request::SqlProvisionPreview { .. }
        | Request::SqlProvisionApply { .. }
        | Request::RepairSqlMetadata { .. }
        | Request::ReconcileSqlPending { .. }
        | Request::ResetJobBackups { .. }
        | Request::GetReports { .. }
        | Request::GetStorageReport
        | Request::GetComponentVersions
        | Request::GetJobPauses
        | Request::PauseJob { .. }
        | Request::ResumeJob { .. }
        | Request::SqlRestoreWizard { .. }
        | Request::RunSqlRestoreWizard { .. }
        | Request::ListTasks { .. }
        | Request::GetLogging
        | Request::SaveLogging { .. }
        | Request::TestSyslog { .. }
        | Request::CleanupLogs { .. }
        | Request::CheckSqlBackup { .. }
        | Request::VerifySqlSetup { .. }
        | Request::BrowsePbsSnapshots { .. }
        | Request::BrowsePbsSnapshotFiles { .. }
        | Request::RestorePbsSnapshot { .. }
        | Request::ListStagingCleanup
        | Request::DeleteStagingItem { .. }
        | Request::ListSqlPending
        | Request::BackupConfiguration { .. }
        | Request::InspectConfigurationBackup { .. }
        | Request::RestoreConfiguration { .. }
        | Request::SaveConfigurationJob { .. } => {
            responder.send(&Reply::Error{message:"Transport-only fixture: authentication, native SQL and configuration use engine-boundary tests".into()}).await.unwrap();
        }
        Request::Ping => {
            let _ = responder.send(&Reply::Pong).await;
        }
        Request::ListJobs => {
            let _ = responder.send(&Reply::Jobs { jobs: vec![] }).await;
        }
        Request::SaveJob { job } => {
            let _ = responder.send(&Reply::Saved { id: job.id }).await;
        }
        Request::DeleteJob { .. } => {
            let _ = responder.send(&Reply::Deleted).await;
        }
        Request::RunJob { id } => {
            let _ = responder
                .send(&Reply::Accepted {
                    job_id: id,
                    run_id: None,
                    started: None,
                })
                .await;
            let _ = responder
                .send(&Reply::Progress {
                    fraction: 0.5,
                    message: "halfway".into(),
                })
                .await;
            let _ = responder
                .send(&Reply::Finished {
                    success: true,
                    message: "done".into(),
                })
                .await;
        }
        Request::CancelJob { .. } | Request::CancelJobWithOptions { .. } => {
            let _ = responder
                .send(&Reply::Finished {
                    success: false,
                    message: "no run in progress".into(),
                })
                .await;
        }
        Request::ListRunning => {
            let _ = responder.send(&Reply::Running { jobs: vec![] }).await;
        }
        Request::ListSnapshots { .. } => {
            let _ = responder
                .send(&Reply::Snapshots { snapshots: vec![] })
                .await;
        }
        Request::ListFiles { .. } => {
            let _ = responder.send(&Reply::Files { files: vec![] }).await;
        }
        Request::Restore { .. } => {
            let _ = responder
                .send(&Reply::Finished {
                    success: true,
                    message: "restored".into(),
                })
                .await;
        }
        Request::DiscoverSql { .. } => {
            let _ = responder
                .send(&Reply::SqlInstances { instances: vec![] })
                .await;
        }
        Request::ProbeSql { .. } => {
            let _ = responder
                .send(&Reply::Error {
                    message: "probe not supported in loopback test".into(),
                })
                .await;
        }
        Request::CheckSql { .. } => {
            let _ = responder.send(&Reply::SqlChecks { checks: vec![] }).await;
        }
        Request::ListSqlSnapshots { .. } => {
            let _ = responder
                .send(&Reply::Snapshots { snapshots: vec![] })
                .await;
        }
        Request::PreviewSqlCertificate { .. }
        | Request::PreviewPbsCertificate { .. }
        | Request::ParsePbsRepository { .. }
        | Request::BrowsePbs { .. } => {
            let _ = responder
                .send(&Reply::Error {
                    message: "certificate/discovery requests use the engine integration fixture"
                        .into(),
                })
                .await;
        }
        Request::GetSqlRestoreWindow { .. } => {
            let _ = responder
                .send(&Reply::SqlRestoreWindow {
                    window: pbsgui_ipc::SqlRestoreWindow {
                        full_points: vec![],
                        pit_earliest: None,
                        pit_latest: None,
                        log_count: 0,
                        log_total_size: None,
                    },
                })
                .await;
        }
        Request::RestoreSql { .. } => {
            let _ = responder
                .send(&Reply::Finished {
                    success: true,
                    message: "restored".into(),
                })
                .await;
        }
        Request::RestoreSqlToFile { .. } => {
            let _ = responder
                .send(&Reply::Finished {
                    success: true,
                    message: "saved".into(),
                })
                .await;
        }
        Request::ListSqlConnections => {
            let _ = responder
                .send(&Reply::SqlConnections {
                    connections: vec![],
                })
                .await;
        }
        Request::SaveSqlConnection { connection, .. } => {
            let _ = responder.send(&Reply::Saved { id: connection.id }).await;
        }
        Request::DeleteSqlConnection { .. } => {
            let _ = responder.send(&Reply::Deleted).await;
        }
        Request::ListPbsServers => {
            let _ = responder.send(&Reply::PbsServers { servers: vec![] }).await;
        }
        Request::SavePbsServer { server, .. } => {
            let _ = responder.send(&Reply::Saved { id: server.id }).await;
        }
        Request::DeletePbsServer { .. } => {
            let _ = responder.send(&Reply::Deleted).await;
        }
        Request::TestPbsServer { .. } => {
            let _ = responder
                .send(&Reply::Finished {
                    success: true,
                    message: "ok".into(),
                })
                .await;
        }
        Request::GenerateEncryptionKey { .. }
        | Request::ImportEncryptionKey { .. }
        | Request::GetEncryptionKey { .. }
        | Request::ClearEncryptionKey { .. } => {
            let _ = responder.send(&Reply::EncryptionKey { info: None }).await;
        }
        Request::GetNotifications => {
            let _ = responder
                .send(&Reply::Notifications {
                    settings: sample_notifications(),
                    has_smtp_password: false,
                    has_webhook_url: false,
                })
                .await;
        }
        Request::SaveNotifications { .. } => {
            let _ = responder
                .send(&Reply::Saved {
                    id: "notify".into(),
                })
                .await;
        }
        Request::TestNotification { .. } => {
            let _ = responder
                .send(&Reply::Finished {
                    success: true,
                    message: "test sent".into(),
                })
                .await;
        }
        Request::GetMetrics => {
            let _ = responder
                .send(&Reply::Metrics {
                    settings: pbsgui_ipc::MetricsSettings {
                        mode: pbsgui_ipc::MetricsMode::Off,
                        port: 9654,
                        bind: "127.0.0.1".into(),
                        textfile_dir: String::new(),
                    },
                })
                .await;
        }
        Request::SaveMetrics { settings } => {
            let _ = responder.send(&Reply::Metrics { settings }).await;
        }
        Request::ListRelayAgents => {
            let _ = responder.send(&Reply::RelayAgents { agents: vec![] }).await;
        }
        Request::PreviewRemoteService { .. }
        | Request::InstallRemoteService { .. }
        | Request::InstallRemoteServiceUpgrades { .. }
        | Request::GetRemoteServiceInstall { .. }
        | Request::UpdateRelayAgent { .. }
        | Request::GetBackupServiceSetup
        | Request::EnrollBackupService { .. }
        | Request::RemoveBackupService { .. }
        | Request::GetBackupServiceConfig { .. }
        | Request::ConfigureBackupService { .. } => {
            let _ = responder
                .send(&Reply::BackupServiceManagement {
                    view: serde_json::json!({}),
                })
                .await;
        }
    }
}

fn sample_notifications() -> pbsgui_ipc::NotificationSettings {
    use pbsgui_ipc::{EmailSecurity, EmailSettings, NotificationSettings, WebhookSettings};
    NotificationSettings {
        on_success: false,
        on_warning: None,
        on_failure: true,
        on_stall: true,
        email: EmailSettings {
            enabled: false,
            host: String::new(),
            port: 587,
            security: EmailSecurity::Starttls,
            username: String::new(),
            from: String::new(),
            to: vec![],
        },
        webhook: WebhookSettings { enabled: false },
    }
}

#[test]
fn legacy_sql_connections_keep_staging_and_explicit_vdi_can_enable_fallback() {
    let legacy =
        serde_json::json!({"id":"sql","name":"SQL","server":"DB01","auth":{"kind":"integrated"}});
    let connection: pbsgui_ipc::SqlConnection = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(
        connection.backup_method,
        pbsgui_ipc::SqlBackupMethod::Staging
    );
    assert!(!connection.fallback_to_staging);
    let serialized = serde_json::to_value(connection).unwrap();
    assert!(serialized.get("backup_method").is_none());
    assert!(serialized.get("fallback_to_staging").is_none());
    let mut explicit = legacy;
    explicit["backup_method"] = serde_json::json!("vdi");
    explicit["fallback_to_staging"] = serde_json::json!(true);
    let connection: pbsgui_ipc::SqlConnection = serde_json::from_value(explicit).unwrap();
    assert_eq!(connection.backup_method, pbsgui_ipc::SqlBackupMethod::Vdi);
    assert!(connection.fallback_to_staging);
}

async fn collect(base: &str, request: Request) -> Vec<Reply> {
    let mut last_err = None;
    for _ in 0..50 {
        let name = transport::socket_name(base).unwrap();
        let mut replies = Vec::new();
        match transport::send_request(name, &request, |r| replies.push(r)).await {
            Ok(()) => return replies,
            Err(e) => {
                last_err = Some(e);
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    }
    panic!("could not connect: {last_err:?}");
}

fn sample_job() -> Job {
    Job {
        id: "job-1".into(),
        name: "Docs".into(),
        source: JobSource::Files {
            sources: vec!["C:/data".into()],
            excludes: vec![],
            change_detection: false,
        },
        destination: JobDestination::Pbs {
            server_id: "s".into(),
            backup_id: "myhost".into(),
        },
        schedule: Schedule::Daily {
            hour: 2,
            minute: 30,
        },
        last_run: None,
        last_status: None,
        encrypted: false,
        compress: true,
    }
}

#[tokio::test]
async fn ping_pong() {
    let base = "pbsgui-test-ping";
    let name = transport::socket_name(base).unwrap();
    tokio::spawn(async move {
        let _ = transport::serve(name, demo_handler).await;
    });
    assert_eq!(collect(base, Request::Ping).await, vec![Reply::Pong]);
}

#[tokio::test]
async fn save_then_run_streams_progress() {
    let base = "pbsgui-test-jobs";
    let name = transport::socket_name(base).unwrap();
    tokio::spawn(async move {
        let _ = transport::serve(name, demo_handler).await;
    });

    let saved = collect(base, Request::SaveJob { job: sample_job() }).await;
    assert_eq!(saved, vec![Reply::Saved { id: "job-1".into() }]);

    let run = collect(base, Request::RunJob { id: "job-1".into() }).await;
    assert!(matches!(run.first(), Some(Reply::Accepted { .. })));
    assert!(run.iter().any(|r| matches!(r, Reply::Progress { .. })));
    assert!(matches!(
        run.last(),
        Some(Reply::Finished { success: true, .. })
    ));
}

#[test]
fn accepted_run_identity_preserves_legacy_json() {
    let old: Reply = serde_json::from_str(r#"{"reply":"accepted","job_id":"nightly"}"#).unwrap();
    assert!(matches!(
        old,
        Reply::Accepted {
            run_id: None,
            started: None,
            ..
        }
    ));
    assert_eq!(
        serde_json::to_value(old).unwrap(),
        serde_json::json!({"reply":"accepted","job_id":"nightly"})
    );
    let identified: Reply = serde_json::from_value(
        serde_json::json!({"reply":"accepted","job_id":"nightly","run_id":"run-one","started":123}),
    )
    .unwrap();
    assert!(
        matches!(identified,Reply::Accepted {run_id:Some(id),started:Some(123),..} if id=="run-one")
    );
}
