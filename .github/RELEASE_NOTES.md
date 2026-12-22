## PBSGui 0.4.0-cs.rc.26

- Settings → Logging adds **Display & progress**, **Syslog forwarding**, and **Retention & cleanup** tabs in the shared web/desktop UI.
- SQL staging and VDI backups capture SQL Server informational messages, configurable percentage reports and quiet-period heartbeats. No additional runtime SQL privileges are needed.
- Run output shows elapsed time, historical average, estimated remaining time and estimated finish. Estimates use successful comparable committed backups and show learning/overrun states honestly.
- Configure UDP, TCP or certificate-verified TLS syslog with a test action and delivery counters. Bounded background forwarding cannot hold backups open.
- Configure detailed-log age, per-job count, total storage target and periodic cleanup. Explicit purge requires exact `CONFIRM`. Active/unreconciled output and SQL recovery files are preserved.
- Detailed-log cleanup retains run history, success/failure messages and duration summaries. Purged run views say **Detailed logs were purged.**

Validation: engine, HTTP and shared UI tests; SQL INFO wire fixture; UDP/TCP/TLS loopback receivers; responsive browser fixtures. Production SQL/VDI and external syslog delivery remain environment qualification work. Expedited publishing skips optional release validation; installer payload extraction/hash verification still runs.

See [logging documentation](https://github.com/Cormier-Solutions-LLC/pbsgui/blob/main/docs/LOGGING.md).
