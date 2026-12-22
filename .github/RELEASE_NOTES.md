## PBSGui 0.4.0-cs.rc.23

- Manual, scheduled and install-when-idle application updates are allowed when no active jobs/restores are running, even when SQL uploads remain pending.
- Pending SQL operations are shown as informational recovery notes rather than installation blockers. Staged backup files, signed recovery journals, checkpoints, configuration and credentials are retained across the update. Resume the job afterward to reconcile completion metadata and upload/confirm the retained backup before any new backup.
- Active-operation exclusion, staged configuration-restore protection, package verification and rollback remain enforced.

Targeted updater admission, shared UI and isolated updater-package preservation checks cover this change. No production SQL files, recovery records or services were changed during local validation. This expedited candidate skips broad CI validation; both Windows installers must pass payload extraction/hash verification before publication.
