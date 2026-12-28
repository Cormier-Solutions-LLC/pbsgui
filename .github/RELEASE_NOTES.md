## PBSGui 0.4.0-cs.rc.50

- **SQL Credential Setup.** Read the setup identity and databases, review the grants, and execute setup in step two. PBSGui can create a dedicated backup login or verify an existing login and add grants while preserving its password. Full and optional transaction-log backup permissions are verified. **Review & save** saves the backup credentials to the connection.
- **Verification and relay repair.** Review the SQL hosts, backup login, database rights and staging checks. A failed staging check shows PowerShell for the affected host. On a relay, **Run remote** applies the built-in staging repair and displays its result.
- **SQL connection routes.** Linked connections prefer the relay. The connection editor offers direct primary routing and an opt-in direct fallback if relay startup fails.
- **Browse & restore.** Browse snapshots by host or job across the accessible namespaces of a configured PBS repository, including backups whose PBSGui jobs were deleted. Restore supported file backups, export SQL backups, and open PBS tooling for native PBS archives.
- **Settings > Cleanup.** Sort retained SQL staging by age, size, host or status. Review the impact and type `delete` to remove the selected item. Active operations are protected and cleanup is audited.
- **Header alerts.** Select a red or yellow icon to see its matching alerts. Viewed alerts clear for the page session and reappear when an issue changes or recurs.

Update the controller with the online installer, then update enrolled SQL-host services with the matching RC50 service installer. A relay must support the RC50 SQL connection capability before it can carry SQL traffic. Direct staging for a remote SQL host requires a protected UNC path and a controller-readable folder.

Restoring encrypted snapshots requires the backup recovery key when a saved job key is unavailable. A successful SQL staging verification checks the configured access and permissions. The first backup exercises SQL Server's actual write access. Live SQL, relay and PBS qualification remains environment-specific.

[SQL credential setup](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/SQL-Credentials#guided-creation) · [Browse and restore](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/SQL-Restore-and-Tasks#browse-pbs-snapshots) · [Staging cleanup](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Reports-and-Job-Maintenance#manual-staging-cleanup)
