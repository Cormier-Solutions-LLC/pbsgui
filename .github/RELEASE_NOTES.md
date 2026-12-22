Core 19.5: tabbed Settings, shared desktop controls and job history.

Settings editors use tabs and a persistent bottom-right Save/Cancel footer.
Certificates has automatic identity, replacement and outbound TLS tabs. Unsaved
changes and saved web-interface changes show a full-width yellow banner; pending
updates show a green banner across the application. Removes Settings loaded text.
The account name opens a menu with the user, Change password and Sign out.
Users / authentication moves into Settings. Shared application settings are now
reachable in the desktop GUI as well as the web GUI. Web listener, HTTPS-server
certificate and firewall controls remain specific to the web service.

Settings can add the matching pbsgui-cli.exe to the Windows PBSGui server or
prepare its browser download. The running version's GitHub package is verified
using the release checksum/digest. Only the exact CLI entry is extracted. Adding
it preserves existing binaries and future updates retain the installed CLI.

Automatic update checks default on for new installations; automatic download and
installation default off. Adds an opt-in mode to install as soon as running jobs
complete, outside scheduled windows, while still deferring for active operations,
pending SQL uploads and locked interfaces. Download & Install performs the two
operations in one command and confirms the service restart.

Proxmox setup creates PBS-SQL-Backup and PBS-SQL-Backup-Admin. Members of the latter
receive full PBSGui Admin rights. The reader remains scoped to those groups;
these groups do not grant Proxmox infrastructure administration. Existing setups
can reconnect with temporary root credentials to create both groups and update
reader access. The local recovery administrator remains available.

Job create/edit uses the modal wizard. Clicking a job opens details and history.
Up to 100 outcomes per job are retained locally, including failed and cancelled
runs that have no PBS snapshot. Earlier versions supply their last saved outcome;
full earlier history cannot be reconstructed. Deferred/duplicate triggers do not advance
last-run times or create false successful outcomes; their schedules remain due. Run history is excluded from portable
configuration backups.

Includes Core 19.4 configuration schedules/cleanup, SQL timeout controls, engine
restart and cancellation-state fixes, plus the installer metadata extraction fix.
Optional release validation is skipped for the expedited build; actual installer
payload extraction/hash checks remain mandatory. Live service replacement and
Proxmox group creation were not performed during development. Fork artifacts
remain unsigned.
