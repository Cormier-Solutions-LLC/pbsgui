# Restricted SQL backup credentials and native staging

Routine backups now issue native BACKUP DATABASE / BACKUP LOG to disk, then upload
the exact completed file and metadata to PBS. VDI remains available for restores
with separate temporary elevated credentials. No routine sysadmin grant is
required. Existing jobs, snapshots, connections and keys are retained. Configure
native staging before the next SQL backup; missing staging stops with setup
instructions instead of falling back to privileged VDI backups.

## Guided creation

In **SQL Servers**, add or edit a connection and select **Test connection**.
If the account has sysadmin or effective CONTROL SERVER, **Credential Setup**
appears immediately after **Connection**. You can also open it with **Set up
backup credentials**.

Choose **Runtime account type** first. **Generate a SQL login and password**
shows **New backup login** below the dropdown and suggests `pbsBackupUser`.
**Map an existing dedicated Windows account** shows the Windows identity and
its password in the same place. **Repair metadata helpers for existing backup
accounts** hides account creation fields and preserves existing logins and
passwords. When creating an account, select the databases and any optional
transaction-log or VIEW SERVER STATE grant.

PBSGui uses the SQL or Windows credentials entered in **Connection** as the
temporary provisioning credentials by default. Clear **Use the credentials
entered in Connection** to supply a different administrator. Then select SQL
Staging in **Backup Options**, enter the folder paths and Windows file writers
in **Staging**, and verify the final preview in **Review & save**. The CLI
offers `sql credentials CONNECTION_ID` and a guided SQL menu.

After a successful preview, tick the review confirmation to enable **Create
required credentials**. If creation remains blocked, the message beside the
button identifies existing login names, insufficient temporary administrator
permissions, Windows-only authentication, or replicas that still need review.
Resolve those requirements and preview again. Editing the setup requires a new
preview and confirmation; existing logins are never overwritten.

The preview shows numbered instructions and copyable PowerShell scripts by
default. Scripts use the current paths, selected databases, Windows writer
identities and reviewed endpoints, and prompt for missing values. Each step
explains where to run it and what it changes. **See JSON** reveals the raw
response for troubleshooting. Scripts are displayed for review, never run by
the browser. Existing-login conflicts show the metadata-repair path; offline
new-account scripts are offered only when that conflict is absent.

When preview discovers another Always On replica, it reads the endpoint's
certificate and prompts to add the replica and trust that exact fingerprint.
Accepting adds it to the same connection and reruns preview automatically.
Declining keeps creation blocked until the replica is reviewed. Each prompt
shows the server, port, certificate identity, validity dates and SHA-256.

Desktop/CLI first use the invoking Windows user, through a helper process running
as that user. The preview shows the actual SQL identity. If that identity lacks
permission, enter temporary SQL or Windows administrator credentials. Browser
setup requires explicit temporary credentials and HTTPS. They are never saved.

The preview checks effective CONTROL SERVER on every approved instance and CONTROL on selected databases at their writable primaries. AG secondaries receive users/grants through replication; every selected database must have an approved writable primary. The checks use effective permissions;
membership in sysadmin is not the check. Runtime grants are selected-database
CONNECT, BACKUP DATABASE, and optionally BACKUP LOG. Certificate-signed master
procedures expose database-scoped state/topology and operation-correlated backup
history. By default, the certificate principal holds the broad metadata
permissions. The optional VIEW SERVER STATE grant lets a new backup login read
server-wide status and diagnostics and does not trigger Credential Setup on its
own. Application table access is denied. A newly
created SQL password is saved only in the engine credential store, never returned
to the browser or command output.

SQL logins require mixed mode. Windows-only instances can map an existing dedicated
Windows account with its runtime password. No domain account is created and mixed
mode is never enabled automatically. Manual service/computer-account mapping is
available through the offline SQL instructions; review that identity's existing
privileges first. Existing logins/users are never reset or silently adopted.

For Always On, review the actual TCP port and certificate of every discovered
replica inside the same connection. Preview/accept each untrusted certificate
before applying. A normal valid certificate needs no override. The same generated
login SID is installed on each reviewed instance; database users/grants are applied
on writable primaries and carried by AG replication. Partial cross-instance setup
is reported. Remove only newly created unused users/login before retrying after a
failure; do not remove an account used by another job. Never reset a conflicting
existing account to bypass this check.

## Agent-free DB01 / DB02

Keep a single saved DB01 connection. Enable **Follow the current Always On
primary / eligible backup replica**, include DB02 as its reviewed replica endpoint,
and configure a dedicated staging share on the DB01 engine host:

| Setting | Example |
| --- | --- |
| SQL-visible staging | `\\DB01\PBSGuiSqlStaging$` |
| Engine-readable staging | `C:\PBSGuiSqlStaging` |
| Writers | Actual domain SQL service accounts, or `DOMAIN\DB01$` / `DOMAIN\DB02$` |

The wizard displays copyable folder/ACL/share commands. Run them elevated on the
staging host after reviewing identities. The folder must be outside PBSGui's
configuration directory, owned by Administrators/SYSTEM, and accessible only to
those identities and explicitly listed SQL writers. Virtual SQL service accounts
and LocalSystem access remote shares using the SQL host's domain computer account.
Use an encrypted SMB share and restrict SMB inbound access to the SQL hosts.
TDS access to the reviewed SQL endpoints and SMB access from SQL to DB01 are still
required. No PBSGui install or separate saved DB02 connection is required.

