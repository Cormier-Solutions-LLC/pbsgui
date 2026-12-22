use super::*;
fn record(
    id: &str,
    kind: &str,
    key: &str,
    seconds: u64,
    success: bool,
    committed: bool,
) -> JobRunRecord {
    JobRunRecord {
        finished: 500,
        status: if success { "ok" } else { "SQL failure" }.into(),
        run_id: Some(id.into()),
        timing: Some(pbsgui_ipc::JobRunTiming {
            started: 1,
            duration_seconds: seconds,
            backup_kind: kind.into(),
            workload_key: key.into(),
            success,
            backup_committed: committed,
        }),
    }
}
#[test]
fn estimates_use_only_successful_committed_comparable_runs_and_never_claim_zero_remaining_after_overrun(
) {
    let history = vec![
        record("a", "sql_full", "same", 100, true, true),
        record("b", "sql_full", "same", 200, true, true),
        record("c", "sql_log", "same", 1, true, true),
        record("d", "sql_full", "other", 1, true, true),
        record("e", "sql_full", "same", 1000, false, true),
        record("f", "sql_full", "same", 1, true, false),
    ];
    let mut view = json!({"run_id":"current","started":100,"running":true,"backup_kind":"sql_full","workload_key":"same"});
    enrich(&mut view, &history, 150);
    assert_eq!(view["timing"]["average_seconds"], 150);
    assert_eq!(view["timing"]["estimate_samples"], 2);
    assert_eq!(view["timing"]["remaining_seconds"], 100);
    enrich(&mut view, &history, 300);
    assert_eq!(view["timing"]["remaining_seconds"], Value::Null);
    assert_eq!(view["timing"]["over_average"], true);
    view["running"] = false.into();
    view["finished"] = 250.into();
    enrich(&mut view, &history, 999);
    assert_eq!(view["timing"]["elapsed_seconds"], 150);
    assert!(view["timing"]["remaining_seconds"].is_null());
}
#[test]
fn purged_output_keeps_the_actual_failure_and_duration_summary() {
    let record = record("old", "sql_full", "same", 42, false, false);
    let mut view = json!({"job_id":"j","run_id":"old","purged":true,"running":false,"status":"Detailed logs were purged"});
    enrich(&mut view, &[record], 1000);
    assert_eq!(view["status"], "SQL failure");
    assert_eq!(view["success"], false);
    assert_eq!(view["started"], 1);
    assert_eq!(view["timing"]["elapsed_seconds"], 42);
    assert_eq!(view["timing"]["estimate_samples"], 0);
}
#[test]
fn first_run_has_elapsed_feedback_without_fabricating_an_estimate() {
    let mut view = json!({"run_id":"first","started":10,"running":true,"backup_kind":"files","workload_key":"x"});
    enrich(&mut view, &[], 30);
    assert_eq!(view["timing"]["elapsed_seconds"], 20);
    assert!(view["timing"]["average_seconds"].is_null());
}
