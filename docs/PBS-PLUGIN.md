# First PBS plugin integration

This branch starts at `f65934451caa6c80998a2545042ef538af6607d5` on
`codex/development`. It is the first reference integration for the
[PBS framework fork](https://github.com/cormierconsulting/proxmox-backup/tree/codex/plugin-protocol).
The [framework wiki](https://github.com/cormierconsulting/proxmox-backup/wiki)
is the publication target for protocol and implementation status. Until its
first page is initialized, the reviewed source is available in the
[framework documentation](https://github.com/cormierconsulting/proxmox-backup/tree/codex/plugin-protocol/docs/wiki).

## Implemented

- Strictly declarative remote-agent manifest in `plugins/pbs/manifest.json`.
- `GET /api/plugin/manifest` returns discovery metadata behind existing web
  authentication, host and origin validation. This describes intended adapter
  capabilities; it does not mean the protocol operation transport is implemented.
- Existing Windows engine, desktop, CLI, relay and web behavior is preserved.

## Mapping to existing engine requests

| Capability | Existing engine requests | PBS adapter work |
| --- | --- | --- |
| jobs.read / jobs.write | ListJobs, SaveJob, DeleteJob | Schema conversion, revisions, scoped credentials |
| jobs.run / tasks.cancel | RunJob, CancelJob | Idempotent dispatch, task identity and cancellation |
| tasks.read | ListRunning, streamed replies | Durable cursor, redaction and PBS task bridge |
| snapshots.read / files.restore | ListSnapshots, ListFiles, Restore | Backup scope, explicit destination approval |
| sql.discover / sql.restore | DiscoverSql, CheckSql, GetSqlRestoreWindow, RestoreSql, RestoreSqlToFile | Typed SQL inventory, PITR and overwrite approval |
| notifications.configure | GetNotifications, SaveNotifications, TestNotification | Secret references and destination controls |
| metrics.read / relay.read | GetMetrics, ListRelayAgents | Read-only inventory and health |

Capability names are protocol identifiers, not permission grants. Discovery is
authenticated today using pbsgui's existing browser session. A future dedicated
mTLS adapter must replace that transport for server-to-server operation; PBS must
never reuse the unrestricted `/api/request` bridge as a plugin API.

## Next milestone

Implement one-time enrollment, mTLS agent identity and an allowlisted operation
dispatcher, then expose job inventory in PBS. Persist operation IDs before
execution to prevent duplicate backup or restore dispatch after a reconnect.
Encryption keys stay on the Windows host. Never expose GetEncryptionKey or
arbitrary engine requests through this integration. Installer artifacts must be
signed, immutable and digest verified before PBS offers deployment. No installer
artifact or signature is claimed by this initial manifest.
