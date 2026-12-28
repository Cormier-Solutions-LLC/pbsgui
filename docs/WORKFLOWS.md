# Application editors and running jobs

Main tabs show saved records and summary cards. Add, Edit and Configure open
modal editors. Close or Escape returns to the previous control and clears typed
passwords and selected files. Long editors scroll within the dialog.

SQL setup starts with **Connection**. **Credential Setup** appears after it if
the tested login has excessive permissions or you request guided setup. Read
the identity and databases, confirm the grant review, and execute credential
setup there. Choose the backup method in **Backup Options**, then configure
staging and replicas as needed. **Review & save** verifies the settings and
saves the prepared backup login. Back retains entered values. VDI without
fallback uses its own readiness requirements. PBS setup uses Connection,
Certificate, Destination, then Test and save. Manual entry skips discovery.

Select a red or yellow exclamation icon beside a heading to see its matching
errors, updates or warnings. Viewing the list clears those icons for the
current page session. New or changed items bring the icons back.

Settings cards use two columns on wider screens and one on smaller screens.
Administrators can review and remove retained SQL staging in **Cleanup**.
Certificates contains the outbound certificate policy. Apply Changes confirms
that the web service will restart and end browser sessions; engine jobs continue.

Administrators can cancel manual or scheduled jobs from the card or run view.
Cancellation remains pending until the engine reports completion. Cancelled
attempts are recorded as cancelled, rather than successful backups. Failed and
completed runs no longer retain a Running heading. Staged SQL files and journals
are preserved for reconciliation.


### Settings runtime controls

Apply Changes restarts the web GUI service after confirmation. SQL backup timeouts
are seconds between command results: global 0 is unlimited; a blank connection
value inherits; a connection 0 overrides a finite default. Active backups keep the
policy selected when they began. Signed policy files are included in recovery.

Application configuration backup can create an automatic normal scheduler job for
a folder or PBS. Keep the recovery password separately. Folder count/age cleanup
runs only after a successful copy, retains the newest completed file and ignores
manual exports. The managed job also appears on Jobs for Run/Cancel and status.
PBS pruning remains controlled by PBS. Restoring without resuming schedules leaves
this job manual. Remote folders use the engine service account's permissions.

The update repository accepts owner/repository or its HTTPS GitHub URL. Changing
source clears old release/download selection; verified packages cannot be carried
across source changes. Version numbers open that source's release notes.

Administrators can restart the engine from Settings after running operations stop.
For local recovery, run elevated `pbsgui-config.exe restart-engine --yes` (also menu
18). It uses Windows service control without application/Proxmox authentication,
checks that services belong to this installation, bounds stop/start waits and
reconnects a previously running web service. It does not kill unrelated processes
or remove pending SQL journals. Restart results are available in the engine card.


### Tabbed settings and job history

Web and desktop share all Settings editors, including listener, sessions,
automatic/replacement certificates and firewall access. Desktop forwards these
operations through its authenticated engine session to the running web service.
The service validates the same permissions, revisions and restart guards used by
browser requests. Start the matching web service before managing these settings
from desktop. Its active certificate fingerprint pins the local HTTPS connection;
private keys and credentials are never placed in connection metadata. Applying
changes reconnects desktop without navigating away from the native application.
Each editor has tabs and a fixed Save/Cancel footer. Cancel restores unsaved
fields and clears typed secrets. The account dropdown contains the user, password
change and sign-out. Local password changes remain local; Proxmox passwords are
managed in Proxmox.

A yellow banner identifies unsaved edits or saved web changes needing Apply
Changes. A green banner identifies a pending update on any main tab. New installs
check automatically without downloading/installing. Administrators can opt into
installation after running jobs finish instead of maintenance windows. Active
operations and locked interfaces still block installation. Pending SQL uploads
remain available for reconciliation and upload after an idle update.

The CLI editor adds the matching Windows executable on the engine host or provides
a verified browser download. A completed release for the running version must
exist in the configured repository. Existing CLI binaries are preserved. Desktop
users use the web interface when downloading a copy to another computer.

Proxmox connection/reconnection creates both PBS-SQL-Backup and
PBS-SQL-Backup-Admin using temporary root credentials. The latter maps live members
to full application Admin, without adding Proxmox infrastructure permissions.
Legacy group readers must be refreshed through connection setup to read the new
group. No production groups or credentials are changed by building the application.

The job wizard is modal. Click a job for details and up to 100 local signed outcome
records. Failed/cancelled runs are included independently of PBS snapshots. Earlier
versions expose only their last saved outcome. Run history stays local and is not
part of portable configuration recovery files.


### Notifications, integrations and users

Notifications and Prometheus are Settings cards in both interfaces. The
notification editor has Notification settings, Webhooks, Email and Integrations
tabs. Warning notifications have an independent switch; older saved settings
continue following their previous success switch until edited.

Integrations opens the add wizard immediately when empty. Existing integrations
are grouped by delivery type, with edit and enable/disable actions. Slack uses
Incoming Webhooks; Teams uses Workflows. Bird platform API keys use the matching
US/EU region and product write permissions. Optional read access checks report
available products without collecting message history. A read check does not
prove send permission. SparkPost requires a verified sending domain and a
Transmissions write key. Credentials are stored separately in the OS credential
store; metadata is signed and included in encrypted application backups.

