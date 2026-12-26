# Reports, live output and staged-data maintenance

RC28 adds the same controls to the browser and desktop interfaces.

## Live jobs

Only active jobs appear in the bottom dock. Select a tab to follow its live engine-owned output from any page. A drag handle and arrow keys resize the dock; the main page has a separate scroll area ending above it. A chevron minimizes the dock to job names and reported phase percentages. Click a minimized header to restore the previous height. Height and minimized state are remembered in that browser profile. The old inline run-output panel is removed; historical logs open in a modal.

Job Estimation compares the mean of up to 20 successful, committed runs with the same source, destination, backup kind and workload against current elapsed time. Phase x/y compares the matching phase's historical duration with that phase's actual elapsed time. Unknown estimates show infinity. Durations use hours, minutes and seconds. SQL Server INFO messages and changed percentage thresholds enter the detailed log once; repeating heartbeat updates change only the current status. Phase measurements start in RC28 and retain up to 32 phases per run. Resumed segments and recovery fulls are kept separate from ordinary whole-run estimates.

Job History supports outcome and inclusive local-date filters, 10/25/50 rows per page, a full-result hover, and eye/download actions. Pagination covers the retained history (up to 100 outcomes per job); it does not manufacture older history. Log downloads include retained information even when display filters hide it. If detailed output was purged, the download and viewer keep the recorded outcome and explain that the detailed logs were purged.

## Reports

![Reports showing sample backup outcomes, runtimes and sizes](screenshots/rc36-backup-reports.jpg)

Reports summarize outcomes, runtimes, measured phases and committed backup sizes. Failed or cancelled runs can include sizes of databases that actually committed. Older missing measurements remain unknown. Logical bytes, bytes transferred and new stored bytes have different meanings; PBS reuse means new stored bytes are not a snapshot's total physical allocation. Run summaries survive detailed-log cleanup, and deleted jobs retain their signed descriptor and history for reports.

Storage collection is read-only and bounded. It samples PBSGui fixed volumes, SQL volumes for the saved staging/job database scope on approved endpoints, and saved PBS datastores. SQL capacity can be unavailable with a scoped backup account; reporting never grants server-state or sysadmin privileges. PBS uses the saved token and certificate trust. Overlapping engine, SQL and PBS capacity must not be added together. Unavailable capacity is not zero. Retained SQL staging shows actual file sizes where readable and cleanup results, including deferred operations and reclaimed bytes.

## Recovery and cleanup

SQL Backup Options has two opt-in policies, both off by default:

- Retry with a fresh full backup after failure. The saved account must already have the necessary permissions. A staged operation is retired only after repeated exact-history checks confirm it inactive without a completed backup awaiting upload. Its signed recovery records and payload are retained before a new full starts. A VDI retry also requires prior SQL activity to be confirmed stopped. Cancellation or a pause request does not start a retry.
- Clean obsolete staging after a successful full backup. Choose retained, failed and/or cancelled categories. Cleanup requires a verified committed replacement full for the same job, database and destination, a current approved staging path and an inactive prior SQL operation. The exact operation payload is removed; destination backups, history and signed recovery evidence remain. Verification expires after one hour and waits for a later successful full if needed. Unknown activity, permissions, paths or ownership preserve the file and report the reason.

Cancel opens a modal. Retain the incomplete run is selected by default; Remove the incomplete run is optional. Keep finished staged backups is checked by default. Removal waits for the engine run and SQL operation to stop. Older recovery records without an exact run identifier are preserved rather than guessed.

Delete requires typing `delete`. Remove any staged data related to this job is checked by default. Running jobs cannot be deleted. Deletion keeps destination backups, encryption/recovery keys and history; signed deletion intent prevents stale scheduled copies from restarting it. Queued staging cleanup is restricted to that job's existing exact operation records. A deleted job ID cannot be reused; create a new job. Maintenance and deletion intent are runtime state, excluded from application configuration exports, so configuration restore cannot replay destructive cleanup requests.

## Updates

A job's cancellation support never permits an update. Every active run and every still-pausing run blocks installation. A requested pause must persist its continuation and release active work first. Idle pending SQL uploads remain informational and their files/recovery records survive installation. The Upgrading / Installing screen keeps the handoff visible while services restart and reloads the updated interface after readiness returns. Automatic install still requires the configured auto-install policy; no cancellation or pause setting enables it.

These controls have local fixtures and transport/UI checks. Live SQL Server, VDI, UNC/relay cleanup, PBS capacity permissions and a production update/resume cycle require environment qualification.
