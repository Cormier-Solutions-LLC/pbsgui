use super::*;
#[test]
fn unknown_measurements_stay_unknown() {
    let report = aggregate(Vec::new(), 10000, 7, None);
    assert!(report["summary"]["average_seconds"].is_null());
    assert_eq!(report["summary"]["measured_sizes"], 0);
    assert_eq!(report["summary"]["runs"], 0);
}

#[test]
fn outcomes_partial_sizes_and_missing_legacy_measurements_remain_distinct() {
    let job:Job=serde_json::from_value(json!({"id":"job","name":"Nightly","source":{"type":"files","sources":["C:\\data"],"excludes":[]},"destination":{"type":"pbs","server_id":"pbs","backup_id":"nightly"},"schedule":{"kind":"manual"},"enabled":true,"encrypted":false,"compress":true})).unwrap();
    let record = |finished, status: &str, timing| JobRunRecord {
        finished,
        status: status.into(),
        run_id: None,
        timing,
    };
    let measured = pbsgui_ipc::JobRunTiming {
        duration_seconds: 60,
        success: true,
        backup_committed: true,
        workload_key: "same".into(),
        sizes: Some(pbsgui_ipc::JobRunSizes {
            bytes: 100,
            uploaded_bytes: 70,
            stored_bytes: 50,
            ..Default::default()
        }),
        ..Default::default()
    };
    let records = vec![
        (job.clone(), record(9900, "ok", Some(measured))),
        (job.clone(), record(9800, "SQL failure", None)),
        (job.clone(), record(9700, "cancelled", None)),
        (job.clone(), record(9600, "warning: skipped a file", None)),
        (job, record(-900000, "ok", None)),
    ];
    let report = aggregate(records.clone(), 10000, 7, None);
    let failures = aggregate(records, 10000, 7, Some("failed"));
    assert_eq!(failures["summary"]["runs"], 1);
    assert_eq!(failures["jobs"][0]["runs"], 1);
    assert_eq!(failures["daily"][0]["failed"], 1);
    assert_eq!(failures["summary"]["measured_sizes"], 0);
    assert_eq!(failures["runs"][0]["outcome"], "failed");
    assert_eq!(report["summary"]["runs"], 4);
    assert_eq!(report["summary"]["outcomes"]["failed"], 1);
    assert_eq!(report["summary"]["outcomes"]["cancelled"], 1);
    assert_eq!(report["summary"]["average_seconds"], 60);
    assert_eq!(report["summary"]["measured_sizes"], 1);
    assert!(report["runs"][1]["duration_seconds"].is_null());
    assert!(report["runs"][1]["sizes"].is_null());
}