Bird offers Email, SMS, WhatsApp, Apple Messages and Voice. WhatsApp uses an
approved template ID and its language/parameter map; Apple Messages requires an
existing open customer conversation. Voice runs a published sequence and entry
node with its configured trigger schema. Template values and voice trigger data
can contain {{message}} to insert the notification. Every selected type has an
explicit real-delivery test, including a real call for Voice. Provider charges
may apply. Acceptance is distinct from final delivery. Tests are never sent by
opening or saving the wizard. Delivery failures are logged without failing a
backup; all enabled integrations follow the global event switches.

Users displays local and connected Proxmox identities in a grid. Add and Edit
open a separate modal. Disable preserves the user and revokes PBSGui access;
Proxmox changes affect this application only. The master local administrator and
root@pam recovery mapping stay protected. Proxmox identities must already belong
to a PBSGui group, and inherited Admin group rights remain live. Changing a
Proxmox access policy requires signing in again.

Provider references: [Slack](https://docs.slack.dev/messaging/sending-messages-using-incoming-webhooks/),
[Teams Workflows](https://learn.microsoft.com/en-us/microsoftteams/platform/webhooks-and-connectors/how-to/add-incoming-webhook),
[Bird](https://bird.com/docs/api) and
[SparkPost](https://developers.sparkpost.com/api/transmissions/).


### VDI, staging fallback and release identity

New SQL connections default to VDI. The backup method step explains VDI and SQL
staging and offers Fall back to SQL staging. Enabling fallback requires staging
paths, approved backup databases, permissions and writers as well as VDI setup.
VDI needs an existing SQL sysadmin connection and Windows VDI on the SQL host,
either locally or through the selected SQL-host service. SQL staging can use
scoped database backup permissions and reviewed remote endpoints.

Fallback retries only failed databases; it does not repeat completed VDI backups
or start after cancellation. A failed VDI log stream is retried as a full through
staging before subsequent logs, establishing a new recoverable chain. Successful
fallback is reported as a warning so operators can repair VDI. VDI metadata is
correlated to its unique operation name; a stream cannot commit without SQL,
device and exact metadata success. Interrupted VDI streams have no staged retry.
Existing connections without an explicit method continue using SQL staging.

The package version and Self Hosted header use the release version, starting
with 0.4.0-cs.rc.20. This number identifies PBSGui, not the Rust compiler. Release
stamping updates every workspace package and keeps third-party versions intact.

### Run output and SQL maintenance

Engine-owned output is available from the Running button, job details and each
new history row's View log button. It includes scheduled runs and remains
available after browser refresh or from another client. Output is bounded to
2,000 entries / approximately 512 KiB per run; the latest 100 completed run files
are retained. Active logs checkpoint every 10 seconds; engine restarts mark
unfinished logs interrupted. Versions before this release did not save output.
The controls reserve capacity independently of long backups and metadata reads.

SQL Servers has a Refresh / repair metadata action for each saved connection,
including VDI-only connections. Check the saved login first or choose a one-time
SQL/Windows administrator. Preview lists the approved saved endpoints and checks
CONTROL SERVER. Apply rechecks the preview before installing/verifying the
scoped signed helpers. Temporary passwords are cleared on completion and close;
saved credentials, existing backup accounts and pending files are preserved.
Conflicting helper definitions require manual review. Repairing helpers does not
mark an incomplete SQL backup completed or discard its recovery journal.

Application updates names active jobs in its installation blockers and shows
retained SQL operations separately as recovery notes. Pending SQL uploads do not
block an idle update; staging files, signed journals and checkpoints stay in place. Show pending SQL uploads is available directly there.
An incomplete operation requires SQL completion verification; a completed one
requires upload/confirmation. Resume its job to reconcile using exact history.

Refresh pending backup metadata in the same SQL maintenance modal reads exact
operation/database/device history using the chosen credentials. It saves verified
completion evidence to the retained journal, then asks you to resume the job for
upload/confirmation. Active operations are not modified; absent completion
history leaves the journal and file intact. No new backup or upload starts.

Recover an interrupted backup in SQL connection maintenance inspects an exact
pending operation before allowing explicit retention. Original signed records
and checkpoints are archived before its active pointer is removed; staging
files are untouched. The next run takes a fresh full backup for that database.
SQL activity must be verifiable and stopped, and completed backups are resumed
through the existing upload path instead. Preview/confirmation bind the operation,
connection, file state and checkpoint, and state is rechecked at apply time.


### Reset local backup tracking to day 0

Open a job's details and select **Reset backups to day 0**. An application administrator reviews the affected state, then types `CONFIRM` exactly. This resets fingerprints, SQL timers/checkpoints and active pending pointers. It preserves destination backups, staging payloads, run history and detailed logs, and archives the original tracking records. The next run requires a new full; the reset itself does not start a backup. Existing schedules remain in control.

Running jobs, active SQL BACKUP operations and SQL state shared with another job cannot be reset. A preparing reset marker blocks new runs across interruptions; reopen the same action to preview and complete it. A late completion from a pre-reset run cannot overwrite the reset outcome.

### Startup and updated UI assets

The shared web/desktop entrypoint shows service checks before sign-in. Checks retry sequentially until the engine and local account status are ready. Optional Proxmox provider availability does not disable local administrator recovery. All JavaScript and CSS URLs are stamped by `Set-ReleaseVersion.ps1`; open web pages refresh when the serving version changes.
