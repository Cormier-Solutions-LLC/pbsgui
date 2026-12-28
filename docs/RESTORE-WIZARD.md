# SQL restore wizard and task history

## Browse PBS snapshots

Open **Browse & restore**, select a configured PBS repository, and choose
**Host / backup group** or **Job**. The view queries the accessible PBS namespaces
directly, so a deleted PBSGui job's snapshots can still appear. Use **Saved job
restore points** to browse the full and point-in-time SQL restore options for a
saved job.

For PBSGui file backups, select **Browse files** and choose files or restore
the entire archive. **Save SQL backup to file** exports the native backup to a
folder. SQL snapshots with a matching saved job can open the SQL restore wizard
when the snapshot is a full backup. PBS-native formats link to the PBS restore
tools. When the saved key is unavailable for an encrypted snapshot, enter its
backup recovery key in the recovery key field before browsing or restoring.

## SQL restore editor

Web and desktop use the same five-step restore editor from Browse & restore.
Application administrator access is required; browser sessions require HTTPS.

1. **Server and credentials.** Choose the original SQL connection or another saved
   target. Enter one-time SQL/Windows administrator credentials, or explicitly use
   that connection's saved credentials. Either identity must already be sysadmin;
   PBSGui does not elevate a backup login. VDI requires the controller or a
   connected, compatible backup service on the target SQL machine. The target
   list shows linked relay names and flags offline relays. A registered relay
   without a saved connection appears with **SQL connection needed**. Use
   **Set up relay hosts in SQL Servers** to add a connection or link an
   existing one before restoring to that relay.
2. **Destination.** Create a new database, or explicitly select an existing online
   user database to overwrite. System database and Availability Group recovery
   require dedicated SQL Server procedures and are excluded from this wizard.
3. **Recovery model.** Choose Full or Simple after restore. Take a fresh full
   backup before relying on a new transaction-log backup chain.
4. **File placement.** Keep the existing target's data/log file layout, or choose
   directories. Browse enumerates folders on the SQL server using the selected
   restore identity, not drives on the browser computer. Paths must be local to
   that SQL server and visible to its Database Engine service account. PBSGui
   checks for collisions with other databases and unrelated existing files.
5. **Post-restore action.** Run no action, one T-SQL batch without `GO`, or a stored
   procedure. Procedure discovery defaults to master and excludes the target.
   Parameters accept entered literal values, SQL NULL, or omission to use the
   procedure's own default. Complex/table-valued parameters and output types not
   supported by the editor need an explicit custom SQL batch.

Review does not start a restore. Run restore requires a separate confirmation.
The server keeps a ten-minute, single-use review bound to the source, target,
identity, file mappings and procedure revision. Execution rechecks these before
changing anything. Temporary credentials and script/parameter text are not
written to task summaries; closing the editor clears its credential fields.

## Mandatory safety copy for overwrites

Every overwrite requires a safety-backup directory on the target SQL server.
PBSGui restricts the database, creates a unique copy-only full backup with
checksums, runs `RESTORE VERIFYONLY`, and checks its header against the database
and restore attempt. The target identity and layout are checked again. A verified
recovery record must be saved successfully before the restore can overwrite data.
If this preparation fails, no overwrite starts. Allow space for the safety copy
as well as the restored database.

The safety backup remains on disk after success or failure. It is not silently
removed by ordinary detailed-log cleanup or history limits. Tasks > View shows
its path, verification status and manual recovery SQL. This is recovery data, not
a second scheduled backup policy; remove old safety copies manually only after
confirming they are no longer needed. Configuration export excludes task runtime
history so restoring application settings cannot roll recovery records backward.

The database remains restricted while restoring and validating. On post-action
failure, the selected policy is:

- **Revert:** restore the verified safety copy, its original file paths, recovery
  model and access mode. For a newly created database, removal requires this
  attempt's ownership marker. Failed or unverifiable automatic recovery requires
  administrator inspection using the retained recovery information.
- **Offline:** take the target database offline to prevent normal use.
- **Ignore and notify:** leave a successfully restored database available, mark
  the task as a warning, and request delivery through configured notification
  channels. This does not enable or configure a delivery channel automatically.

A script's changes to other databases or external systems cannot be undone by
restoring this target. Uncommitted script transactions count as post-action
failure; recovery uses a fresh SQL session. A failed restore is never reported
as successful merely because Ignore was selected.

This flow requires saved logical-file metadata in the selected backup. Old
backups without it require a dedicated recovery workflow. The source snapshots
and existing destination backups are preserved.

## Tasks and history

![Task details showing a sample verified SQL restore safety backup](screenshots/rc36-task-history.jpg)

Tasks combines retained backup histories (including archived jobs) with new SQL
restores, file restores, SQL exports, remote service installations and relay
updates. Filter by text, type, outcome and start date; pages contain at most 25
rows. Dates stay on one line, long results have a full-text hover, and eye/download
actions open details or download the exact run's retained output. Mobile uses
stacked rows. Summaries without a historical run ID cannot open an unrelated
latest log.

Active operations appear in the existing bottom running-task panel with retained
output, current phase, historical estimate, elapsed time and percentage-derived
live estimate where available. SQL progress comes from server INFO messages;
heartbeats replace status without repeating unchanged log lines. Restores do not
offer cancellation or pause because this workflow cannot safely suspend VDI
recovery. Active restores block application updates and engine restarts.

Task summaries are signed and survive engine restarts independently of detailed
logs. An unfinished task after restart is shown as Interrupted with its recovery
information. Detailed-log retention still applies; purged logs say so while the
outcome remains. Ordinary task summaries retain up to 10,000 records; recovery
records and unfinished tasks are never discarded to meet that count. The store
has a 16 MiB limit and refuses new work if its recovery history cannot be saved.

## Validation boundary

Automated checks and a local mock UI exercise the workflow, permissions, review
invalidation, secret clearing, exact-run log selection, filtering, paging and the
verified-safety gate. These are not evidence of a live SQL/VDI restore. Qualify
full and point-in-time restores, all failure policies, interrupted recovery and
the installer on disposable Windows/SQL targets before production use.
