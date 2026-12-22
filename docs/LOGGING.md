# Job logging and runtime feedback

Open **Settings → Logging** as an application administrator. The same editor is used by the web and desktop interfaces, with three tabs and persistent Save/Cancel controls.

## Display & progress

Choose information, progress, warning and error messages, timestamps and runtime feedback. Display filters do not delete captured output. Changing a filter rebuilds the selected run from engine-owned output; other windows can open the same run.

SQL staging and VDI backups request SQL Server progress messages every 5 percent by default. The interval is configurable from 1 to 25 percent. SQL informational text is enabled by default; it can be disabled while retaining derived progress and heartbeats. The heartbeat defaults to 15 seconds, configurable from 5 to 300 seconds. Changes to command reporting apply to new backups. SQL percentages describe the SQL BACKUP phase; verification and destination commit still have to finish. Servers using other message languages may provide raw text and heartbeat feedback without a parsed percentage.

The run view shows elapsed time and averages from up to 20 recent successful committed runs with the same backup kind and workload. Full and log backups have separate averages. Configuration changes establish a new comparison group. Failed, cancelled and skipped runs do not train estimates. The first comparable run says it is learning. Estimates can vary with database size, network throughput and server load; exceeding the average is shown explicitly instead of reporting zero remaining. Completed duration summaries remain in job history after detailed output is purged. Older runs without retained timing show an unknown duration.

## Syslog forwarding

Choose UDP, TCP or TLS, hostname/IP, port, facility (0–23) and minimum severity. TLS defaults to port 6514; selecting UDP/TCP offers port 514. TLS verifies the server hostname with public trust roots and any optional public CA certificate PEM supplied here. Use **Send test message**, then confirm receipt on the server. UDP cannot acknowledge delivery. TCP/TLS use octet-counted RFC 5424 messages; the receiver must accept this framing.

Forwarding is disabled by default and uses a bounded background queue. Network failure does not hold a backup open. The editor reports sent, dropped and queued messages, SQL capture drops and the latest delivery error. Messages may be dropped during overload, receiver failure or engine restart; this is best-effort forwarding, not a durable audit transport. Forwarded job/database names and SQL message text should be treated as operational data. Changing the syslog destination does not replay old run files.

## Retention & cleanup

Defaults are 30 days, 100 detailed runs per job, a 256 MiB total target and cleanup every 60 minutes. Limits apply to detailed output only. Run history keeps its existing 100-outcome limit per job; cleanup does not remove those outcomes. Each detailed run remains bounded to 2,000 entries / approximately 512 KiB, so output can be trimmed before its retention age is reached.

**Run cleanup now** uses the saved policy. **Purge completed detailed logs** additionally requires typing `CONFIRM` exactly. Active runs, unfinished/unreconciled output, staged SQL backup payloads and recovery records are preserved. Protected output may keep total storage above the configured target. Available legacy timing is copied into history before deleting its detailed output. Cleanup and checkpoint writes are coordinated so a completed log cannot be recreated after it is purged.

Opening a purged run says **Detailed logs were purged.** Its history, success/failure message and recorded duration remain available. Logging preferences are included in portable configuration backups; transient run files and cleanup reports are excluded.

## Validation boundary

Offline SQL wire fixtures verify INFO callbacks, errors and client isolation. Loopback receivers verify UDP, TCP framing and TLS identity checks. Retention fixtures verify preserved active logs, outcomes and durations. Browser fixtures verify shared tabs, Save/Cancel, confirmation, purge notices, runtime estimates and narrow light/dark layouts. Production SQL/VDI progress and a real syslog receiver still require environment qualification.
