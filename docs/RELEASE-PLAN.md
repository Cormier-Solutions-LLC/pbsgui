# Release plan

The maintained fork uses 0.4.0-cs.rc.N. Candidate numbers are whole numbers:
20, 21, 22 and onward. The upstream release convention uses a dotted rc counter;
this fork adds the cs identifier and retains the 0.4.0 base.

Run scripts/Set-ReleaseVersion.ps1 with the next version before committing a
release change. It updates the shared Cargo package version, all nine local
lockfile entries and the Tauri package version without changing dependencies.
The release workflow also stamps these values from its selected tag before
building. Windows product metadata uses the numeric base; downloads and runtime
package versions use the full candidate version. Published releases are immutable.

RC36 adds conditional remote installation diagnostics, manual/managed installation handoff, and a corrected Program Files ACL mutation-rights check. See [remote installation](REMOTE-SERVICE-INSTALL.md). RC27 adds durable pause/resume for updates and explicit component-version reporting. See [pause/resume](JOB-PAUSE.md). RC26 adds shared logging preferences, independent syslog forwarding, detailed-log retention and SQL progress/runtime estimates. See [logging](LOGGING.md) for defaults, preserved data and validation limits.

Validate behavior using offline fixtures and disposable SQL/PBS environments.
Use compilation and installer extraction/hash verification to qualify packaging.
Record which live backup, restore, failover and provider-delivery checks actually
ran; a successful build alone does not establish those results. An operator can
request an expedited build with optional validation skipped, while installer
payload verification remains mandatory. See [workflows](WORKFLOWS.md),
[SQL credentials](SQL-CREDENTIALS.md), [configuration backups](CONFIGURATION-BACKUP.md)
and [updates](UPDATES.md).
