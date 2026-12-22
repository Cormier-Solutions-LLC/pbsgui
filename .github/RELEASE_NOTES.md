## PBSGui 0.4.0-cs.rc.22

- Live output is retained by the engine for manual and scheduled jobs. Open it from another browser, after refresh, from job details or from new history rows. Run identifiers keep old output separate from newer runs.
- Slow viewers, surviving progress callbacks and notification delivery no longer hold a finished backup open. Cancelled runs show Cancelled. Active cards show Running rather than an old failure, and log output is readable in both themes.
- Metadata requests have deadlines and separate request capacity. Live monitoring, cancellation and SQL timeout settings remain available when metadata calls or backup streams stall. Duplicate browser polling and snapshot reads are suppressed.
- Application updates lists exact active-job and pending SQL-operation blockers, with Show pending SQL uploads directly in the update editor. Staged files and recovery records remain protected.
- Refresh pending backup metadata checks exact SQL history for retained operations with the saved login or one-time credentials. Only verified completion evidence is recorded; job retry performs upload/confirmation. Incomplete operations and staged files are preserved.
- SQL Servers includes Refresh / repair metadata for saved connections, including VDI-only setups. Preview with the existing login or a one-time administrator, then explicitly apply scoped helper repair. No backup account password is reset and temporary credentials are never saved.

Targeted engine, shared UI, web request-saturation and metadata-deadline checks cover these changes. Production SQL/PBS recovery and elevated SQL helper repair still require live qualification. Old versions did not retain job output, so old logs cannot be reconstructed. This expedited candidate skips broad CI validation; both Windows installer payloads must pass extraction/hash verification before publication.
