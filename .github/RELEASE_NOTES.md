## PBSGui 0.4.0-cs.rc.30

- Fix the backup-service installer's controller certificate fingerprint validation. Review and explicitly accept the pinned controller certificate during manual enrollment.
- Add a five-step SQL restore wizard for target credentials, destination database, Full/Simple recovery, file placement and post-restore scripts or stored procedures.
- Require a verified, retained safety backup before overwriting a database. Choose revert, offline, or ignore-and-notify when the post-restore action fails.
- Add searchable Tasks history with outcome, type and date filters, pagination, exact-run log viewing/downloads, and retained recovery details. Restores and service operations share the running-task panel, logs, phase progress and runtime estimates.
- Rename the main installer choice to **Install all** and select only available compatible components, including Server Core and partial packages.
- Include remote backup-service installation, update reconnect fixes, current-phase live estimates, and the security hardening merged since RC29. Existing opt-in TLS compatibility settings remain available.
- Resolve formatting and lint blockers and build release executables from source without restoring a CI compilation cache.

Local validation includes the workspace/all-target build check, 232 engine tests, 187 UI tests, web/IPC library tests, 26 mocked installer scenarios and 7 mocked remote-install scenarios. Live Windows SQL/VDI full/PIT restores and automatic failure recovery still require qualification on disposable targets. Detailed behavior and recovery limits are documented in [the restore guide](https://github.com/Cormier-Solutions-LLC/pbsgui/blob/v0.4.0-cs.rc.30/docs/RESTORE-WIZARD.md).
