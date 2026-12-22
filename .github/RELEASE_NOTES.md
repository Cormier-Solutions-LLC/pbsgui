## PBSGui 0.4.0-cs.rc.27

- Add **Pause for update / Resume** to job cards. Pause requests persist across restart and block new starts for that job.
- Running SQL staging/VDI jobs finish the current database and upload before pausing at the next database boundary. Resume retains the original full/log kind and skips databases already committed.
- Updates can run after the active claim is released. Destination backups, staging files, recovery records, history and detailed logs remain preserved.
- **Cancel paused run** drops its continuation while keeping scheduling paused until Resume. File/configuration jobs finish their whole current backup; SQL commands cannot be suspended mid-command.
- Show engine, interface and loaded UI versions separately. The header uses the engine version and an explicit warning identifies a component mismatch after an update.
- RC26 logging settings, SQL INFO/progress, runtime estimates, syslog forwarding and retention are included.

Validation: engine, HTTP and shared UI tests, locked all-target compilation and browser fixtures. Live SQL/VDI pause/update/resume still requires environment qualification. Optional release validation is skipped as requested; installer extraction/hash verification remains mandatory.

See [pause/resume documentation](https://github.com/Cormier-Solutions-LLC/pbsgui/blob/main/docs/JOB-PAUSE.md) and [logging](https://github.com/Cormier-Solutions-LLC/pbsgui/blob/main/docs/LOGGING.md).
