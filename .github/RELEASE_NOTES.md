## PBSGui 0.4.0-cs.rc.24

- SQL connection maintenance includes Recover an interrupted backup for retained operations with no exact completed history. Load the pending list, inspect the operation using saved or one-time credentials, then explicitly confirm Retain operation.
- The engine rechecks the exact operation, approved source, file/checkpoint state and live SQL activity. Active jobs, active SQL backups, completed backups and unavailable activity evidence cannot be set aside.
- Retention preserves the original signed journal and checkpoint plus a signed reconciliation record. Every staging file remains untouched. Only the active pending pointer is removed after durable retention is verified, and the next run requires a fresh full backup for that database.
- Recovery is retryable after interrupted writes. Replaying an old operation cannot clear a newer record. Other databases and existing uploaded backups are unchanged.

Targeted engine, shared UI, authorization and HTTP checks cover recovery guards and record/file preservation. No production SQL or staging data was modified during validation. Both Windows installer payloads must pass extraction/hash verification before publication.
