# Application editors and running jobs

Main tabs show saved records and summary cards. Add, Edit and Configure open
modal editors. Close or Escape returns to the previous control and clears typed
passwords and selected files. Long editors scroll within the dialog.

SQL setup uses Connection, Staging, Credentials and replicas, then Review and
save. A successful credential preview opens Review for the numbered scripts
and explicit grant confirmation. Existing connections can be saved without
creating an account. PBS setup uses Connection, Certificate, Destination, then
Test and save; manual entry skips the discovery stages. Back retains inputs.
The job editor remains a separate wizard view.

Settings cards use two columns on wider screens and one on smaller screens.
Certificates contains the outbound certificate policy. Apply Changes confirms
that the web service will restart and end browser sessions; engine jobs continue.

Administrators can cancel manual or scheduled jobs from the card or run view.
Cancellation remains pending until the engine reports completion. Cancelled
attempts are recorded as cancelled, rather than successful backups. Failed and
completed runs no longer retain a Running heading. Staged SQL files and journals
are preserved for reconciliation.


### Settings runtime controls (Core 19.4)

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
