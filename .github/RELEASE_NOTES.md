# PBSGui Cormier Core 0.4.0-cormier-core.19.3

Fixes native SQL backups failing after 30 seconds of SQL Server silence. The
driver's normal command-result timeout is disabled only while issuing and
consuming BACKUP DATABASE / BACKUP LOG. The configured timeout is restored after
success or error; metadata and connection-handshake bounds remain unchanged.
Cancellation still drops the SQL connection and preserves the pending journal.
Retry the original job after updating so its existing operation can be reconciled;
completed staging files and backup history must be retained.

Includes Core 19.2 installer extraction and default guided SQL instructions.

Fixes the installer error opening `sql-metadata/metadata-*.sql` for writing.
A backslash escaped the Tauri template expression used to create the parent
folder. Both installers now create the actual nested folder, and every packaged
installer must pass extraction-only verification with resource/sidecar hashes
before publication. Verification does not install services or modify application
configuration. The old hand-rendered fixture is replaced with Tauri's actual
generated extraction instructions.

SQL credential setup now shows numbered instructions, explanations and copyable
PowerShell scripts by default. Known paths, database scope, replica endpoints and
Windows writers are prefilled; missing information is requested with Read-Host.
See JSON reveals the raw preview. Existing-login conflicts explain helper repair
and preserve accounts/passwords; scripts never execute automatically. Also fixes
password complexity in the offline metadata certificate generator.

Includes Core 19 automatic updates and Core 19.1 draft-first release publication.

Adds automatic application updates from Cormier-Solutions-LLC/pbsgui GitHub
releases. The repository remote, service download links and maintenance links
also use the new organization.

Settings > Application updates provides automatic checks, release channels,
automatic downloads, automatic installation and manual check/download/install.
Checks default to every six hours, including Cormier prereleases; automatic
download and installation remain off until configured.

Installation schedules support every day, selected weekdays, a numbered day of
the month, and first/second/third/fourth/last weekday of the month. Times use the
server's local timezone. The installation window defaults to two hours, with
busy work deferred within that window and one installation per occurrence.

Windows downloads require the completed release ZIP and checksum. Verify SHA-256
against the release checksum and GitHub asset digest before staging; reverify
before execution. A separate hidden helper validates archive paths, preserves
the installed component combination and previous program files, restarts services,
and attempts program-file rollback on failure. Active operations, pending SQL
uploads, open desktop/console windows and SQL provisioning helpers defer install.

The CLI adds updates status/check/download/install/configure. Update settings
are included in configuration backups, while package caches and transient state
are excluded. Normal configuration restoration disables automatic installation
unless schedules are explicitly resumed.

Includes Core 18 global TLS certificate policy and existing-account SQL helper
repair, Core 17 SQL password-complexity repair, and Core 15 console/local-admin
recovery and configuration backup/recovery.

Windows service stop/replacement/restart was not performed on a live installation
as part of development. Fork artifacts remain unsigned.
