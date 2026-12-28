# Restricted SQL backup credentials and native staging

Routine backups now issue native BACKUP DATABASE / BACKUP LOG to disk, then upload
the exact completed file and metadata to PBS. VDI remains available for restores
with separate temporary elevated credentials. No routine sysadmin grant is
required. Existing jobs, snapshots, connections and keys are retained. Configure
native staging before the next SQL backup; missing staging stops with setup
instructions instead of falling back to privileged VDI backups.

## Guided creation

In **SQL Servers**, add or edit a connection and select **Test connection**.
When the login has sysadmin or effective CONTROL SERVER, **Credential Setup**
appears after **Connection**. **Set up backup credentials** also opens this step.

1. In **Connection**, enter the SQL or Windows credentials that can provision
   the backup login. PBSGui selects these temporary credentials by default in
   **Credential Setup**. You can choose a different provisioning identity there.
2. In **Credential Setup**, select the runtime account type. Enter a SQL backup
   login and leave its password blank to generate one for a new login, or supply
   the password for an existing dedicated SQL login. To map a Windows account,
   supply that existing domain identity and password. SQL login creation
   requires mixed mode.
3. Select **Read identity and databases**. Verify the setup identity, select
   databases and choose optional transaction-log backups or VIEW SERVER STATE.
   **Review login and grants** identifies the changes for each SQL host. Approve
   discovered replicas and their certificate fingerprints before continuing.
4. Check the confirmation and select **Execute credential setup**. This applies
   SQL changes immediately. PBSGui authenticates an existing dedicated login
   before adding grants and preserves its password. A new Windows mapping
   requires an existing Windows account. For Always On, database grants are
   applied on the writable primary and replicate with the database.
5. Configure **SQL Staging**, then verify the checklist in **Review & save**.
   A failed staging check shows the affected host and its PowerShell repair.
   **Run remote** uses the relay's staging command and reports its result below
   the script. Save when the backup checks pass. PBSGui switches the connection
   to the verified backup login at this point. Closing the editor clears its
   temporary passwords. SQL changes already executed on the server remain.

Setup requires effective CONTROL SERVER on the reviewed instances and CONTROL
on the selected writable databases. PBSGui grants the backup login CONNECT,
BACKUP DATABASE and, when selected, BACKUP LOG. Transaction-log backups need
a compatible recovery model and a base full backup. **Grant VIEW SERVER STATE**
adds optional server diagnostics. Certificate-signed helpers supply scoped
metadata when this option is off. Runtime setup rejects a login with effective
CONTROL SERVER or sysadmin.

**Repair metadata helpers for existing backup accounts** repairs the bounded
helpers while preserving existing logins and passwords. Browser provisioning
requires HTTPS and explicit credentials. The desktop and CLI also have an
invoking-user helper for integrated administration. The CLI offers
`sql credentials CONNECTION_ID` and a guided SQL menu.

If a multi-instance setup stops partway through, the result names the affected
hosts. Review the installed login and existing identity mappings before
retrying. An existing SQL login requires its current password.

## Agent-free DB01 / DB02

Keep a single saved DB01 connection. Enable **Follow the current Always On
primary / eligible backup replica**, include DB02 as its reviewed replica endpoint,
and configure a dedicated staging share on the DB01 engine host:

| Setting | Example |
| --- | --- |
| SQL-visible staging | `\\DB01\PBSGuiSqlStaging$` |
| Engine-readable staging | `C:\PBSGuiSqlStaging` |
| Writers | Actual domain SQL service accounts, or `DOMAIN\DB01$` / `DOMAIN\DB02$` |

A failed staging check shows copyable folder, ACL and share commands. Run them elevated on the
staging host named in the result after reviewing identities. The folder must be outside PBSGui's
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

Update the controller and enrolled relay services to RC50 to use the relay SQL
connection capability. The linked relay is the default route. In **SQL Servers >
Connection**, you can select **Use a direct connection as primary**, or enable
direct fallback before SQL authentication if the relay cannot open the
connection. Configure the direct staging paths for remote SQL hosts before
saving fallback. On each agent, you can also use the staging CLI:

```powershell
pbsgui-engine relay staging --directory C:\PBSGuiSqlStaging --writer 'DOMAIN\SqlService'
```

Apply/review the printed ACL commands locally. Assign the matching relay agent to
the anchor or replica endpoint. The agent's locally configured root is
authoritative; a proxy can request only canonical operation UUID `.bak`/`.trn`
files, never arbitrary paths. The SQL connection remains TLS-protected end to end. PBS credentials remain on the controller. The engine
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
