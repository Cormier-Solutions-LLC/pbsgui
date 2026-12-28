//! IPC request handler: job CRUD, runs, browse, and restore.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use pbs_client::api::ApiClient;
use pbs_client::session::{ReaderClient, SessionParams};
use pbs_client::{CryptConfig, Repository};
use pbsgui_ipc::{
    FileInfo, JobSource, Reply, Request, Responder, SnapshotInfo, SqlAuth, SqlBackupType,
    SqlProtection, SqlRestorePoint, SqlRestoreWindow,
};
use tokio::sync::mpsc;

use crate::config::unix_now;
use crate::jobstore::JobStore;
use crate::{backup, connstore, enckey, metrics, netdest, notify, restore, secrets};
pub(crate) mod restore_wizard;
mod snapshot_browser;

/// Archive name for a job's filesystem backup.
const ARCHIVE_NAME: &str = "files.didx";
/// Backup type used for filesystem backups.
const BACKUP_TYPE: &str = "host";
/// Backup type used for SQL Server backups.
// PBS only accepts the backup types vm, ct, and host, so SQL Server backups use
// "host" and are kept distinct by their snapshot group id (which carries the
// database name).
const SQL_BACKUP_TYPE: &str = "host";

/// Handle one IPC request against the shared job store.
pub async fn handle(store: Arc<JobStore>, request: Request, mut responder: Responder) {
    if let Err(error) = protect_pending(&store, &request) {
        let _ = responder
            .send(&Reply::Error {
                message: format!("{error:#}"),
            })
            .await;
        return;
    }
    match request {
        Request::GetReports {
            days,
            job_id,
            outcome,
        } => {
            let reply = crate::reports::view(store.clone(), days, job_id, outcome)
                .await
                .map(|view| Reply::Reports { view })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::GetStorageReport => {
            let reply = crate::reports::storage::view(store.clone())
                .await
                .map(|view| Reply::Reports { view })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::GetComponentVersions => {
            let _=responder.send(&Reply::ComponentVersions{view:serde_json::json!({"engine_version":env!("CARGO_PKG_VERSION"),"engine_build":option_env!("PBSGUI_BUILD").unwrap_or("dev")})}).await;
        }
        Request::GetJobPauses => {
            let result = crate::jobpause::pauses()
                .view(&store.list())
                .map(|view| Reply::JobPauses { view })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&result).await;
        }
        Request::PauseJob { id } => {
            let result = store
                .get(&id)
                .context("Job not found")
                .and_then(|job| crate::jobpause::pauses().request(&job))
                .map(|view| Reply::JobPauses { view })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&result).await;
        }
        Request::ResumeJob { id } => {
            let result = store
                .get(&id)
                .context("Job not found")
                .and_then(|job| crate::jobpause::pauses().resume(&job))
                .map(|view| Reply::JobPauses { view })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&result).await;
        }
        Request::GetLogging => {
            let reply = crate::logging::view()
                .map(|view| Reply::Logging { view })
                .unwrap_or_else(|error| Reply::Error {
                    message: format!("{error:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::SaveLogging { settings } => {
            let reply = crate::logging::configure(settings)
                .map(|view| Reply::Logging { view })
                .unwrap_or_else(|error| Reply::Error {
                    message: format!("{error:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::TestSyslog { settings } => {
            let reply = crate::logging::test(settings)
                .await
                .map(|view| Reply::Logging { view })
                .unwrap_or_else(|error| Reply::Error {
                    message: format!("{error:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::CleanupLogs {
            job_id,
            purge_all,
            confirmation,
        } => {
            let reply = crate::logging::cleanup(store.clone(), job_id, purge_all, confirmation)
                .await
                .map(|view| Reply::Logging { view })
                .unwrap_or_else(|error| Reply::Error {
                    message: format!("{error:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::ResetJobBackups {
            job_id,
            preview_token,
            confirmation,
        } => {
            let result = tokio::time::timeout(
                std::time::Duration::from_secs(90),
                crate::jobreset::reset(
                    &store,
                    &job_id,
                    preview_token.as_deref(),
                    confirmation.as_deref(),
                ),
            )
            .await
            .unwrap_or_else(|_| {
                Err(anyhow::anyhow!(
                    "Reset inspection timed out. Backup files are preserved; preview again."
                ))
            });
            let _ = responder
                .send(
                    &result
                        .map(|view| Reply::JobReset { view })
                        .unwrap_or_else(|error| Reply::Error {
                            message: format!("{error:#}"),
                        }),
                )
                .await;
        }
        Request::GetConfigurationSchedule => {
            let result = crate::configuration_schedule::view(&store)
                .map(|view| Reply::ConfigurationBackup { view })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&result).await;
        }
        Request::SaveConfigurationSchedule {
            job,
            password,
            keep_last,
            retention_days,
        } => {
            let result = crate::configuration_schedule::save(
                &store,
                job,
                password,
                keep_last,
                retention_days,
            )
            .map(|view| Reply::ConfigurationBackup { view })
            .unwrap_or_else(|e| Reply::Error {
                message: format!("{e:#}"),
            });
            let _ = responder.send(&result).await;
        }
        Request::GetSqlBackupSettings => {
            let reply = crate::sql::settings::load()
                .map(|s| Reply::SqlBackupSettings {
                    backup_timeout_seconds: s.backup_timeout_seconds,
                })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::SaveSqlBackupSettings {
            backup_timeout_seconds,
        } => {
            let reply = crate::sql::settings::save(backup_timeout_seconds)
                .map(|s| Reply::SqlBackupSettings {
                    backup_timeout_seconds: s.backup_timeout_seconds,
                })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::BackupConfiguration { password } => {
            let result =
                tokio::task::spawn_blocking(move || crate::configuration::export(&password)).await;
            let reply = match result {
                Ok(Ok(data)) => Reply::ConfigurationBackup {
                    view: serde_json::json!({"data":data,"filename":format!("pbsgui-configuration-{}.pbsgui",unix_now())}),
                },
                Ok(Err(e)) => Reply::Error {
                    message: format!("{e:#}"),
                },
                Err(e) => Reply::Error {
                    message: e.to_string(),
                },
            };
            let _ = responder.send(&reply).await;
        }
        Request::InspectConfigurationBackup { data, password } => {
            let result = tokio::task::spawn_blocking(move || {
                crate::configuration::inspect(&data, &password)
            })
            .await;
            let reply = match result {
                Ok(Ok(view)) => Reply::ConfigurationBackup { view },
                Ok(Err(e)) => Reply::Error {
                    message: format!("{e:#}"),
                },
                Err(e) => Reply::Error {
                    message: e.to_string(),
                },
            };
            let _ = responder.send(&reply).await;
        }
        Request::RestoreConfiguration {
            data,
            password,
            confirmed,
            resume_schedules,
        } => {
            let result = crate::configuration::stage(data, password, confirmed, resume_schedules);
            let _=responder.send(&result.map(|_|Reply::Finished{success:true,message:"Configuration restore staged. Restart the engine and web services to apply. A password-encrypted rollback copy is saved as configuration-before-restore.pbsgui.".into()}).unwrap_or_else(|e|Reply::Error{message:format!("{e:#}")})).await;
        }
        Request::SaveConfigurationJob { job, password } => {
            static SAVE_GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
            let _guard = SAVE_GATE.lock().await;
            let id = job.id.clone();
            let result = (|| -> anyhow::Result<()> {
                if let Some(error) = store.load_error() {
                    anyhow::bail!("{error}");
                }
                anyhow::ensure!(
                    matches!(job.source, JobSource::Configuration),
                    "Expected a configuration backup job"
                );
                crate::scheduler::validate_job(&job)?;
                backup::validate_pbs_groups(&job, &store.list())?;
                let key = crate::configuration::password_key(&id);
                let previous = secrets::get(&key)?;
                let old_job = store.get(&id);
                let changed = password.is_some();
                if let Some(password) = password {
                    anyhow::ensure!(
                        (12..=256).contains(&password.len()),
                        "Recovery password must be 12–256 bytes"
                    );
                    secrets::set(&key, &password)?;
                }
                anyhow::ensure!(
                    secrets::get(&key)?.is_some(),
                    "Set a configuration recovery password first"
                );
                if let Err(error) = store.save_job(job) {
                    if changed {
                        if let Some(previous) = previous {
                            secrets::set(&key, &previous)?;
                        } else {
                            secrets::delete(&key)?;
                        }
                    }
                    if let Some(old_job) = old_job {
                        let _ = store.save_job(old_job);
                    } else {
                        let _ = store.delete(&id);
                    }
                    return Err(error);
                }
                Ok(())
            })();
            let _ = responder.send(&saved_reply(id, result)).await;
        }
        request @ (Request::PreviewRemoteService { .. }
        | Request::InstallRemoteService { .. }
        | Request::InstallRemoteServiceUpgrades { .. }
        | Request::GetRemoteServiceInstall { .. }
        | Request::UpdateRelayAgent { .. }
        | Request::GetBackupServiceSetup
        | Request::EnrollBackupService { .. }
        | Request::RemoveBackupService { .. }
        | Request::GetBackupServiceConfig { .. }
        | Request::ConfigureBackupService { .. }) => {
            let result = crate::relay::management::handle(request).await;
            let _ = responder
                .send(
                    &result
                        .map(|view| Reply::BackupServiceManagement { view })
                        .unwrap_or_else(|e| Reply::Error {
                            message: format!("{e:#}"),
                        }),
                )
                .await;
        }
        Request::ReconcileSqlPending {
            connection_id,
            operation,
            provision,
            preview_token,
            confirmed,
        } => {
            let result=tokio::time::timeout(Duration::from_secs(90),crate::sql::native::reconcile(&connection_id,&operation,provision,preview_token.as_deref(),confirmed)).await
                .unwrap_or_else(|_|Err(anyhow::anyhow!("SQL reconciliation timed out. Recovery records and staged files are preserved; inspect again before retrying.")));
            let _ = responder
                .send(&result.unwrap_or_else(|error| Reply::Error {
                    message: format!("{error:#}"),
                }))
                .await;
        }
        Request::RepairSqlMetadata {
            connection_id,
            provision,
            preview_token,
            confirmed,
            refresh_pending,
        } => {
            let result=tokio::time::timeout(Duration::from_secs(90),async {if refresh_pending {crate::sql::provision::refresh_saved_pending(&connection_id,provision).await} else {crate::sql::provision::repair_saved(&connection_id,provision,preview_token.as_deref(),confirmed).await}}).await
                .unwrap_or_else(|_|Err(anyhow::anyhow!("Metadata repair timed out. Inspect readiness before retrying; completed helper installation is retained.")));
            let _ = responder
                .send(&result.unwrap_or_else(|error| Reply::Error {
                    message: format!("{error:#}"),
                }))
                .await;
        }
        Request::SqlProvisionPreview { plan, provision } => {
            let result = crate::sql::provision::preview(&plan, &provision, false)
                .await
                .map(|view| Reply::SqlProvisionPreview { view });
            let _ = responder
                .send(&result.unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                }))
                .await;
        }
        Request::SqlProvisionApply {
            plan,
            provision,
            preview_token,
            confirmed,
        } => {
            let result = async {
                if plan.repair_metadata {
                    return crate::sql::provision::repair_metadata(
                        &plan,
                        &provision,
                        &preview_token,
                        confirmed,
                        false,
                    )
                    .await;
                }
                connstore::sql_connections().ensure_writable()?;
                let applied = crate::sql::provision::apply(
                    &plan,
                    &provision,
                    &preview_token,
                    confirmed,
                    false,
                )
                .await?;
                if plan.wizard_setup {
                    Ok(applied.into_wizard_reply())
                } else {
                    crate::sql::provision::save_applied(applied)
                }
            }
            .await;
            let _ = responder
                .send(&result.unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                }))
                .await;
        }
        Request::VerifySqlSetup {
            connection,
            secret,
            databases,
            log_backups,
        } => {
            let reply = if matches!(
                connection.auth,
                SqlAuth::SqlLogin { .. } | SqlAuth::WindowsAccount { .. }
            ) && secret.as_deref().is_none_or(str::is_empty)
            {
                Reply::Error {
                    message:
                        "Enter the runtime backup login password to verify this draft connection"
                            .into(),
                }
            } else {
                Reply::SqlSetupVerification {
                    view: crate::sql::provision::verify_setup(
                        &connection,
                        secret.as_deref(),
                        &databases,
                        log_backups,
                    )
                    .await,
                }
            };
            let _ = responder.send(&reply).await;
        }
        Request::CheckSqlBackup {
            connection_id,
            databases,
        } => {
            let result = async {
                let connection = connstore::sql_connections()
                    .get(&connection_id)
                    .context("SQL connection not found")?;
                let password = secrets::get(&connstore::sql_secret_key(&connection_id))?;
                Ok::<_, anyhow::Error>(Reply::SqlChecks {
                    checks: crate::sql::native::readiness(
                        &connection,
                        password.as_deref(),
                        &databases,
                    )
                    .await,
                })
            }
            .await;
            let _ = responder
                .send(&result.unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                }))
                .await;
        }
        Request::ListSqlPending => {
            let result =
                crate::sql::native::pending().map(|operations| Reply::SqlPending { operations });
            let _ = responder
                .send(&result.unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                }))
                .await;
        }
        Request::AuthStatus
        | Request::GetUpdates
        | Request::SaveUpdateSettings { .. }
        | Request::ListUpdateReleases { .. }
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
        | Request::SaveTlsSettings { .. }
        | Request::GetProxySettings
        | Request::SaveProxySettings { .. }
        | Request::AuthEmailStart { .. }
        | Request::AuthEmailFinish { .. }
        | Request::AuthProvider
        | Request::AuthOpenIdStart { .. }
        | Request::AuthOpenIdFinish { .. }
        | Request::AuthProxmox { .. }
        | Request::GetProxmoxAuth
        | Request::PreviewProxmoxCertificate { .. }
        | Request::JoinProxmox { .. }
        | Request::TrustProxmoxCertificate { .. }
        | Request::SetProxmoxAccess { .. }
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
        | Request::ChangePassword { .. } => {
            let _ = responder
                .send(&Reply::Error {
                    message:
                        "Authentication requests must use the application authentication boundary"
                            .into(),
                })
                .await;
        }
        Request::Ping => {
            let _ = responder.send(&Reply::Pong).await;
        }

        Request::GetJobRunLog {
            job_id,
            run_id,
            after,
        } => {
            let task = crate::tasks::contains(&job_id);
            let reply = (task
                || store.get(&job_id).is_some()
                || crate::jobmaintenance::archived()
                    .is_ok_and(|jobs| jobs.iter().any(|j| j.id == job_id)))
            .then_some(())
            .ok_or_else(|| anyhow::anyhow!("No such job or task"))
            .and_then(|_| {
                let mut view = crate::joblog::logs().view(&job_id, run_id.as_deref(), after)?;
                let history = if task {
                    crate::tasks::history(&job_id)
                } else if store.get(&job_id).is_some() {
                    store.history(&job_id)
                } else {
                    store.archived_history(&job_id)
                }
                .unwrap_or_default();
                anyhow::ensure!(
                    view["purged"] != true
                        || history
                            .iter()
                            .any(|r| r.run_id.as_deref() == view["run_id"].as_str()),
                    "Run output is unavailable and no retained outcome identifies this run"
                );
                crate::jobruntime::enrich(&mut view, &history, unix_now());
                Ok(view)
            })
            .map(|view| Reply::JobRunLog { view })
            .unwrap_or_else(|error| Reply::Error {
                message: format!("{error:#}"),
            });
            let _ = responder.send(&reply).await;
        }
        Request::ListTasks { query } => {
            let reply = crate::tasks::page(&store, &query)
                .map(|view| Reply::TaskView { view })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::SqlRestoreWizard { context, action } => {
            let result = tokio::time::timeout(
                Duration::from_secs(90),
                restore_wizard::query(&store, context, action),
            )
            .await
            .unwrap_or_else(|_| {
                Err(anyhow::anyhow!(
                    "Restore inspection timed out; no restore was started"
                ))
            });
            let reply = result
                .map(|view| Reply::SqlRestoreWizardView { view })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::RunSqlRestoreWizard {
            context,
            preview_token,
        } => {
            restore_wizard::execute(store, context, preview_token, responder).await;
        }
        Request::GetJobHistory { job_id } => {
            let reply = store
                .history(&job_id)
                .map(|runs| Reply::JobHistory { runs })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::ListJobs => {
            let reply = match store.load_error() {
                Some(e) => Reply::Error {
                    message: e.to_string(),
                },
                None => Reply::Jobs { jobs: store.list() },
            };
            let _ = responder.send(&reply).await;
        }

        Request::SaveJob { job } => {
            if crate::jobmaintenance::deleted(&job.id) {
                let _ = responder
                    .send(&Reply::Error {
                        message: "This job ID was deleted; create a new job instead".into(),
                    })
                    .await;
                return;
            }
            let id = job.id.clone();
            // Refuse a job whose PBS snapshot groups would collide with its own
            // or another job's (interleaved chains corrupt restore windows).
            let result = crate::scheduler::validate_job(&job)
                .and_then(|()| {
                    if matches!(job.source, JobSource::Configuration) {
                        anyhow::ensure!(
                            secrets::get(&crate::configuration::password_key(&job.id))?.is_some(),
                            "Use configuration backup setup to set a recovery password first"
                        );
                    }
                    Ok(())
                })
                .and_then(|()| backup::validate_pbs_groups(&job, &store.list()))
                .and_then(|()| store.save_job(job));
            let _ = responder.send(&saved_reply(id, result)).await;
        }

        Request::DeleteJob {
            id,
            confirmation,
            remove_staged_data,
        } => {
            let reply =
                crate::jobmaintenance::delete(&store, &id, &confirmation, remove_staged_data)
                    .await
                    .map(|view| Reply::JobReset { view })
                    .unwrap_or_else(|e| Reply::Error {
                        message: format!("{e:#}"),
                    });
            let _ = responder.send(&reply).await;
        }

        Request::RunJob { id } => {
            run_job(store, id, responder).await;
        }

        Request::CancelJobWithOptions {
            id,
            retain_incomplete,
            keep_finished_staged,
        } => {
            let result=async {
                anyhow::ensure!(store.get(&id).is_some(),"Job not found");
                let run=backup::running_snapshot().into_iter().find(|r|r.job_id==id).map(|r|r.run_id).or_else(||store.history(&id).ok().and_then(|h|h.into_iter().next().and_then(|r|r.run_id)));
                crate::sql::native::maintenance::cancelled(&id,run,retain_incomplete,keep_finished_staged)?;
                let paused=crate::jobpause::pauses().cancel(&id)?;let running=backup::cancel_job(&id);
                if paused&&!running{store.record_run_with_id(&id,unix_now(),"cancelled".into(),None)?;}
                Ok::<_,anyhow::Error>(Reply::Finished{success:running||paused,message:if running{"Cancellation requested. Staging cleanup, if selected, waits for confirmed inactivity; history and destination backups are preserved.".into()}else if paused{"Paused continuation cancelled; selected staging cleanup is queued.".into()}else{"No run is in progress".into()}})
            }.await;
            let _ = responder
                .send(&result.unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                }))
                .await;
        }
        Request::CancelJob { id } => {
            let pause_cancelled = match crate::jobpause::pauses().cancel(&id) {
                Ok(value) => value,
                Err(error) => {
                    let _ = responder
                        .send(&Reply::Error {
                            message: format!("{error:#}"),
                        })
                        .await;
                    return;
                }
            };
            let running = backup::cancel_job(&id);
            if !running && pause_cancelled {
                if let Err(error) =
                    store.record_run_with_id(&id, unix_now(), "cancelled".into(), None)
                {
                    let _=responder.send(&Reply::Error{message:format!("Continuation cancelled but its outcome could not be saved: {error:#}")}).await;
                    return;
                }
            }
            let message = if running {
                "cancelling the running backup".to_string()
            } else {
                if pause_cancelled {
                    "Paused continuation cancelled. Backups and recovery records were preserved. The job remains paused until Resume.".into()
                } else {
                    "no run is in progress for this job".to_string()
                }
            };
            let _ = responder
                .send(&Reply::Finished {
                    success: running || pause_cancelled,
                    message,
                })
                .await;
        }

        Request::ListRunning => {
            let mut jobs = backup::running_snapshot();
            jobs.extend(crate::tasks::running());
            for run in &mut jobs {
                if let Ok(mut view) =
                    crate::joblog::logs().view(&run.job_id, Some(&run.run_id), u64::MAX)
                {
                    let history = if run.name.is_some() {
                        crate::tasks::history(&run.job_id)
                    } else {
                        store.history(&run.job_id)
                    }
                    .unwrap_or_default();
                    crate::jobruntime::enrich(&mut view, &history, unix_now());
                    run.timing = Some(view["timing"].clone());
                    run.phase = Some(view["phase"].clone());
                }
            }
            let _ = responder.send(&Reply::Running { jobs }).await;
        }

        Request::BrowsePbsSnapshots { server_id } => {
            let reply = snapshot_browser::browse(&store, &server_id)
                .await
                .map(|view| Reply::PbsSnapshots { view })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::BrowsePbsSnapshotFiles {
            snapshot,
            recovery_key,
        } => {
            let reply = snapshot_browser::files(&store, &snapshot, recovery_key.as_deref())
                .await
                .map(|files| Reply::Files { files })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::RestorePbsSnapshot {
            snapshot,
            recovery_key,
            files,
            destination,
            dest_credentials,
        } => {
            let title = format!(
                "Restore PBS snapshot {}/{}",
                snapshot.backup_type, snapshot.backup_id
            );
            crate::tasks::track(
                "restore",
                title,
                None,
                responder,
                |mut responder| async move {
                    let result = snapshot_browser::restore(
                        &store,
                        &snapshot,
                        recovery_key.as_deref(),
                        files,
                        &destination,
                        dest_credentials.as_ref(),
                        &mut responder,
                    )
                    .await;
                    let reply = match result {
                        Ok(message) => Reply::Finished {
                            success: true,
                            message,
                        },
                        Err(error) => Reply::Finished {
                            success: false,
                            message: format!("{error:#}"),
                        },
                    };
                    let _ = responder.send(&reply).await;
                },
            )
            .await;
        }
        Request::ListStagingCleanup => {
            let reply = crate::sql::native::maintenance::cleanup_inventory()
                .await
                .map(|view| Reply::StagingCleanup { view })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::DeleteStagingItem {
            operation,
            confirmation,
        } => {
            let reply = crate::sql::native::maintenance::manual_cleanup(&operation, &confirmation)
                .await
                .map(|view| Reply::StagingCleanup { view })
                .unwrap_or_else(|e| Reply::Error {
                    message: format!("{e:#}"),
                });
            let _ = responder.send(&reply).await;
        }
        Request::ListSnapshots { job_id } => {
            let reply = match list_snapshots(&store, &job_id).await {
                Ok(snapshots) => Reply::Snapshots { snapshots },
                Err(e) => Reply::Error {
                    message: e.to_string(),
                },
            };
            let _ = responder.send(&reply).await;
        }

        Request::ListFiles {
            job_id,
            backup_time,
        } => {
            let reply = match list_files(&store, &job_id, backup_time).await {
                Ok(files) => Reply::Files { files },
                Err(e) => Reply::Error {
                    message: e.to_string(),
                },
            };
            let _ = responder.send(&reply).await;
        }

        Request::Restore {
            job_id,
            backup_time,
            files,
            destination,
            dest_credentials,
        } => {
            let title = format!(
                "Restore files: {}",
                store.get(&job_id).map(|j| j.name).unwrap_or(job_id.clone())
            );
            crate::tasks::track(
                "file_restore",
                title,
                Some(job_id.clone()),
                responder,
                move |output| async move {
                    restore_job(
                        store,
                        job_id,
                        backup_time,
                        files,
                        destination,
                        dest_credentials,
                        output,
                    )
                    .await;
                },
            )
            .await;
        }

        Request::DiscoverSql {
            include_network,
            targets,
        } => {
            let instances = crate::sql::discover::discover(include_network, targets).await;
            let _ = responder.send(&Reply::SqlInstances { instances }).await;
        }

        Request::PreviewSqlCertificate {
            server,
            port,
            relay_route,
        } => {
            let reply =
                match crate::sql::certificate::preview_route(&server, port, relay_route.as_ref())
                    .await
                {
                    Ok(certificate) => Reply::SqlCertificatePreview { certificate },
                    Err(error) => Reply::Error {
                        message: format!("{error:#}"),
                    },
                };
            let _ = responder.send(&reply).await;
        }
        Request::ProbeSql {
            server,
            port,
            auth,
            password,
            connection_id,
            trust_server_certificate,
        } => {
            let reply = match sql_password(password, connection_id.as_deref()) {
                Ok(password) => {
                    match crate::sql::probe::probe(
                        &server,
                        port,
                        &auth,
                        password.as_deref(),
                        trust_server_certificate.as_ref(),
                    )
                    .await
                    {
                        Ok(probe) => Reply::SqlProbe { probe },
                        Err(e) => Reply::Error {
                            message: format!("{e:#}"),
                        },
                    }
                }
                Err(e) => Reply::Error {
                    message: format!("{e:#}"),
                },
            };
            let _ = responder.send(&reply).await;
        }

        Request::CheckSql {
            relay_route,
            server,
            port,
            auth,
            password,
            connection_id,
            trust_server_certificate,
        } => {
            let reply = match sql_password(password, connection_id.as_deref()) {
                Ok(password) => Reply::SqlChecks {
                    checks: crate::sql::check::check(
                        &server,
                        port,
                        &auth,
                        password.as_deref(),
                        trust_server_certificate.as_ref(),
                        relay_route.as_ref(),
                    )
                    .await,
                },
                Err(e) => Reply::Error {
                    message: format!("{e:#}"),
                },
            };
            let _ = responder.send(&reply).await;
        }

        Request::ListSqlSnapshots { job_id, database } => {
            let reply = match list_sql_snapshots(&store, &job_id, &database).await {
                Ok(snapshots) => Reply::Snapshots { snapshots },
                Err(e) => Reply::Error {
                    message: format!("{e:#}"),
                },
            };
            let _ = responder.send(&reply).await;
        }

        Request::GetSqlRestoreWindow { job_id, database } => {
            let reply = match get_sql_restore_window(&store, &job_id, &database).await {
                Ok(window) => Reply::SqlRestoreWindow { window },
                Err(e) => Reply::Error {
                    message: format!("{e:#}"),
                },
            };
            let _ = responder.send(&reply).await;
        }
        Request::RestoreSql {
            restore_credentials,
            job_id,
            database,
            target_database,
            point,
            target_connection_id,
        } => {
            let title = format!("Restore SQL database: {database}");
            crate::tasks::track(
                "sql_restore",
                title,
                Some(job_id.clone()),
                responder,
                move |output| async move {
                    restore_sql(
                        store,
                        job_id,
                        database,
                        target_database,
                        point,
                        target_connection_id,
                        restore_credentials,
                        output,
                    )
                    .await;
                },
            )
            .await;
        }
        Request::RestoreSqlToFile {
            job_id,
            database,
            point,
            destination,
            dest_credentials,
        } => {
            let title = format!("Export SQL backup: {database}");
            crate::tasks::track(
                "sql_export",
                title,
                Some(job_id.clone()),
                responder,
                move |output| async move {
                    restore_sql_to_file(
                        store,
                        job_id,
                        database,
                        point,
                        destination,
                        dest_credentials,
                        output,
                    )
                    .await;
                },
            )
            .await;
        }

        Request::ListSqlConnections => {
            let store = connstore::sql_connections();
            let reply = match store.load_error() {
                Some(e) => Reply::Error {
                    message: e.to_string(),
                },
                None => Reply::SqlConnections {
                    connections: store.list(),
                },
            };
            let _ = responder.send(&reply).await;
        }
        Request::SaveSqlConnection { connection, secret } => {
            let id = connection.id.clone();
            let result = (|| -> anyhow::Result<()> {
                anyhow::ensure!(
                    !connection.fallback_to_staging
                        || connection.backup_method == pbsgui_ipc::SqlBackupMethod::Vdi,
                    "Fallback applies to VDI connections"
                );
                if connection.fallback_to_staging {
                    anyhow::ensure!(connection.staging.as_ref().is_some_and(|s|!s.sql_path.trim().is_empty()&&!s.read_path.trim().is_empty()&&!s.databases.is_empty()),"Configure SQL staging paths and backup databases before enabling VDI fallback");
                }
                crate::sql::certificate::validate(connection.trust_server_certificate.as_ref())?;
                connstore::sql_connections().ensure_writable()?;
                if let Some(secret) = secret {
                    secrets::set(&connstore::sql_secret_key(&id), &secret)?;
                }
                connstore::sql_connections().save(connection)
            })();
            let _ = responder.send(&saved_reply(id, result)).await;
        }
        Request::DeleteSqlConnection { id } => {
            let result = connstore::sql_connections().delete(&id);
            if result.is_ok() {
                let _ = secrets::delete(&connstore::sql_secret_key(&id));
            }
            let _ = responder.send(&deleted_reply(result)).await;
        }

        Request::PreviewPbsCertificate { host, port } => {
            let reply = match crate::pbs_setup::preview(&host, port).await {
                Ok(certificate) => Reply::PbsCertificatePreview { certificate },
                Err(error) => Reply::Error {
                    message: format!("{error:#}"),
                },
            };
            let _ = responder.send(&reply).await;
        }
        Request::ParsePbsRepository { repository } => {
            let reply = crate::pbs_setup::parse(&repository).unwrap_or_else(|error| Reply::Error {
                message: format!("{error:#}"),
            });
            let _ = responder.send(&reply).await;
        }
        Request::BrowsePbs {
            connection,
            fingerprint,
            secret,
            server_id,
            datastore,
        } => {
            let reply =
                crate::pbs_setup::browse(connection, fingerprint, secret, server_id, datastore)
                    .await
                    .unwrap_or_else(|error| Reply::Error {
                        message: format!("{error:#}"),
                    });
            let _ = responder.send(&reply).await;
        }
        Request::ListPbsServers => {
            let store = connstore::pbs_servers();
            let reply = match store.load_error() {
                Some(e) => Reply::Error {
                    message: e.to_string(),
                },
                None => Reply::PbsServers {
                    servers: store.list(),
                },
            };
            let _ = responder.send(&reply).await;
        }
        Request::SavePbsServer { server, secret } => {
            let id = server.id.clone();
            let result = (|| -> anyhow::Result<()> {
                connstore::pbs_servers().ensure_writable()?;
                if let Some(secret) = secret {
                    secrets::set(&connstore::pbs_secret_key(&id), &secret)?;
                }
                connstore::pbs_servers().save(server)
            })();
            let _ = responder.send(&saved_reply(id, result)).await;
        }
        Request::DeletePbsServer { id } => {
            let result = connstore::pbs_servers().delete(&id);
            if result.is_ok() {
                let _ = secrets::delete(&connstore::pbs_secret_key(&id));
            }
            let _ = responder.send(&deleted_reply(result)).await;
        }
        Request::TestPbsServer { server, secret } => {
            let (success, message) = match test_pbs_server(server, secret).await {
                Ok(msg) => (true, msg),
                Err(e) => (false, format!("{e:#}")),
            };
            let _ = responder.send(&Reply::Finished { success, message }).await;
        }

        Request::GenerateEncryptionKey { job_id } => {
            let _ = responder
                .send(&enc_key_reply(enckey::generate(&job_id)))
                .await;
        }
        Request::ImportEncryptionKey { job_id, key } => {
            let _ = responder
                .send(&enc_key_reply(enckey::import(&job_id, &key)))
                .await;
        }
        Request::GetEncryptionKey { job_id } => {
            let reply = match enckey::get(&job_id) {
                Ok(info) => Reply::EncryptionKey { info },
                Err(e) => Reply::Error {
                    message: e.to_string(),
                },
            };
            let _ = responder.send(&reply).await;
        }
        Request::ClearEncryptionKey { job_id } => {
            let reply = match enckey::clear(&job_id) {
                Ok(()) => Reply::EncryptionKey { info: None },
                Err(e) => Reply::Error {
                    message: e.to_string(),
                },
            };
            let _ = responder.send(&reply).await;
        }

        Request::GetIntegrations => {
            let result = crate::integrations::view();
            let _ = responder
                .send(
                    &result
                        .map(|view| Reply::Integrations { view })
                        .unwrap_or_else(|e| Reply::Error {
                            message: format!("{e:#}"),
                        }),
                )
                .await;
        }
        Request::SaveIntegration {
            integration,
            secret,
        } => {
            let result = crate::integrations::save(integration, secret).await;
            let _ = responder
                .send(
                    &result
                        .map(|view| Reply::Integrations { view })
                        .unwrap_or_else(|e| Reply::Error {
                            message: format!("{e:#}"),
                        }),
                )
                .await;
        }
        Request::SetIntegrationEnabled { id, enabled } => {
            let result = crate::integrations::enable(&id, enabled).await;
            let _ = responder
                .send(
                    &result
                        .map(|view| Reply::Integrations { view })
                        .unwrap_or_else(|e| Reply::Error {
                            message: format!("{e:#}"),
                        }),
                )
                .await;
        }
        Request::DiscoverIntegration {
            integration,
            secret,
        } => {
            let result = crate::integrations::discover(integration, secret).await;
            let _ = responder
                .send(
                    &result
                        .map(|view| Reply::Integrations { view })
                        .unwrap_or_else(|e| Reply::Error {
                            message: format!("{e:#}"),
                        }),
                )
                .await;
        }
        Request::TestIntegration {
            integration,
            secret,
            channel,
            confirmed,
        } => {
            let result = crate::integrations::test(integration, secret, &channel, confirmed).await;
            let _ = responder
                .send(
                    &result
                        .map(|view| Reply::Integrations { view })
                        .unwrap_or_else(|e| Reply::Error {
                            message: format!("{e:#}"),
                        }),
                )
                .await;
        }
        Request::GetNotifications => {
            let settings = notify::load();
            let (has_smtp_password, has_webhook_url) = notify::secret_flags();
            let _ = responder
                .send(&Reply::Notifications {
                    settings,
                    has_smtp_password,
                    has_webhook_url,
                })
                .await;
        }
        Request::SaveNotifications {
            settings,
            smtp_password,
            webhook_url,
        } => {
            let result = (|| -> anyhow::Result<()> {
                notify::set_smtp_password(smtp_password.as_deref())?;
                notify::set_webhook_url(webhook_url.as_deref())?;
                notify::save(&settings)
            })();
            let _ = responder
                .send(&saved_reply("notifications".to_string(), result))
                .await;
        }
        Request::TestNotification { channel } => {
            let reply = match notify::send_test(channel).await {
                Ok(()) => Reply::Finished {
                    success: true,
                    message: "test notification sent".to_string(),
                },
                Err(e) => Reply::Finished {
                    success: false,
                    message: format!("{e:#}"),
                },
            };
            let _ = responder.send(&reply).await;
        }

        Request::GetMetrics => {
            let _ = responder
                .send(&Reply::Metrics {
                    settings: metrics::load(),
                })
                .await;
        }
        Request::SaveMetrics { settings } => {
            let reply = match metrics::save(&settings) {
                Ok(()) => {
                    metrics::apply(store.clone());
                    Reply::Metrics { settings }
                }
                Err(e) => Reply::Error {
                    message: format!("{e:#}"),
                },
            };
            let _ = responder.send(&reply).await;
        }

        Request::ListRelayAgents => {
            let _ = responder
                .send(&Reply::RelayAgents {
                    agents: crate::relay::setup::agent_infos(),
                })
                .await;
        }
    }
}

// A staged log may be the only remaining copy of part of the restore chain.
// Keep its destination, encryption key and source profile stable until commit.
fn protect_pending(store: &JobStore, request: &Request) -> anyhow::Result<()> {
    use crate::sql::native;
    let paused_job = match request {
        Request::SaveJob { job } | Request::SaveConfigurationJob { job, .. } => {
            Some(job.id.as_str())
        }
        Request::ResetJobBackups { job_id, .. }
        | Request::GenerateEncryptionKey { job_id }
        | Request::ImportEncryptionKey { job_id, .. }
        | Request::ClearEncryptionKey { job_id } => Some(job_id.as_str()),
        _ => None,
    };
    if let Some(id) = paused_job {
        anyhow::ensure!(!crate::jobpause::pauses().pending(id)?,"Resume or cancel the paused continuation before changing or resetting this job. Existing backups are preserved.");
    }
    match request {
        Request::SaveJob { job } | Request::SaveConfigurationJob { job, .. } => anyhow::ensure!(
            !crate::jobreset::in_progress(&job.id)?,
            "Finish the interrupted day 0 reset before editing this job"
        ),
        Request::DeleteJob { id, .. } => anyhow::ensure!(
            !crate::jobreset::in_progress(id)?,
            "Finish the interrupted day 0 reset before deleting this job"
        ),
        _ => {}
    }
    let blocked = match request {
        Request::SaveJob { job } | Request::SaveConfigurationJob { job, .. }
            if native::has_pending_job(&job.id)? =>
        {
            let old = store
                .get(&job.id)
                .context("Pending SQL backup has no job record")?;
            let mut before = serde_json::to_value(old)?;
            let mut after = serde_json::to_value(job)?;
            for field in ["name", "schedule", "enabled"] {
                before.as_object_mut().unwrap().remove(field);
                after.as_object_mut().unwrap().remove(field);
            }
            before != after
        }
        Request::DeleteJob { .. } => false,
        Request::GenerateEncryptionKey { job_id }
        | Request::ImportEncryptionKey { job_id, .. }
        | Request::ClearEncryptionKey { job_id } => native::has_pending_job(job_id)?,
        Request::DeleteSqlConnection { id } => native::pending()?
            .iter()
            .any(|p| p["connection_id"].as_str() == Some(id)),
        Request::SaveSqlConnection { connection, .. } => {
            let pending = native::pending()?
                .iter()
                .any(|p| p["connection_id"].as_str() == Some(&connection.id));
            pending
                && connstore::sql_connections()
                    .get(&connection.id)
                    .is_none_or(|old| !native::recovery_compatible(&old, connection))
        }
        Request::SqlProvisionApply { plan, .. } => native::pending()?
            .iter()
            .any(|p| p["connection_id"].as_str() == Some(&plan.connection.id)),
        Request::DeletePbsServer { id } => native::has_pending_pbs(id)?,
        Request::SavePbsServer { server, .. } if native::has_pending_pbs(&server.id)? => {
            connstore::pbs_servers()
                .get(&server.id)
                .is_none_or(|old| old.repository != server.repository)
        }
        _ => false,
    };
    anyhow::ensure!(!blocked, "A SQL backup is pending. Retry its job until upload and cleanup succeed before changing its source, destination or encryption key. Use sql pending to inspect recovery state.");
    Ok(())
}

/// Wrap a generate/import result (which always yields a key) into a reply.
fn enc_key_reply(result: anyhow::Result<pbsgui_ipc::EncryptionKeyInfo>) -> Reply {
    match result {
        Ok(info) => Reply::EncryptionKey { info: Some(info) },
        Err(e) => Reply::Error {
            message: e.to_string(),
        },
    }
}

/// The password for a probe or check: the one supplied, else the stored one of
/// the saved connection `connection_id` (if any).
fn sql_password(
    password: Option<String>,
    connection_id: Option<&str>,
) -> anyhow::Result<Option<String>> {
    match (password, connection_id) {
        (Some(p), _) => Ok(Some(p)),
        (None, Some(id)) => secrets::get(&connstore::sql_secret_key(id)),
        (None, None) => Ok(None),
    }
}

fn saved_reply(id: String, result: anyhow::Result<()>) -> Reply {
    match result {
        Ok(()) => Reply::Saved { id },
        Err(e) => Reply::Error {
            message: e.to_string(),
        },
    }
}

fn deleted_reply(result: anyhow::Result<()>) -> Reply {
    match result {
        Ok(()) => Reply::Deleted,
        Err(e) => Reply::Error {
            message: e.to_string(),
        },
    }
}

/// Validate a PBS server: reachability, the pinned TLS fingerprint, that the token
/// authenticates, and that it holds `Datastore.Backup` on the datastore/namespace.
/// One `/access/permissions` round-trip covers all four. Does not write a backup.
async fn test_pbs_server(
    server: pbsgui_ipc::PbsServer,
    secret: Option<String>,
) -> anyhow::Result<String> {
    // Use the typed secret, or fall back to the one stored for this saved server.
    let secret = match secret {
        Some(s) if !s.is_empty() => s,
        _ => secrets::get(&connstore::pbs_secret_key(&server.id))?
            .ok_or_else(|| anyhow::anyhow!("no token secret was entered or stored"))?,
    };
    let repo: Repository = server.repository.parse()?;
    let datastore = repo.datastore.clone();
    let namespace = repo.namespace.clone();
    let acl = match &namespace {
        Some(ns) if !ns.is_empty() => format!("{datastore}/{ns}"),
        _ => datastore.clone(),
    };
    let api = ApiClient::from_repository(&repo, secret, &server.fingerprint)?;
    match api.can_backup(&datastore, namespace.as_deref()).await {
        Ok(true) => Ok(format!(
            "Reached PBS; the token can back up to datastore \"{acl}\"."
        )),
        Ok(false) => {
            // The token authenticates but has no effective Datastore.Backup. The
            // usual cause is privilege separation: a token's rights are the
            // INTERSECTION of the token's and its owning user's roles, so granting
            // the role to only the token is not enough - the user needs it too.
            let auth_id = repo.auth_id.as_deref().unwrap_or_default();
            let user = auth_id.split('!').next().unwrap_or(auth_id);
            anyhow::bail!(
                "Reached PBS and the token authenticates, but it has no effective \
                 Datastore.Backup on /datastore/{acl}. PBS API tokens use privilege \
                 separation: a token's rights are the intersection of the token's and \
                 its user's roles, so both need the DatastoreBackup role on this path. \
                 If only the token has it, grant the user '{user}' too, e.g. on the PBS \
                 host:\n  proxmox-backup-manager acl update /datastore/{acl} \
                 DatastoreBackup --auth-id '{user}'"
            )
        }
        Err(e) => {
            let detail = e.to_string();
            if detail.contains("401") {
                anyhow::bail!("The PBS token id or secret was not accepted (401).")
            } else if detail.contains("certificate") || detail.contains("fingerprint") {
                anyhow::bail!("Could not verify the PBS certificate (fingerprint mismatch?): {e}")
            } else {
                anyhow::bail!("Could not reach PBS: {e}")
            }
        }
    }
}

/// A SQL backup job resolved to its source connection and PBS destination.
struct SqlJobPbs {
    conn: pbsgui_ipc::SqlConnection,
    password: Option<String>,
    repo: Repository,
    secret: String,
    fingerprint: String,
    backup_id: String,
    /// The job's encryption key, when it is an encrypted job (for transparent
    /// decryption on restore).
    crypt: Option<CryptConfig>,
}

fn sql_job_pbs(store: &JobStore, job_id: &str) -> anyhow::Result<SqlJobPbs> {
    let job = store
        .get(job_id)
        .ok_or_else(|| anyhow::anyhow!("no such job: {job_id}"))?;
    // Load the key if one is stored, regardless of the job's current `encrypted`
    // flag, so snapshots made while encrypted stay restorable even if the flag is
    // later turned off. Plaintext blobs decode fine even with a key present.
    let crypt = enckey::load_config(&job.id)?;
    let connection_id = match &job.source {
        pbsgui_ipc::JobSource::Sql { connection_id, .. } => connection_id.clone(),
        _ => anyhow::bail!("not a SQL Server backup job"),
    };
    let (server_id, backup_id) = match &job.destination {
        pbsgui_ipc::JobDestination::Pbs {
            server_id,
            backup_id,
        } => (server_id.clone(), backup_id.clone()),
        pbsgui_ipc::JobDestination::Folder { .. } => {
            anyhow::bail!("this job backs up to a folder, not PBS")
        }
    };
    let conn = connstore::sql_connections()
        .get(&connection_id)
        .ok_or_else(|| anyhow::anyhow!("the job's SQL connection no longer exists"))?;
    let password = match conn.auth {
        SqlAuth::Integrated => None,
        _ => secrets::get(&connstore::sql_secret_key(&connection_id))?,
    };
    let server = connstore::pbs_servers()
        .get(&server_id)
        .ok_or_else(|| anyhow::anyhow!("the job's PBS server no longer exists"))?;
    let secret = secrets::get(&connstore::pbs_secret_key(&server_id))?
        .ok_or_else(|| anyhow::anyhow!("no saved secret for the PBS server"))?;
    let repo: Repository = server.repository.parse()?;
    Ok(SqlJobPbs {
        conn,
        password,
        repo,
        secret,
        fingerprint: server.fingerprint,
        backup_id,
        crypt,
    })
}

async fn list_sql_snapshots(
    store: &JobStore,
    job_id: &str,
    database: &str,
) -> anyhow::Result<Vec<SnapshotInfo>> {
    let ctx = sql_job_pbs(store, job_id)?;
    // Browse/restore target the full-backup group (log restore is not wired yet).
    let (group, _archive) =
        backup::sql_group_and_archive(&ctx.backup_id, database, SqlBackupType::Full);
    let api = ApiClient::from_repository(&ctx.repo, ctx.secret, &ctx.fingerprint)?;
    let snapshots = api
        .list_snapshots(
            &ctx.repo.datastore,
            ctx.repo.namespace.as_deref(),
            SQL_BACKUP_TYPE,
            &group,
        )
        .await?;
    Ok(snapshots
        .into_iter()
        .map(|s| SnapshotInfo {
            backup_time: s.backup_time,
            size: s.size,
        })
        .collect())
}

/// A point-in-time job's per-database chain status (for stall alerts and metrics).
pub(crate) struct JobSqlStatus {
    pub job_id: String,
    pub job_name: String,
    pub databases: Vec<metrics::SqlDbStatus>,
}

/// Count and the earliest/newest snapshot time of one group.
async fn group_stats(
    api: &ApiClient,
    ctx: &SqlJobPbs,
    database: &str,
    kind: SqlBackupType,
) -> (u32, Option<i64>, Option<i64>) {
    let (group, _archive) = backup::sql_group_and_archive(&ctx.backup_id, database, kind);
    match api
        .list_snapshots(
            &ctx.repo.datastore,
            ctx.repo.namespace.as_deref(),
            SQL_BACKUP_TYPE,
            &group,
        )
        .await
    {
        Ok(snaps) => (
            snaps.len() as u32,
            snaps.iter().map(|s| s.backup_time).min(),
            snaps.iter().map(|s| s.backup_time).max(),
        ),
        Err(_) => (0, None, None),
    }
}

/// Gather the chain status of every point-in-time job's databases by reading the
/// shared PBS groups. Reading the shared store is what makes stall detection work
/// across Always On replicas with no link between the pbsgui instances. A database
/// with no snapshots yet is reported but never marked stalled.
pub(crate) async fn collect_sql_status(store: &JobStore, now: i64) -> Vec<JobSqlStatus> {
    let mut out = Vec::new();
    for job in store.list() {
        let (databases, log_interval) = match &job.source {
            JobSource::Sql {
                databases,
                protection:
                    SqlProtection::PointInTime {
                        log_interval_minutes,
                        ..
                    },
                ..
            } => (databases.clone(), *log_interval_minutes as i64),
            _ => continue,
        };
        // Allow several missed log intervals before warning (floor 30 minutes).
        let grace = (log_interval * 60 * 4).max(1800);
        let ctx = match sql_job_pbs(store, &job.id) {
            Ok(ctx) => ctx,
            Err(_) => continue, // folder destination, missing server, etc.
        };
        let api = match ApiClient::from_repository(&ctx.repo, ctx.secret.clone(), &ctx.fingerprint)
        {
            Ok(api) => api,
            Err(_) => continue,
        };
        let mut dbs = Vec::new();
        for db in &databases {
            let (full_count, full_min, full_max) =
                group_stats(&api, &ctx, db, SqlBackupType::Full).await;
            let (log_count, _log_min, log_max) =
                group_stats(&api, &ctx, db, SqlBackupType::Log).await;
            let chain_latest = [full_max, log_max].into_iter().flatten().max();
            let pit_window_secs = match (chain_latest, full_min) {
                (Some(latest), Some(earliest)) if log_count > 0 => Some(latest - earliest),
                _ => None,
            };
            let stalled = chain_latest.is_some_and(|l| now - l > grace);
            dbs.push(metrics::SqlDbStatus {
                database: db.clone(),
                chain_latest,
                stalled,
                full_count,
                log_count,
                pit_window_secs,
            });
        }
        out.push(JobSqlStatus {
            job_id: job.id.clone(),
            job_name: job.name.clone(),
            databases: dbs,
        });
    }
    out
}

/// Report the restore options for one database: the full restore points and, if
/// log backups exist, the earliest/latest point-in-time bounds.
async fn get_sql_restore_window(
    store: &JobStore,
    job_id: &str,
    database: &str,
) -> anyhow::Result<SqlRestoreWindow> {
    let ctx = sql_job_pbs(store, job_id)?;
    let (full_group, _) =
        backup::sql_group_and_archive(&ctx.backup_id, database, SqlBackupType::Full);
    let (log_group, _) =
        backup::sql_group_and_archive(&ctx.backup_id, database, SqlBackupType::Log);
    let api = ApiClient::from_repository(&ctx.repo, ctx.secret.clone(), &ctx.fingerprint)?;
    let ns = ctx.repo.namespace.as_deref();

    let mut fulls = api
        .list_snapshots(&ctx.repo.datastore, ns, SQL_BACKUP_TYPE, &full_group)
        .await?;
    fulls.sort_by_key(|s| std::cmp::Reverse(s.backup_time)); // newest first
    let logs = api
        .list_snapshots(&ctx.repo.datastore, ns, SQL_BACKUP_TYPE, &log_group)
        .await
        .unwrap_or_default();

    // Point-in-time is available only when there are logs to replay over a full.
    let (pit_earliest, pit_latest) = if !logs.is_empty() && !fulls.is_empty() {
        let earliest = fulls.iter().map(|s| s.backup_time).min();
        let latest = fulls.iter().chain(logs.iter()).map(|s| s.backup_time).max();
        (earliest, latest)
    } else {
        (None, None)
    };

    // None total if any log's size is unknown.
    let log_total_size = logs
        .iter()
        .map(|s| s.size)
        .try_fold(0u64, |acc, s| s.map(|v| acc + v));
    Ok(SqlRestoreWindow {
        full_points: fulls
            .into_iter()
            .map(|s| pbsgui_ipc::SqlFullPoint {
                backup_time: s.backup_time,
                size: s.size,
            })
            .collect(),
        pit_earliest,
        pit_latest,
        log_count: logs.len() as u32,
        log_total_size,
    })
}

#[allow(clippy::too_many_arguments)]
async fn restore_sql(
    store: Arc<JobStore>,
    job_id: String,
    database: String,
    target_database: String,
    point: SqlRestorePoint,
    target_connection_id: Option<String>,
    restore_credentials: Option<pbsgui_ipc::SqlTemporaryCredentials>,
    mut responder: Responder,
) {
    let _ = responder
        .send(&Reply::Accepted {
            job_id: database.clone(),
            run_id: None,
            started: None,
        })
        .await;
    let result = run_restore_sql(
        &store,
        &job_id,
        &database,
        &target_database,
        point,
        target_connection_id.as_deref(),
        restore_credentials,
        &mut responder,
    )
    .await;
    let reply = match result {
        Ok(message) => Reply::Finished {
            success: true,
            message,
        },
        Err(e) => Reply::Finished {
            success: false,
            message: format!("{e:#}"),
        },
    };
    let _ = responder.send(&reply).await;
}

#[allow(clippy::too_many_arguments)]
async fn run_restore_sql(
    store: &JobStore,
    job_id: &str,
    database: &str,
    target_database: &str,
    point: SqlRestorePoint,
    target_connection_id: Option<&str>,
    restore_credentials: Option<pbsgui_ipc::SqlTemporaryCredentials>,
    responder: &mut Responder,
) -> anyhow::Result<String> {
    let mut ctx = sql_job_pbs(store, job_id)?;
    let credentials=restore_credentials.context("Separate temporary elevated SQL restore credentials are required; the backup login will not be reused")?;
    anyhow::ensure!(!matches!(credentials.auth,SqlAuth::Integrated),"Supply explicit SQL or Windows restore credentials; the engine service identity is not an elevated restore credential");
    // Restore into a different instance: swap the SQL side of the context for the
    // chosen saved connection (its secret from the credential store), keeping the
    // PBS source (repo, backup id, encryption key) from the job. Cross-instance is
    // detected by a differing server/port, which forces the files to relocate to
    // the target's default directories (the source's paths may not exist there).
    let mut cross_instance = false;
    if let Some(tid) = target_connection_id {
        let target = connstore::sql_connections()
            .get(tid)
            .ok_or_else(|| anyhow::anyhow!("no such target SQL connection: {tid}"))?;
        cross_instance =
            !target.server.eq_ignore_ascii_case(&ctx.conn.server) || target.port != ctx.conn.port;
        if cross_instance {
            let _ = responder
                .send(&Reply::Log {
                    line: format!("restoring into {} (a different instance)", target.server),
                })
                .await;
        }
        ctx.conn = target;
    }
    ctx.conn.auth = credentials.auth;
    ctx.password = credentials.password;
    preflight_restore_target(&ctx.conn, ctx.password.as_deref()).await?;
    match point {
        SqlRestorePoint::Full { backup_time } => {
            run_restore_full(
                &ctx,
                database,
                target_database,
                backup_time,
                cross_instance,
                responder,
            )
            .await
        }
        SqlRestorePoint::PointInTime { unix_time } => {
            run_restore_pit(
                &ctx,
                database,
                target_database,
                unix_time,
                cross_instance,
                responder,
            )
            .await
        }
    }
}

/// Confirm the target instance is reachable and the connection is sysadmin (VDI
/// restore requires it), so a cross-instance restore fails up front with a clear
/// message instead of part-way through the stream.
async fn preflight_restore_target(
    conn: &pbsgui_ipc::SqlConnection,
    password: Option<&str>,
) -> anyhow::Result<()> {
    let mut client = crate::sql::probe::connect(
        &conn.server,
        conn.port,
        &conn.auth,
        password,
        conn.trust_server_certificate.as_ref(),
    )
    .await
    .with_context(|| format!("cannot reach the target SQL Server {}", conn.server))?;
    let is_sysadmin = client
        .simple_query("SELECT IS_SRVROLEMEMBER('sysadmin')")
        .await?
        .into_row()
        .await?
        .and_then(|r| r.get::<i32, _>(0))
        == Some(1);
    if !is_sysadmin {
        anyhow::bail!(
            "the target connection to {} is not a sysadmin, which VDI restore requires",
            conn.server
        );
    }
    Ok(())
}

/// Restore one full snapshot (no log replay).
async fn run_restore_full(
    ctx: &SqlJobPbs,
    database: &str,
    target_database: &str,
    backup_time: i64,
    cross_instance: bool,
    responder: &mut Responder,
) -> anyhow::Result<String> {
    let (group, archive) =
        backup::sql_group_and_archive(&ctx.backup_id, database, SqlBackupType::Full);
    // Relocate the files when renaming OR restoring into a different instance (the
    // source's physical paths may not exist on the target). Relocation needs the
    // file list captured at backup time; when it is present (or no relocation is
    // needed) the restore streams straight into SQL Server, else it falls back to a
    // buffered restore that reads the file list from the downloaded image.
    let new_name = !database.eq_ignore_ascii_case(target_database);
    let relocate = new_name || cross_instance;
    let files = if relocate {
        download_sql_meta(ctx, &group, backup_time)
            .await
            .map(|m| m.files)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let _ = responder
        .send(&Reply::Log {
            line: format!("restoring as [{target_database}] (overwrites it if it exists)"),
        })
        .await;
    let relay_agent = ctx.conn.relay_agent.as_deref();
    if !relocate || !files.is_empty() {
        let _ = responder
            .send(&Reply::Log {
                line: "streaming the restore from PBS into SQL Server".to_string(),
            })
            .await;
        let pbs = SessionParams::from_repository(
            &ctx.repo,
            ctx.secret.clone(),
            &ctx.fingerprint,
            SQL_BACKUP_TYPE,
            &group,
            backup_time,
        )?;
        crate::sql::vdi::restore_database_streamed(
            &ctx.conn.server,
            ctx.conn.port,
            &ctx.conn.auth,
            ctx.password.as_deref(),
            ctx.conn.trust_server_certificate.as_ref(),
            database,
            target_database,
            relay_agent,
            &pbs,
            &archive,
            ctx.crypt.clone(),
            &files,
            cross_instance,
        )
        .await?;
    } else if relay_agent.is_some() {
        // The buffered fallback runs the VDI device locally, which a relay
        // connection cannot do (the device must be on the SQL host). This only
        // bites a pre-file-list snapshot restored to a new name or instance.
        anyhow::bail!(
            "this snapshot predates the stored file list, so a renamed or cross-instance \
             restore over the relay is not possible; restore it under its original name, or \
             run the restore from pbsgui installed on the SQL host"
        );
    } else {
        let _ = responder
            .send(&Reply::Log {
                line: "older backup without a stored file list; using a buffered restore"
                    .to_string(),
            })
            .await;
        let image = download_sql_image(ctx, &group, &archive, backup_time).await?;
        crate::sql::vdi::restore_database_from_image(
            &ctx.conn.server,
            ctx.conn.port,
            &ctx.conn.auth,
            ctx.password.as_deref(),
            ctx.conn.trust_server_certificate.as_ref(),
            database,
            target_database,
            image,
            cross_instance,
        )
        .await?;
    }
    Ok(format!("restored {database} as {target_database}"))
}

/// Restore to a point in time: the covering full plus its log chain, trimmed to
/// `target_unix` with STOPAT.
async fn run_restore_pit(
    ctx: &SqlJobPbs,
    database: &str,
    target_database: &str,
    target_unix: i64,
    cross_instance: bool,
    responder: &mut Responder,
) -> anyhow::Result<String> {
    use crate::sql::backupmeta;

    let (full_group, archive) =
        backup::sql_group_and_archive(&ctx.backup_id, database, SqlBackupType::Full);
    let (log_group, _) =
        backup::sql_group_and_archive(&ctx.backup_id, database, SqlBackupType::Log);

    let _ = responder
        .send(&Reply::Log {
            line: "reading the backup chain".to_string(),
        })
        .await;
    let items = read_chain_items(ctx, &[full_group.as_str(), log_group.as_str()]).await?;

    let chain = backupmeta::select_chain(&items, target_unix);
    if chain.is_empty() {
        anyhow::bail!("no full backup covers that time; pick a later restore point");
    }
    ensure_chain_reaches(&chain, target_unix)?;
    let _ = responder
        .send(&Reply::Log {
            line: format!(
                "restoring 1 full + {} log backup(s) to the chosen point",
                chain.len() - 1
            ),
        })
        .await;

    // Relocation (needed when renaming or restoring into a different instance)
    // uses the full's file list captured at backup time, so no second read of the
    // backup is needed. Stream when the list is present or no relocation is needed;
    // otherwise fall back to a buffered restore that reads the list from the image.
    let new_name = !database.eq_ignore_ascii_case(target_database);
    let relocate = new_name || cross_instance;
    let full_files = chain
        .iter()
        .find(|c| !c.meta.is_log())
        .map(|c| c.meta.files.clone())
        .unwrap_or_default();

    let relay_agent = ctx.conn.relay_agent.as_deref();
    if !relocate || !full_files.is_empty() {
        let _ = responder
            .send(&Reply::Log {
                line: "streaming the restore from PBS into SQL Server".to_string(),
            })
            .await;
        let mut steps: Vec<(bool, SessionParams, String)> = Vec::new();
        for item in &chain {
            let group = if item.meta.is_log() {
                &log_group
            } else {
                &full_group
            };
            let pbs = SessionParams::from_repository(
                &ctx.repo,
                ctx.secret.clone(),
                &ctx.fingerprint,
                SQL_BACKUP_TYPE,
                group,
                item.snapshot_time,
            )?;
            steps.push((item.meta.is_log(), pbs, archive.clone()));
        }
        crate::sql::vdi::restore_chain_streamed(
            &ctx.conn.server,
            ctx.conn.port,
            &ctx.conn.auth,
            ctx.password.as_deref(),
            ctx.conn.trust_server_certificate.as_ref(),
            database,
            target_database,
            relay_agent,
            steps,
            ctx.crypt.clone(),
            &full_files,
            target_unix,
            cross_instance,
        )
        .await?;
    } else if relay_agent.is_some() {
        anyhow::bail!(
            "this chain predates the stored file list, so a renamed or cross-instance \
             point-in-time restore over the relay is not possible; restore it under its \
             original name, or run the restore from pbsgui installed on the SQL host"
        );
    } else {
        let _ = responder
            .send(&Reply::Log {
                line: "older backup without a stored file list; using a buffered restore"
                    .to_string(),
            })
            .await;
        // Download each image in apply order (full first); memory holds one chain.
        let mut steps: Vec<(bool, Vec<u8>)> = Vec::new();
        for item in &chain {
            let group = if item.meta.is_log() {
                &log_group
            } else {
                &full_group
            };
            let image = download_sql_image(ctx, group, &archive, item.snapshot_time).await?;
            steps.push((item.meta.is_log(), image));
        }
        crate::sql::vdi::restore_chain(
            &ctx.conn.server,
            ctx.conn.port,
            &ctx.conn.auth,
            ctx.password.as_deref(),
            ctx.conn.trust_server_certificate.as_ref(),
            database,
            target_database,
            steps,
            target_unix,
            cross_instance,
        )
        .await?;
    }
    Ok(format!(
        "restored {database} as {target_database} to the chosen point in time"
    ))
}

/// Download one SQL snapshot's archive image from PBS.
async fn download_sql_image(
    ctx: &SqlJobPbs,
    group: &str,
    archive: &str,
    backup_time: i64,
) -> anyhow::Result<Vec<u8>> {
    let params = SessionParams::from_repository(
        &ctx.repo,
        ctx.secret.clone(),
        &ctx.fingerprint,
        SQL_BACKUP_TYPE,
        group,
        backup_time,
    )?;
    let mut reader = ReaderClient::connect(&params).await?;
    Ok(reader
        .restore_dynamic_archive(archive, ctx.crypt.as_ref())
        .await?)
}

/// Stream one SQL snapshot's native backup stream from PBS straight to `final_path`
/// (decrypted and decompressed), without holding the whole image in memory. Writes
/// to a `.partial` file and renames it into place on success, so an interrupted
/// download never leaves a file that looks like a complete backup. Returns the
/// bytes written.
async fn download_sql_image_to_file(
    ctx: &SqlJobPbs,
    group: &str,
    archive: &str,
    backup_time: i64,
    final_path: &std::path::Path,
) -> anyhow::Result<u64> {
    if final_path.exists() {
        anyhow::bail!("{} already exists", final_path.display());
    }
    let params = SessionParams::from_repository(
        &ctx.repo,
        ctx.secret.clone(),
        &ctx.fingerprint,
        SQL_BACKUP_TYPE,
        group,
        backup_time,
    )?;
    stream_sql_image(&params, ctx.crypt.as_ref(), archive, final_path).await
}

async fn stream_sql_image(
    params: &SessionParams,
    crypt: Option<&CryptConfig>,
    archive: &str,
    final_path: &std::path::Path,
) -> anyhow::Result<u64> {
    anyhow::ensure!(
        !final_path.exists(),
        "{} already exists",
        final_path.display()
    );
    let mut reader = ReaderClient::connect(params).await?;
    let mut tmp = final_path.as_os_str().to_owned();
    tmp.push(".partial");
    let tmp_path = std::path::PathBuf::from(tmp);
    let file = tokio::fs::File::create_new(&tmp_path)
        .await
        .map_err(|e| anyhow::anyhow!("creating {}: {e}", tmp_path.display()))?;
    let mut writer = tokio::io::BufWriter::new(file);

    let streamed = reader
        .restore_dynamic_archive_to_writer(archive, crypt, &mut writer)
        .await;
    // Close the file (flush the buffer) before renaming or removing it; Windows will
    // not rename or delete a file that is still open.
    let flushed = tokio::io::AsyncWriteExt::flush(&mut writer).await;
    drop(writer);

    let bytes = match (streamed, flushed) {
        (Ok(bytes), Ok(())) => bytes,
        (Err(e), _) => {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(e.into());
        }
        (Ok(_), Err(e)) => {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(anyhow::anyhow!("writing {}: {e}", tmp_path.display()));
        }
    };
    tokio::fs::rename(&tmp_path, final_path)
        .await
        .map_err(|e| anyhow::anyhow!("finalising {}: {e}", final_path.display()))?;
    Ok(bytes)
}

/// Download and parse one SQL snapshot's chain-metadata blob. A connect,
/// download, or parse failure propagates as an error so a transient fault aborts
/// the restore rather than silently dropping the snapshot from the chain. Call
/// only for snapshots that actually carry the blob (see [`read_chain_items`]).
async fn download_sql_meta(
    ctx: &SqlJobPbs,
    group: &str,
    backup_time: i64,
) -> anyhow::Result<crate::sql::backupmeta::SqlBackupMeta> {
    let params = SessionParams::from_repository(
        &ctx.repo,
        ctx.secret.clone(),
        &ctx.fingerprint,
        SQL_BACKUP_TYPE,
        group,
        backup_time,
    )?;
    let mut reader = ReaderClient::connect(&params).await?;
    let bytes = reader
        .download_blob(crate::sql::backupmeta::META_BLOB_NAME, ctx.crypt.as_ref())
        .await?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// List the snapshots in each group and load every one that carries chain
/// metadata, returning the candidates for [`backupmeta::select_chain`].
///
/// A snapshot with no metadata blob predates point-in-time support and cannot be
/// placed in a chain, so it is skipped. But a snapshot that *has* the blob whose
/// metadata cannot be read is a hard error: silently dropping it could shorten the
/// chain and restore to an earlier point than asked for, so the whole restore
/// aborts instead. A failure to list a group is likewise an error, not an empty
/// group.
async fn read_chain_items(
    ctx: &SqlJobPbs,
    groups: &[&str],
) -> anyhow::Result<Vec<crate::sql::backupmeta::ChainItem>> {
    use crate::sql::backupmeta::{ChainItem, META_BLOB_NAME};

    let api = ApiClient::from_repository(&ctx.repo, ctx.secret.clone(), &ctx.fingerprint)?;
    let ns = ctx.repo.namespace.as_deref();
    let mut items: Vec<ChainItem> = Vec::new();
    for &group in groups {
        let snaps = api
            .list_snapshots(&ctx.repo.datastore, ns, SQL_BACKUP_TYPE, group)
            .await
            .with_context(|| format!("listing snapshots in {group}"))?;
        for s in snaps {
            // A snapshot from before point-in-time support carries no metadata
            // blob; it cannot be ordered into a chain, so skip it.
            if !s.files.iter().any(|f| f.filename == META_BLOB_NAME) {
                continue;
            }
            let meta = download_sql_meta(ctx, group, s.backup_time)
                .await
                .with_context(|| {
                    format!(
                        "reading backup metadata for the snapshot at {}",
                        s.backup_time
                    )
                })?;
            items.push(ChainItem {
                snapshot_time: s.backup_time,
                meta,
            });
        }
    }
    Ok(items)
}

/// Refuse if the assembled chain does not reach `target_unix`. A chain recovers
/// only as far as its newest backup's finish time; if that is before the requested
/// moment the log backups needed to reach it are missing or could not be read, and
/// restoring would silently stop short of what the user asked for.
fn ensure_chain_reaches(
    chain: &[crate::sql::backupmeta::ChainItem],
    target_unix: i64,
) -> anyhow::Result<()> {
    if crate::sql::backupmeta::chain_covers(chain, target_unix) {
        return Ok(());
    }
    let reached = chain
        .last()
        .map(|c| c.meta.backup_time)
        .unwrap_or(target_unix);
    anyhow::bail!(
        "the backup chain only reaches {}, short of the chosen point {}; the log \
         backups needed to reach it are missing or could not be read",
        fmt_unix(reached),
        fmt_unix(target_unix),
    );
}

/// Format a unix timestamp as a readable UTC instant for user-facing messages.
fn fmt_unix(t: i64) -> String {
    jiff::Timestamp::from_second(t)
        .map(|d| d.strftime("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|_| t.to_string())
}

async fn restore_sql_to_file(
    store: Arc<JobStore>,
    job_id: String,
    database: String,
    point: SqlRestorePoint,
    destination: String,
    dest_credentials: Option<pbsgui_ipc::DestCredentials>,
    mut responder: Responder,
) {
    let _ = responder
        .send(&Reply::Accepted {
            job_id: database.clone(),
            run_id: None,
            started: None,
        })
        .await;
    let result = run_restore_sql_to_file(
        &store,
        &job_id,
        &database,
        point,
        &destination,
        dest_credentials.as_ref(),
        &mut responder,
    )
    .await;
    let reply = match result {
        Ok(message) => Reply::Finished {
            success: true,
            message,
        },
        Err(e) => Reply::Finished {
            success: false,
            message: format!("{e:#}"),
        },
    };
    let _ = responder.send(&reply).await;
}

/// Restore SQL snapshots from PBS to native backup files in a folder, without
/// touching SQL Server. The stored archive is the native backup stream, so this is
/// just a download (decrypted and decompressed) written to disk.
async fn run_restore_sql_to_file(
    store: &JobStore,
    job_id: &str,
    database: &str,
    point: SqlRestorePoint,
    destination: &str,
    dest_credentials: Option<&pbsgui_ipc::DestCredentials>,
    responder: &mut Responder,
) -> anyhow::Result<String> {
    let ctx = sql_job_pbs(store, job_id)?;
    // Connect to the destination share (if credentials were given) and confirm the
    // folder is reachable and writable, with a clear error if not. The connection
    // is held for the whole restore and dropped (disconnected) when this returns.
    let _dest_conn = netdest::prepare_destination(destination, dest_credentials)?;
    let dir = std::path::Path::new(destination);
    match point {
        SqlRestorePoint::Full { backup_time } => {
            export_sql_full(&ctx, database, backup_time, dir, responder).await
        }
        SqlRestorePoint::PointInTime { unix_time } => {
            export_sql_chain(&ctx, database, unix_time, dir, responder).await
        }
    }
}

/// Write one full snapshot's native backup stream to a `.bak` in `dir`.
async fn export_sql_full(
    ctx: &SqlJobPbs,
    database: &str,
    backup_time: i64,
    dir: &std::path::Path,
    responder: &mut Responder,
) -> anyhow::Result<String> {
    let (group, archive) =
        backup::sql_group_and_archive(&ctx.backup_id, database, SqlBackupType::Full);
    let name = format!(
        "{}-{}.bak",
        sanitize_filename(database),
        file_stamp(backup_time)
    );
    let path = dir.join(&name);
    let _ = responder
        .send(&Reply::Log {
            line: format!("downloading the full backup from PBS to {name}"),
        })
        .await;
    let size = download_sql_image_to_file(ctx, &group, &archive, backup_time, &path).await?;
    let _ = responder
        .send(&Reply::Log {
            line: format!("wrote {name} ({})", human_size(size)),
        })
        .await;
    Ok(format!("saved {database} to {}", path.display()))
}

/// Write the covering full plus the log chain up to `target_unix` as native files
/// (`.bak` + `.trn`), plus a steps file describing the manual `RESTORE` replay.
async fn export_sql_chain(
    ctx: &SqlJobPbs,
    database: &str,
    target_unix: i64,
    dir: &std::path::Path,
    responder: &mut Responder,
) -> anyhow::Result<String> {
    use crate::sql::backupmeta;

    let (full_group, archive) =
        backup::sql_group_and_archive(&ctx.backup_id, database, SqlBackupType::Full);
    let (log_group, _) =
        backup::sql_group_and_archive(&ctx.backup_id, database, SqlBackupType::Log);

    let _ = responder
        .send(&Reply::Log {
            line: "reading the backup chain".to_string(),
        })
        .await;
    let items = read_chain_items(ctx, &[full_group.as_str(), log_group.as_str()]).await?;

    let chain = backupmeta::select_chain(&items, target_unix);
    if chain.is_empty() {
        anyhow::bail!("no full backup covers that time; pick a later restore point");
    }
    ensure_chain_reaches(&chain, target_unix)?;
    let _ = responder
        .send(&Reply::Log {
            line: format!(
                "saving 1 full + {} log backup(s) to the chosen point",
                chain.len() - 1
            ),
        })
        .await;

    // Download and write each in apply order; the index-prefixed names sort to the
    // replay order. Each archive streams straight to its file, so only one chunk is
    // ever held in memory (a multi-hundred-GB database exports without buffering).
    let mut files: Vec<(String, bool)> = Vec::new();
    for (i, item) in chain.iter().enumerate() {
        let is_log = item.meta.is_log();
        let group = if is_log { &log_group } else { &full_group };
        let name = format!(
            "{}-{:02}-{}-{}.{}",
            sanitize_filename(database),
            i + 1,
            if is_log { "LOG" } else { "FULL" },
            file_stamp(item.snapshot_time),
            if is_log { "trn" } else { "bak" },
        );
        let size =
            download_sql_image_to_file(ctx, group, &archive, item.snapshot_time, &dir.join(&name))
                .await?;
        let _ = responder
            .send(&Reply::Log {
                line: format!("wrote {name} ({})", human_size(size)),
            })
            .await;
        files.push((name, is_log));
    }

    let steps = build_restore_steps(database, &files, target_unix);
    let steps_name = format!("{}-RESTORE-STEPS.txt", sanitize_filename(database));
    write_export_file(&dir.join(&steps_name), steps.into_bytes()).await?;
    let _ = responder
        .send(&Reply::Log {
            line: format!("wrote {steps_name}"),
        })
        .await;

    Ok(format!(
        "saved {} file(s) for {database} to {}",
        files.len() + 1,
        dir.display()
    ))
}

/// Write `bytes` to `path`, refusing to overwrite an existing file (an export
/// never clobbers). Blocking file I/O runs on the blocking pool.
async fn write_export_file(path: &std::path::Path, bytes: Vec<u8>) -> anyhow::Result<()> {
    use std::io::Write as _;
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| anyhow::anyhow!("creating {}: {e}", path.display()))?;
        f.write_all(&bytes)
            .map_err(|e| anyhow::anyhow!("writing {}: {e}", path.display()))?;
        Ok(())
    })
    .await
    .map_err(|e| anyhow::anyhow!("file write task failed: {e}"))?
}

/// A UTC timestamp for a backup file name, e.g. `20260624T020000Z`.
fn file_stamp(unix: i64) -> String {
    jiff::Timestamp::from_second(unix)
        .map(|d| d.strftime("%Y%m%dT%H%M%SZ").to_string())
        .unwrap_or_else(|_| unix.to_string())
}

/// Keep only filename-safe characters (so a database name is a valid file stem).
fn sanitize_filename(value: &str) -> String {
    let s: String = value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        "database".to_string()
    } else {
        s
    }
}

/// A short human-readable byte size for the progress log.
fn human_size(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

/// Build the manual-restore steps text (CRLF, for Windows) accompanying an
/// exported chain: the ordered `RESTORE DATABASE`/`RESTORE LOG` statements.
fn build_restore_steps(database: &str, files: &[(String, bool)], target_unix: i64) -> String {
    let target = jiff::Timestamp::from_second(target_unix)
        .map(|d| d.strftime("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|_| target_unix.to_string());
    let full = files
        .iter()
        .find(|(_, is_log)| !*is_log)
        .map(|(n, _)| n.as_str())
        .unwrap_or("<full>.bak");
    let logs: Vec<&str> = files
        .iter()
        .filter(|(_, is_log)| *is_log)
        .map(|(n, _)| n.as_str())
        .collect();

    let mut lines: Vec<String> = vec![
        format!("SQL Server restore steps for \"{database}\""),
        "Exported from Proxmox Backup Server by pbsgui. These are native SQL Server".to_string(),
        "backup files; restore them on any SQL Server with the statements below, run".to_string(),
        "in order (SQL Server Management Studio or sqlcmd).".to_string(),
        String::new(),
        "Before running:".to_string(),
        "  - Change [RestoredDB] to the database name you want.".to_string(),
        "  - Prefix each file name with the full path to this folder.".to_string(),
    ];
    if !logs.is_empty() {
        lines.push(format!(
            "  - Recovering to {target} (UTC). STOPAT below uses the SERVER's local"
        ));
        lines.push("    time, so adjust it to your server's timezone.".to_string());
    }
    lines.push(String::new());

    let mut n = 1;
    if logs.is_empty() {
        lines.push(format!(
            "{n}) RESTORE DATABASE [RestoredDB] FROM DISK = N'{full}'"
        ));
        lines.push("       WITH REPLACE, RECOVERY;".to_string());
    } else {
        lines.push(format!(
            "{n}) RESTORE DATABASE [RestoredDB] FROM DISK = N'{full}'"
        ));
        lines.push("       WITH REPLACE, NORECOVERY;".to_string());
        for (i, log) in logs.iter().enumerate() {
            n += 1;
            lines.push(format!(
                "{n}) RESTORE LOG [RestoredDB] FROM DISK = N'{log}'"
            ));
            if i + 1 == logs.len() {
                lines.push(format!("       WITH STOPAT = N'{target}', RECOVERY;"));
            } else {
                lines.push("       WITH NORECOVERY;".to_string());
            }
        }
    }
    lines.push(String::new());
    lines.join("\r\n")
}

/// The PBS connection details for browsing/restoring a job's snapshots.
/// Browse and restore currently support file backups to a PBS server.
struct PbsContext {
    repo: Repository,
    secret: String,
    fingerprint: String,
    backup_id: String,
    /// The job's encryption key, when it is an encrypted job (for transparent
    /// decryption on browse/restore).
    crypt: Option<CryptConfig>,
}

fn job_pbs_context(store: &JobStore, job_id: &str) -> anyhow::Result<PbsContext> {
    let job = store
        .get(job_id)
        .ok_or_else(|| anyhow::anyhow!("no such job: {job_id}"))?;
    if !matches!(
        job.source,
        pbsgui_ipc::JobSource::Files { .. } | pbsgui_ipc::JobSource::Configuration
    ) {
        anyhow::bail!("browsing and restore are only available for file backups for now");
    }
    // Load any stored key regardless of the current `encrypted` flag (see
    // `sql_job_pbs`); plaintext blobs still decode without using it.
    let crypt = enckey::load_config(&job.id)?;
    let (server_id, backup_id) = match &job.destination {
        pbsgui_ipc::JobDestination::Pbs {
            server_id,
            backup_id,
        } => (server_id.clone(), backup_id.clone()),
        pbsgui_ipc::JobDestination::Folder { .. } => {
            anyhow::bail!("this job backs up to a folder, not PBS")
        }
    };
    let server = connstore::pbs_servers()
        .get(&server_id)
        .ok_or_else(|| anyhow::anyhow!("the job's PBS server no longer exists"))?;
    let secret = secrets::get(&connstore::pbs_secret_key(&server_id))?
        .ok_or_else(|| anyhow::anyhow!("no saved secret for the PBS server"))?;
    let repo: Repository = server.repository.parse()?;
    Ok(PbsContext {
        repo,
        secret,
        fingerprint: server.fingerprint,
        backup_id,
        crypt,
    })
}

async fn list_snapshots(store: &JobStore, job_id: &str) -> anyhow::Result<Vec<SnapshotInfo>> {
    let ctx = job_pbs_context(store, job_id)?;
    let api = ApiClient::from_repository(&ctx.repo, ctx.secret, &ctx.fingerprint)?;
    let snapshots = api
        .list_snapshots(
            &ctx.repo.datastore,
            ctx.repo.namespace.as_deref(),
            BACKUP_TYPE,
            &ctx.backup_id,
        )
        .await?;
    Ok(snapshots
        .into_iter()
        .map(|s| SnapshotInfo {
            backup_time: s.backup_time,
            size: s.size,
        })
        .collect())
}

async fn list_files(
    store: &JobStore,
    job_id: &str,
    backup_time: i64,
) -> anyhow::Result<Vec<FileInfo>> {
    let ctx = job_pbs_context(store, job_id)?;
    list_snapshot_tar(&ctx, backup_time).await
}

async fn list_snapshot_tar(ctx: &PbsContext, backup_time: i64) -> anyhow::Result<Vec<FileInfo>> {
    let params = SessionParams::from_repository(
        &ctx.repo,
        ctx.secret.clone(),
        &ctx.fingerprint,
        BACKUP_TYPE,
        &ctx.backup_id,
        backup_time,
    )?;
    let mut reader = ReaderClient::connect(&params).await?;
    // Prefer the small catalog blob; fall back to listing the full archive for
    // snapshots made before the catalog existed.
    match reader
        .download_blob("catalog.json.blob", ctx.crypt.as_ref())
        .await
    {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(_) => {
            let archive = reader
                .restore_dynamic_archive(ARCHIVE_NAME, ctx.crypt.as_ref())
                .await?;
            restore::list_tar(&archive)
        }
    }
}

async fn restore_job(
    store: Arc<JobStore>,
    job_id: String,
    backup_time: i64,
    files: Option<Vec<String>>,
    destination: String,
    dest_credentials: Option<pbsgui_ipc::DestCredentials>,
    mut responder: Responder,
) {
    let ctx = match job_pbs_context(&store, &job_id) {
        Ok(ctx) => ctx,
        Err(e) => {
            let _ = responder
                .send(&Reply::Error {
                    message: e.to_string(),
                })
                .await;
            return;
        }
    };

    let _ = responder
        .send(&Reply::Accepted {
            job_id: job_id.clone(),
            run_id: None,
            started: None,
        })
        .await;

    let result = run_restore(
        &ctx,
        backup_time,
        files,
        &destination,
        dest_credentials.as_ref(),
        &mut responder,
    )
    .await;
    let reply = match result {
        Ok(message) => Reply::Finished {
            success: true,
            message,
        },
        Err(e) => Reply::Finished {
            success: false,
            message: e.to_string(),
        },
    };
    let _ = responder.send(&reply).await;
}

async fn run_restore(
    ctx: &PbsContext,
    backup_time: i64,
    files: Option<Vec<String>>,
    destination: &str,
    dest_credentials: Option<&pbsgui_ipc::DestCredentials>,
    responder: &mut Responder,
) -> anyhow::Result<String> {
    // Connect to the destination share (if credentials were given) and confirm the
    // folder is reachable and writable, before downloading anything. Held for the
    // whole restore; dropped (disconnected) when this returns.
    let _dest_conn = netdest::prepare_destination(destination, dest_credentials)?;

    let params = SessionParams::from_repository(
        &ctx.repo,
        ctx.secret.clone(),
        &ctx.fingerprint,
        BACKUP_TYPE,
        &ctx.backup_id,
        backup_time,
    )?;

    let _ = responder
        .send(&Reply::Log {
            line: "connecting to PBS".to_string(),
        })
        .await;
    let mut reader = ReaderClient::connect(&params).await?;

    let _ = responder
        .send(&Reply::Log {
            line: "downloading archive".to_string(),
        })
        .await;
    let bytes = reader
        .restore_dynamic_archive(ARCHIVE_NAME, ctx.crypt.as_ref())
        .await?;
    let _ = responder
        .send(&Reply::Progress {
            fraction: 0.5,
            message: format!("downloaded {} bytes", bytes.len()),
        })
        .await;

    let selected: Option<HashSet<String>> = files.map(|v| v.into_iter().collect());
    let dest = std::path::PathBuf::from(destination);
    let _ = responder
        .send(&Reply::Log {
            line: format!("extracting to {}", dest.display()),
        })
        .await;

    let count =
        tokio::task::spawn_blocking(move || restore::extract(&bytes, selected.as_ref(), &dest))
            .await
            .map_err(|e| anyhow::anyhow!("extract task failed: {e}"))??;

    let _ = responder
        .send(&Reply::Progress {
            fraction: 1.0,
            message: "done".to_string(),
        })
        .await;
    Ok(format!("restored {count} file(s)"))
}

async fn run_job(store: Arc<JobStore>, id: String, mut responder: Responder) {
    let Some(job) = store.get(&id) else {
        let _ = responder
            .send(&Reply::Error {
                message: format!("no such job: {id}"),
            })
            .await;
        return;
    };

    let _ = responder
        .send(&Reply::Accepted {
            job_id: id.clone(),
            run_id: None,
            started: None,
        })
        .await;

    let (tx, mut rx) = mpsc::channel::<Reply>(64);
    let job_for_run = job.clone();
    let run = tokio::spawn(async move { backup::run_job(&job_for_run, tx).await });

    // Forward progress to the GUI. If it disconnects mid-run (e.g. it was closed),
    // stop forwarding but keep draining the channel: the backup task pushes onto a
    // bounded channel, so abandoning the receiver would block it forever and hang
    // run.await. Draining to completion lets the run finish and be recorded, the
    // same as a scheduled run with no GUI attached.
    let mut forward = true;
    let mut run_id = None;
    let mut run = run;
    // The task's result ends observation even if an old progress sender survives.
    let result = loop {
        tokio::select! {
            biased;
            result=&mut run=>break result,
            reply=rx.recv()=>match reply {
                Some(reply)=>{
                    if let Reply::Accepted {run_id:Some(id),..}=&reply {run_id=Some(id.clone());}
                    if forward && tokio::time::timeout(Duration::from_secs(2),responder.send(&reply)).await.map_or(true,|r|r.is_err()) {forward=false;}
                }
                None=>break run.await,
            }
        }
    };
    while let Ok(reply) = rx.try_recv() {
        if let Reply::Accepted {
            run_id: Some(id), ..
        } = &reply
        {
            run_id = Some(id.clone());
        }
        if forward
            && tokio::time::timeout(Duration::from_secs(2), responder.send(&reply))
                .await
                .map_or(true, |r| r.is_err())
        {
            forward = false;
        }
    }
    let (success, message, status, attempted) = match result {
        Ok(Ok(report)) => (
            report.success(),
            report.message.clone(),
            report.status(),
            report.attempted,
        ),
        // `{:#}` includes the full error chain (the SQL Server message lives there).
        Ok(Err(e)) => {
            let m = format!("{e:#}");
            (false, m.clone(), m, true)
        }
        Err(e) => {
            let m = format!("job task failed: {e}");
            (false, m.clone(), m, true)
        }
    };
    if attempted {
        let _ = store.record_run_with_id(&id, unix_now(), status, run_id);
        crate::updates::jobs_completed();
    }
    // Refresh the metrics textfile (no-op unless textfile mode is on).
    metrics::write_textfile(&store);
    let _ = responder.send(&Reply::Finished { success, message }).await;
}
