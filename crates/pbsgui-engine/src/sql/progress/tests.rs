use super::*;
#[test]
fn sql_percent_messages_are_parsed_without_treating_other_server_text_as_progress() {
    assert_eq!(percent("5 percent processed."), Some(5));
    assert_eq!(percent("100 percent processed."), Some(100));
    for text in [
        "Processed 700 pages for database db",
        "101 percent processed.",
        "5 rows affected",
        "Login failed",
    ] {
        assert_eq!(percent(text), None);
    }
}
#[tokio::test]
async fn info_feedback_is_nonblocking_when_the_viewer_queue_is_full_or_closed() {
    let (tx, mut rx) = tokio::sync::mpsc::channel(1);
    tx.try_send(Reply::Log {
        line: "occupied".into(),
    })
    .unwrap();
    let monitor = Monitor::new("fixture", "db", &tx);
    let handler = monitor.handler();
    let before = Instant::now();
    handler("5 percent processed.");
    assert!(before.elapsed() < std::time::Duration::from_secs(1));
    assert_eq!(monitor.percent.load(Ordering::Relaxed), 5);
    rx.close();
    handler("Processed 10 pages");
    let result = monitor.during(async { 7 }).await;
    assert_eq!(result, 7);
}
#[tokio::test]
async fn driver_messages_and_derived_progress_reach_the_job_event_stream() {
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    let monitor = Monitor::new("fixture", "db", &tx);
    monitor.handler()("25 percent processed.");
    assert!(matches!(rx.recv().await,Some(Reply::Heartbeat{fraction,..}) if fraction==0.25));
    assert!(
        matches!(rx.recv().await,Some(Reply::Log{line}) if line.contains("25 percent processed"))
    );
}

#[test]
fn elapsed_and_phase_estimates_use_hours_minutes_seconds() {
    assert_eq!(hms(450), "0h 07m 30s");
    assert_eq!(hms(3661), "1h 01m 01s");
}
#[tokio::test]
async fn unchanged_sql_percent_messages_are_not_repeated_in_the_log() {
    let (tx, mut rx) = tokio::sync::mpsc::channel(16);
    let monitor = Monitor::new("fixture", "db", &tx);
    let handler = monitor.handler();
    handler("5 percent processed.");
    handler("5 percent processed.");
    handler("10 percent processed.");
    let mut lines = Vec::new();
    while let Ok(reply) = rx.try_recv() {
        if let Reply::Log { line } = reply {
            lines.push(line);
        }
    }
    assert_eq!(lines.len(), 2);
}
