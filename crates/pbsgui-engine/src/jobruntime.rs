//! Duration summaries survive detailed-output cleanup. Estimates compare like runs.
use pbsgui_ipc::{Job, JobDestination, JobRunRecord, JobSource};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
pub fn kind(job: &Job, run: crate::backup::SqlRun) -> &'static str {
    match job.source {
        JobSource::Sql { .. } => {
            if matches!(run, crate::backup::SqlRun::Full) {
                "sql_full"
            } else {
                "sql_log"
            }
        }
        JobSource::Files { .. } => "files",
        JobSource::Configuration => "configuration",
    }
}
pub fn workload(job: &Job) -> String {
    let sql = if let JobSource::Sql { connection_id, .. } = &job.source {
        crate::connstore::sql_connections().get(connection_id).map(|c|json!({"server":c.server,"port":c.port,"method":c.backup_method,"fallback":c.fallback_to_staging}))
    } else {
        None
    };
    let repository = if let JobDestination::Pbs { server_id, .. } = &job.destination {
        crate::connstore::pbs_servers()
            .get(server_id)
            .map(|s| s.repository)
    } else {
        None
    };
    format!("{:x}",Sha256::digest(serde_json::to_vec(&json!({"source":job.source,"destination":job.destination,"sql":sql,"repository":repository,"encrypted":job.encrypted,"compress":job.compress})).unwrap_or_default()))
}
pub fn sql_phase_key(database: &str, stage: &str) -> String {
    format!("sql:{:x}:{stage}", Sha256::digest(database.as_bytes()))
}
pub fn phase_plan(job: &Job) -> Vec<pbsgui_ipc::JobPhaseTiming> {
    let mut plan = vec![("prepare".into(), "Preparation".into())];
    match &job.source {
        JobSource::Sql { databases, .. } => {
            for database in databases {
                for (stage, label) in [
                    ("backup", "Backup"),
                    ("verify", "Verification"),
                    ("commit", "Destination commit"),
                ] {
                    plan.push((
                        sql_phase_key(database, stage),
                        format!("{database}: {label}"),
                    ));
                }
            }
        }
        JobSource::Files { .. } => plan.extend([
            ("scan".into(), "Source scan".into()),
            ("archive".into(), "Archive and destination upload".into()),
        ]),
        JobSource::Configuration => plan.extend([
            ("export".into(), "Configuration export".into()),
            ("commit".into(), "Destination commit".into()),
        ]),
    }
    plan.push(("finalize".into(), "Finalize backup".into()));
    plan.into_iter()
        .map(|(key, name)| pbsgui_ipc::JobPhaseTiming {
            key,
            name,
            seconds: 0,
        })
        .collect()
}
pub fn enrich(view: &mut Value, history: &[JobRunRecord], now: i64) {
    if view["purged"] == true {
        if let Some(record) = history
            .iter()
            .find(|r| r.run_id.as_deref() == view["run_id"].as_str())
        {
            view["finished"] = record.finished.into();
            view["status"] = record.status.clone().into();
            if let Some(t) = &record.timing {
                view["started"] = t.started.into();
                view["backup_kind"] = t.backup_kind.clone().into();
                view["workload_key"] = t.workload_key.clone().into();
                view["success"] = t.success.into();
            } else {
                view["success"] =
                    (record.status == "ok" || record.status.starts_with("warning:")).into();
            }
        }
    }
    let started = view["started"].as_i64();
    let running = view["running"] == true;
    let end = if running {
        now
    } else {
        view["finished"].as_i64().unwrap_or(now)
    };
    let retained_duration = if !running {
        history
            .iter()
            .find(|r| r.run_id.as_deref() == view["run_id"].as_str())
            .and_then(|r| r.timing.as_ref())
            .map(|t| t.duration_seconds)
    } else {
        None
    };
    let elapsed = retained_duration.or_else(|| {
        if view["interrupted"] == true {
            None
        } else {
            started.map(|s| end.saturating_sub(s).max(0) as u64)
        }
    });
    let kind = view["backup_kind"].as_str().unwrap_or("").to_owned();
    let key = view["workload_key"].as_str().unwrap_or("").to_owned();
    let durations = history
        .iter()
        .filter(|r| r.run_id.as_deref() != view["run_id"].as_str())
        .filter_map(|r| r.timing.as_ref())
        .filter(|t| {
            t.success
                && (t.backup_committed
                    || matches!(
                        kind.as_str(),
                        "sql_restore"
                            | "file_restore"
                            | "sql_export"
                            | "remote_install"
                            | "relay_update"
                    ))
                && t.duration_seconds > 0
                && t.backup_kind == kind
                && t.workload_key == key
                && !key.is_empty()
        })
        .take(20)
        .map(|t| t.duration_seconds)
        .collect::<Vec<_>>();
    let average = if durations.is_empty() {
        None
    } else {
        Some(durations.iter().map(|n| *n as u128).sum::<u128>() / durations.len() as u128)
    }
    .map(|n| n.min(u64::MAX as u128) as u64);
    let remaining = if running {
        average
            .zip(elapsed)
            .and_then(|(avg, elapsed)| avg.checked_sub(elapsed).filter(|r| *r > 0))
    } else {
        None
    };
    let overrun = running
        && average
            .zip(elapsed)
            .is_some_and(|(avg, elapsed)| elapsed >= avg);
    let phase_key = view["phase"]["key"].as_str().unwrap_or("");
    let phase_elapsed = view["phase"]["started"]
        .as_i64()
        .filter(|n| *n > 0)
        .map(|s| end.saturating_sub(s).max(0) as u64);
    let samples = history
        .iter()
        .filter_map(|r| r.timing.as_ref())
        .filter(|t| {
            t.success
                && t.backup_committed
                && t.backup_kind == kind
                && t.workload_key == key
                && !key.is_empty()
        })
        .take(20)
        .filter_map(|t| {
            t.phases
                .iter()
                .find(|p| !phase_key.is_empty() && p.key == phase_key)
        })
        .map(|p| p.seconds)
        .collect::<Vec<_>>();
    let phase_average = if samples.is_empty() {
        None
    } else {
        Some((samples.iter().map(|n| u128::from(*n)).sum::<u128>() / samples.len() as u128) as u64)
    };
    view["phase"]["elapsed_seconds"] = phase_elapsed.into();
    view["phase"]["average_seconds"] = phase_average.into();
    view["phase"]["estimate_samples"] = samples.len().into();
    view["timing"] = json!({"elapsed_seconds":elapsed,"average_seconds":average,"remaining_seconds":remaining,"estimate_samples":durations.len(),"over_average":overrun,"estimated_finish":remaining.map(|n|now.saturating_add(n.min(i64::MAX as u64) as i64)),"backup_kind":kind});
    view["display"] = serde_json::to_value(crate::logging::display()).unwrap();
}
#[cfg(test)]
mod tests;
