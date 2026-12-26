## PBSGui 0.4.0-cs.rc.38

- Browse for the local parent folder for a new service staging directory. Setup suggests an editable path with a new `PBSGuiSqlStaging` child folder. On upgrades, leave staging blank to keep the saved location.
- Review and copy the complete SHA-256 fingerprint in the read-only, wrapping certificate details. The acceptance checkbox fits above the installer footer.

For an existing SQL host, run the service-only installer while jobs, restores and transfers are idle. Retain its enrollment and saved staging folder. For a new SQL host, select the enrollment JSON and verify the controller fingerprint before accepting it. Verify pairing on the intended SQL host.

[Backup-service setup](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Backup-Services)
