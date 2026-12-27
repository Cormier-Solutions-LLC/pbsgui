//! Reports use retained run summaries; detailed-log cleanup never removes these measurements.
use anyhow::ensure;
use pbsgui_ipc::{Job, JobRunRecord};
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::Arc};
pub mod storage;
fn outcome(record: &JobRunRecord) -> &'static str {
    let status = record.status.to_ascii_lowercase();
    if status.starts_with("paused:") {
        "paused"
    } else if status.starts_with("cancelled") || status.starts_with("canceled") {
        "cancelled"
    } else if status.starts_with("deferred:") || status.starts_with("skipped:") {
        "skipped"
    } else if status.starts_with("warning:") {
        "warning"
    } else if status == "ok" {
        if record
            .timing
            .as_ref()
            .is_some_and(|t| t.success && !t.backup_committed)
        {
            "skipped"
        } else {
            "success"
        }
    } else {
        "failed"
    }
}
pub async fn view(
    store: Arc<crate::jobstore::JobStore>,
    days: u16,
    job: Option<String>,
    selected_outcome: Option<String>,
) -> anyhow::Result<Value> {
    ensure!(
        (1..=366).contains(&days),
        "Choose a report range from 1 to 366 days"
    );
    ensure!(
        selected_outcome.as_deref().is_none_or(|result| matches!(
            result,
            "success" | "warning" | "failed" | "cancelled" | "paused" | "skipped"
        )),
        "Choose a valid backup run outcome"
    );
    ensure!(store.load_error().is_none(), "The job store is unavailable");
    if let Some(id) = &job {
        ensure!(store.get(id).is_some(), "Job not found");
    }
    tokio::task::spawn_blocking(move || {
        let mut records = Vec::new();
        let mut errors = Vec::new();
        let mut jobs = store.list();
        match crate::jobmaintenance::archived() {
            Ok(archived) => jobs.extend(archived),
            Err(e) => errors.push(json!({"job":"Deleted jobs","error":format!("{e:#}")})),
        };
        for item in jobs
            .into_iter()
            .filter(|j| job.as_ref().is_none_or(|id| id == &j.id))
            .take(500)
        {
            match if store.get(&item.id).is_some() {
                store.history(&item.id)
            } else {
                store.archived_history(&item.id)
            } {
                Ok(history) => records.extend(history.into_iter().map(|run| (item.clone(), run))),
                Err(error) => errors.push(json!({"job":item.name,"error":format!("{error:#}")})),
            }
        }
        let mut report = aggregate(
            records,
            crate::config::unix_now(),
            days,
            selected_outcome.as_deref(),
        );
        report["errors"] = errors.into();
        Ok::<_, anyhow::Error>(report)
    })
    .await?
}
fn aggregate(
    records: Vec<(Job, JobRunRecord)>,
    now: i64,
    days: u16,
    selected_outcome: Option<&str>,
) -> Value {
    let from = now.saturating_sub(i64::from(days) * 86400);
    let mut rows = Vec::new();
    let mut counts = BTreeMap::<String, u64>::new();
    let mut phases = BTreeMap::<String, u64>::new();
    let mut daily = BTreeMap::<i64, Value>::new();
    let mut jobs = BTreeMap::<String, Value>::new();
    let (mut bytes, mut uploaded, mut stored, mut measured_sizes, mut durations, mut total_seconds) =
        (0u64, 0u64, 0u64, 0u64, 0u64, 0u128);
    let mut records = records
        .into_iter()
        .filter(|(_, run)| {
            run.finished >= from
                && run.finished <= now
                && selected_outcome.is_none_or(|selected| outcome(run) == selected)
        })
        .collect::<Vec<_>>();
    records.sort_by_key(|(_, r)| std::cmp::Reverse(r.finished));
    let truncated = records.len() > 10_000;
    for (job, run) in records.into_iter().take(10_000) {
        let result = outcome(&run);
        *counts.entry(result.into()).or_default() += 1;
        let duration = run.timing.as_ref().map(|t| t.duration_seconds);
        let size = run.timing.as_ref().and_then(|t| t.sizes.as_ref());
        if let Some(size) = size {
            measured_sizes += 1;
            bytes = bytes.saturating_add(size.bytes);
            uploaded = uploaded.saturating_add(size.uploaded_bytes);
            stored = stored.saturating_add(size.stored_bytes);
        }
        let comparable = run
            .timing
            .as_ref()
            .is_some_and(|t| t.success && t.backup_committed && !t.workload_key.is_empty());
        if comparable {
            if let Some(seconds) = duration {
                durations += 1;
                total_seconds += u128::from(seconds);
            }
        }
        let day = run.finished.div_euclid(86400) * 86400;
        let bucket = daily
            .entry(day)
            .or_insert_with(|| json!({"day":day,"runs":0,"failed":0,"bytes":0}));
        bucket["runs"] = (bucket["runs"].as_u64().unwrap_or(0) + 1).into();
        if result == "failed" {
            bucket["failed"] = (bucket["failed"].as_u64().unwrap_or(0) + 1).into();
        }
        if let Some(size) = size {
            bucket["bytes"] = bucket["bytes"]
                .as_u64()
                .unwrap_or(0)
                .saturating_add(size.bytes)
                .into();
        }
        let group=jobs.entry(job.id.clone()).or_insert_with(||json!({"job_id":job.id,"name":job.name,"runs":0,"failed":0,"bytes":0,"measured_sizes":0,"runtime_seconds":0,"measured_runtime":0}));
        group["runs"] = (group["runs"].as_u64().unwrap_or(0) + 1).into();
        if result == "failed" {
            group["failed"] = (group["failed"].as_u64().unwrap_or(0) + 1).into();
        }
        if let Some(size) = size {
            group["bytes"] = group["bytes"]
                .as_u64()
                .unwrap_or(0)
                .saturating_add(size.bytes)
                .into();
            group["measured_sizes"] = (group["measured_sizes"].as_u64().unwrap_or(0) + 1).into();
        }
        if let Some(duration) = duration {
            group["runtime_seconds"] = group["runtime_seconds"]
                .as_u64()
                .unwrap_or(0)
                .saturating_add(duration)
                .into();
            group["measured_runtime"] =
                (group["measured_runtime"].as_u64().unwrap_or(0) + 1).into();
        }
        let run_phases = run
            .timing
            .as_ref()
            .map(|t| t.phases.clone())
            .unwrap_or_default();
        for phase in &run_phases {
            let name = phase.name.clone();
            let value = phases.entry(name).or_default();
            *value = value.saturating_add(phase.seconds);
        }
        rows.push(json!({"job_id":job.id,"job":job.name,"run_id":run.run_id,"finished":run.finished,"outcome":result,"message":run.status,"duration_seconds":duration,"sizes":size,"phases":run_phases,"backup_kind":run.timing.as_ref().map(|t|t.backup_kind.as_str())}));
    }
    let average = if durations > 0 {
        Some((total_seconds / u128::from(durations)).min(u128::from(u64::MAX)) as u64)
    } else {
        None
    };
    json!({"generated_at":now,"from":from,"days":days,"truncated":truncated,"summary":{"runs":rows.len(),"outcomes":counts,"bytes":bytes,"uploaded_bytes":uploaded,"stored_bytes":stored,"measured_sizes":measured_sizes,"average_seconds":average,"average_samples":durations},"daily":daily.into_values().collect::<Vec<_>>(),"jobs":jobs.into_values().collect::<Vec<_>>(),"phases":phases.into_iter().map(|(name,seconds)|json!({"name":name,"seconds":seconds})).collect::<Vec<_>>(),"runs":rows,"coverage":"Sizes and phase breakdowns are recorded from RC28 onward; each run retains up to 32 measured phases. Older unavailable values are not zero. Existing history retains up to 100 outcomes per job. Daily buckets use UTC; timestamps are displayed in your browser timezone."})
}
#[cfg(test)]
mod tests;
