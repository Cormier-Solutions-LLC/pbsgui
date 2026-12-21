Core 19.4: guided setup, uncluttered Settings and runtime recovery controls.

Editors open in modals, with step-by-step SQL and PBS connection setup, responsive
inputs, and two-column Settings cards on desktop. Apply Changes replaces the old
reload/apply controls and confirms that the web GUI service will restart. Outbound
TLS policy is now in Certificates.

Settings can schedule password-encrypted application configuration backups to a
local/network folder or PBS. Daily, weekly, monthly and interval schedules use the
engine host's clock. Local cleanup supports count and age limits, affects only
this automatic job's completed recovery files, and retains the newest copy. PBS
retention uses the server's pruning policy. The card shows auto-backup state,
last successful backup and schedule. Passwords remain in the OS credential store.

Application updates shows last checked, current version and new version, with
version links to release notes. The GitHub repository source is editable. Changing
source invalidates the previous available/downloaded update selection; package
checksum verification remains enabled.

SQL BACKUP result waits can be configured globally or per connection. Blank
inherits the global setting, zero is unlimited, and positive seconds bound silence
between results. Metadata query timeouts remain unchanged. Existing pending SQL
operations can be reconciled after changing the timeout without deleting files.

Running jobs can be cancelled from the job card or active run view. Failed and
cancelled runs stop displaying Running; cancellation is recorded as cancelled.

Restart engine is available in Settings and in elevated pbsgui-config.exe via
restart-engine --yes or menu option 18. Local recovery does not require application
sign-in or a reachable Proxmox server. The web service is reconnected when running;
active operations block web-triggered restart. Pending SQL files are preserved.

Includes the Core 19.2 installer metadata-folder extraction fix and Core 19.3
long-running SQL backup fix. Installer payload extraction/hash verification remains
mandatory. Optional release validation is skipped for this requested expedited
build. Live Windows service restart was not exercised during development.
Fork artifacts remain unsigned.
