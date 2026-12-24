# Pause jobs for an update

Application administrators can select **Pause for update** on a job card. The request is saved by the engine and blocks future scheduled/manual starts for that job.

For a running SQL staging or VDI job, the current database backup, metadata verification and destination upload finish first. The UI says **Pausing after current database…**. Before starting another database, the engine records a paused result and releases the active run. At that point updates can proceed if no other backups/restores are active. SQL BACKUP itself cannot be suspended and resumed across an engine restart, so this action cannot make an update immediate while a database command is still executing.

The signed pause checkpoint survives updates/restarts and records which databases committed. Select **Resume** after the update to continue the remaining databases using the original full/log run kind; committed databases are not backed up again. Repeated pauses keep that continuation. Resumed segments are excluded from whole-job runtime averages. Destination backups, SQL staging files, recovery records, run history and logs are preserved.

**Cancel paused run** discards the continuation and records a cancelled outcome without deleting backups or recovery files. Scheduling remains paused until **Resume**. With no retained continuation, Resume enables scheduling without immediately starting an additional run. A manual Run can then request a new full. Source/destination changes are rejected while a continuation exists; cancel it before editing or resetting. Credentials can still be repaired without adopting/changing an existing backup account.

File and configuration backups finish their current whole backup before becoming idle; there is no byte-offset resume for an interrupted file backup. Pausing one job does not pause other jobs or restores. Updates keep their existing idle checks and preserve retained SQL recovery operations. After installing an update, jobs remain paused until the administrator resumes them.

This control first appears in RC27. To install RC27 while running an older version, finish the current backup or use its existing Cancel job control. Cancellation preserves recovery records but an interrupted SQL backup may require reconciliation or a fresh full.

## Component versions

The header reports the backup engine's package version. Settings lists the engine, serving interface and loaded UI asset versions separately. A mismatch produces a visible warning. Hard refresh the browser first; if the serving component remains old, restart the web GUI through **Settings → Apply Changes** or restart the desktop application. This revokes web sessions while the separate backup engine continues. UI assets keep release-version cache keys and the existing version watcher reloads open pages after the serving web version changes.

## Validation

Offline checkpoint fixtures test a request during an operation, commit-before-pause, restart/resume, failed operation retry, changed workload rejection, signature rejection, and active-claim gating. Shared UI fixtures cover controls, retained errors, paused outcome and component mismatch reporting. These checks do not establish live SQL/VDI backup and update behavior on a production server.