On SQL Server 2019, point-in-time base full backups route to the current primary.
Eligible secondary copy-only full backups and log backups are selected only when
supported; Basic AG backups use the primary. A changed recovery fork forces a new
base full. A DB01 outage also removes its staging/engine service, so this is not a
replacement for a highly available backup coordinator.

## Existing relay deployments

Update proxy and agents together (relay protocol 2; engine IPC v12). On each agent:

```powershell
pbsgui-engine relay staging --directory C:\PBSGuiSqlStaging --writer 'DOMAIN\SqlService'
```

Apply/review the printed ACL commands locally. Assign the matching relay agent to
the anchor or replica endpoint. The agent's locally configured root is
authoritative; a proxy can request only canonical operation UUID `.bak`/`.trn`
files, never arbitrary paths. SQL/PBS passwords remain on the proxy. The engine
checks the registered relay hostname against the physical SQL host before starting
a native backup, preventing an incorrect relay mapping from staging on another node. File transfers
require a complete stream and a matching size/SHA-256 before finalization.

## Recovery and readiness

The engine checks ACLs, file access and free space before starting. SQL service
write access is proved by the native BACKUP itself. Metadata uses the unique
operation name and exact physical path, not the latest backup-history row.
Completed files and signed journals remain until PBS snapshot finalization is
acknowledged. Pending work is reconciled/uploaded before more backups of that
database; interrupted streams and missing metadata cannot finalize a snapshot.

```powershell
pbsgui-cli sql pending
pbsgui-cli sql readiness CONNECTION_ID --database Example
pbsgui-cli jobs run JOB_ID
```

When a password or SQL certificate changes, save the replacement password or
preview/accept the new certificate on the existing connection. Core 10 permits
these recovery updates while pending; it preserves the endpoint, login identity,
staging paths, database scope and replica mapping. Reconciliation uses the newly
reviewed pin. Creating a different account or retargeting the connection remains
blocked until pending work finishes.

Retry the original job after connectivity returns. Do not delete pending files,
clear encryption keys or change pending job destinations. Such mutations are
blocked while a pending journal exists. A network interruption during SQL BACKUP
may leave an uncertain operation: preserve its journal and SQL history until
completion can be established. A server-confirmed failed operation can be cleaned
and followed by a new base full. Never bypass uncertainty by deleting the journal.

Native BACKUP DATABASE / BACKUP LOG commands wait for SQL Server to finish even
when it sends no results for more than 30 seconds. The longer wait is scoped to
the backup statement; identity, topology and history queries retain their normal
timeout. Cancellation still drops the SQL connection and preserves the journal.
After upgrading from a command-timeout failure, retry the same job. PBSGui checks
the existing operation and uploads its completed backup before creating another;
if SQL still reports it active or completion cannot be proved, the pending files
are retained. Do not delete the staging files to force a retry.

Restores prompt for separate temporary SQL/Windows administrator credentials;
the saved backup login is never reused. Browser restores require HTTPS. Native
backup export/manual restore remains available without an agent on a remote
target. Direct VDI restore requires its existing local/relay SQL-host arrangement.

The package includes `New-PBSGuiSqlCredentialScript.ps1` and `sql-metadata/*.sql`
for offline setup. Run its generated SQL under a temporary provisioning identity,
review the returned runtime secret locally, and save it using the connection
secret prompt. Protect/delete any generated SQL output containing secrets.

Core 9 deliberately defers validation at the operator's request. Real SQL Server
2019 restricted-login backup/restore, failover and PBS outage tests require
explicit disposable targets and have not been claimed as completed.

## Repair existing metadata helpers

For existing backup accounts, select **Repair metadata helpers for existing backup
accounts** in the original connection's credential wizard. Enter temporary
administrator credentials, preview, confirm and select **Repair metadata helpers**.
This repairs the signing principal's catalog/state permissions without changing
backup logins, users, runtime passwords or saved connections. Every reviewed
endpoint is repaired. Then run saved backup readiness and retry the job.

## Global certificate setting

Admins can enable **Settings > Outbound TLS certificates > Ignore TLS certificate
errors globally**. It persists on this installation and applies to new SQL, PBS,
Proxmox and outbound relay connections immediately. Encryption remains enabled;
server certificates and fingerprints are not verified. Individual certificate
acceptance is unnecessary while enabled. Disabling restores normal validation.
The setting is off by default and is included in configuration backups.


## Recover an interrupted SQL staging backup

If an operation has no completed SQL history, retrying or refreshing its metadata
cannot establish a usable backup. Open SQL Servers, choose Refresh / repair
metadata for the original connection, and expand Recover an interrupted backup.
Load pending operations, select the exact database/operation, then Inspect.
Use the saved login or one-time SQL/Windows credentials; temporary passwords are
never saved. Only an application Admin can perform this action.

The preview checks the original approved SQL endpoint, completed history and
live operation activity, and shows the recorded file locations and local file
status. Active operations, completed backups and unavailable activity evidence
cannot be set aside. Completed backups continue through normal metadata refresh
and job resumption.

When the preview permits it, explicitly confirm and choose Retain operation.
The original signed journal and checkpoint are retained under
`%ProgramData%\pbsgui\pending-sql\retained`, with a signed reconciliation
record. Every staged backup file remains at its original location. Only the
active pending pointer is removed after retention is verified, and that
database's checkpoint is reset to require a new full backup. Run the original
job again. Other databases and uploaded backups are unchanged. Interrupted
retention can be retried; a stale replay cannot affect a newer operation.
