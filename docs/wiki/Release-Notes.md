# PBSGui fork release notes

This page covers RC20, the baseline for the previous wiki refresh, through RC50.
These are prereleases. Use the published release page for installer downloads
and the full change list. See [Getting started]({{wiki}}/Getting-Started) for
package selection.

## RC50 · SQL setup, PBS snapshot browsing and staging cleanup

- **SQL Credential Setup.** Read the setup identity and databases, review the grants, and execute setup in step two. PBSGui can create a dedicated backup login or verify an existing login and add grants while preserving its password. Full and optional transaction-log backup permissions are verified. **Review & save** saves the backup credentials to the connection.
- **Verification and relay repair.** Review the SQL hosts, backup login, database rights and staging checks. A failed staging check shows PowerShell for the affected host. On a relay, **Run remote** applies the built-in staging repair and displays its result.
- **SQL connection routes.** Linked connections prefer the relay. The connection editor offers direct primary routing and an opt-in direct fallback if relay startup fails.
- **Browse & restore.** Browse snapshots by host or job across the accessible namespaces of a configured PBS repository, including backups whose PBSGui jobs were deleted. Restore supported file backups, export SQL backups, and open PBS tooling for native PBS archives.
- **Settings > Cleanup.** Sort retained SQL staging by age, size, host or status. Review the impact and type `delete` to remove the selected item. Active operations are protected and cleanup is audited.
- **Header alerts.** Select a red or yellow icon to see its matching alerts. Viewed alerts clear for the page session and reappear when an issue changes or recurs.

Update the controller with the online installer, then update enrolled SQL-host services with the matching RC50 service installer. A relay must support the RC50 SQL connection capability before it can carry SQL traffic. Direct staging for a remote SQL host requires a protected UNC path and a controller-readable folder.

Restoring encrypted snapshots requires the backup recovery key when a saved job key is unavailable. A successful SQL staging verification checks the configured access and permissions. The first backup exercises SQL Server's actual write access. Live SQL, relay and PBS qualification remains environment-specific.

[RC50 release]({{repo}}/releases/tag/v0.4.0-cs.rc.50) · [SQL credential setup]({{wiki}}/SQL-Credentials#guided-creation) · [Browse and restore]({{wiki}}/SQL-Restore-and-Tasks#browse-pbs-snapshots) · [Staging cleanup]({{wiki}}/Reports-and-Job-Maintenance#manual-staging-cleanup)

## RC49 · SQL backup login field placement

- **New backup login** appears below **Runtime account type** when generating a SQL login. Windows account mapping shows its own fields in the same place.
- **Repair metadata helpers** hides the account creation fields and preserves existing logins and passwords.

Upgrade the controller to RC49. In **SQL Servers**, add or edit a connection and open **Credential Setup** to review the fields for each account type. Live SQL validation is left to the operator.

[RC49 release]({{repo}}/releases/tag/v0.4.0-cs.rc.49) · [SQL credential setup guide]({{wiki}}/SQL-Credentials#guided-creation)

## RC48 · Outbound proxy and controller-delivered relay updates

- **Settings > Outbound proxy** defaults to the system proxy for the service account. Admins can set one HTTP or HTTPS proxy and optional bypass hosts for PBSGui outbound HTTP.
- With a global proxy configured, the controller downloads and verifies the relay package and sends it over the existing enrolled connection. In system mode each relay downloads through its local settings.

Upgrade the controller to RC48. Upgrade older relays once with **Push upgrade** or the service-only installer before using controller delivery. Explicit proxy URLs are configured without embedded credentials. Windows system mode supports static proxy settings and proxy environment variables. SQL, PBS backup streams, SMTP and browser downloads use their normal connections.

[RC48 release]({{repo}}/releases/tag/v0.4.0-cs.rc.48) · [Outbound proxy guide]({{wiki}}/Automatic-Updates#outbound-proxy)

## RC47 · Release compatibility, relay replacement and status indicators

- **GitHub repository source** offers `sol1/pbsgui` (Default), `Cormier-Solutions-LLC/pbsgui` (Experimental), and **Add a repo**. Existing repository selections stay selected.
- Changing a repository or release channel requires an exact release. The review names the relays, SQL connections, and jobs affected and offers **Cancel** and **Continue**.
- Use **Install on a server** or **Replace relay** to install the matching relay build with its verified enrollment and staging data. Incompatible relay paths remain unavailable until a compatible agent authenticates again.
- Application headers use a red circled exclamation for errors and available updates and a yellow one for warnings, including excessive SQL permissions recorded by a saved connection check.

Upgrade the controller to RC47 and open **Settings > Application updates > Update checks**. Apply the selected release from **Available update**. Automatic controller and relay upgrades pause while the switch is pending. Releases without compatibility information, including older original desktop installers, require manual installation. Run the connection check and save in RC47 to record a SQL permission warning.

[RC47 release]({{repo}}/releases/tag/v0.4.0-cs.rc.47) · [Automatic updates guide]({{wiki}}/Automatic-Updates) · [Relay replacement guide]({{wiki}}/Relay-Updates)

## RC46 · SQL Credential Setup

- **Test connection** inserts **Credential Setup** after **Connection** for logins with sysadmin or effective CONTROL SERVER. Staging paths and Windows file writers have their own step.
- PBSGui reuses the SQL or Windows credentials entered in **Connection** as the temporary provisioning administrator by default. You can choose a different administrator and confirm the final reviewed grants before they are applied.
- `VIEW SERVER STATE` is an opt-in grant when creating a backup login. A login with that permission alone skips Credential Setup.

Upgrade the controller to RC46. Open **SQL Servers**, add or edit a connection and select **Test connection**. Browser-based provisioning requires HTTPS. Test readiness against your SQL Server and staging folder before the next scheduled backup.

[RC46 release]({{repo}}/releases/tag/v0.4.0-cs.rc.46) · [SQL credential setup guide]({{wiki}}/SQL-Credentials#guided-creation)

## RC45 · Reports and column filters

- **Reports** has a Settings-style landing page with a **View** button for each of six reports.
- Each report has a shared toolbar with filters on the left, **Refresh** and **Download CSV** on the right, and **Back to reports** above it.
- Click a column heading to sort. Its funnel opens a text, choice, date, or numeric filter. Each CSV contains all matching rows in the selected order.
- The Outcome filter also applies to the totals in Overview and Phase breakdown.

Upgrade the controller to RC45 and open **Reports**. Select **View** on any card. Older history retains its original measurement coverage and storage access still depends on the saved credentials.

[RC45 release]({{repo}}/releases/tag/v0.4.0-cs.rc.45) · [Reports guide]({{wiki}}/Reports-and-Job-Maintenance#reports)

## RC44 · Relay hosts in SQL Servers and restore

- **SQL Servers** lists relay hosts that need a connection. **Add connection**
  prefills the reported host and relay. Use **Backup service** on a saved
  connection to link a relay to that SQL instance.
- **Browse & restore** labels SQL jobs with the source connection and relay.
  The restore target picker labels saved targets by relay and shows hosts
  that still require a saved SQL connection.

Upgrade the controller to RC44. Save or link the SQL connection before using
the host as a restore target. The restore wizard still verifies the target SQL
instance and restore credentials. Existing compatible relay services can
continue using the current protocol.

[RC44 release]({{repo}}/releases/tag/v0.4.0-cs.rc.44) · [SQL restore wizard]({{wiki}}/SQL-Restore-and-Tasks)

## RC43 · Staging drive and parent diagnostics

- Check the destination from the Windows relay process that creates and
  protects the folder. Report an unavailable drive, a missing or unreadable
  parent, or an existing target.
- List local drives visible to the relay when the selected drive is missing
  or unavailable to the service account.

Upgrade the controller and relay to RC43, then reopen **Relay agents >
Configure** and save the staging path again. A mapped drive from another
Windows session can still be unavailable to the relay service.

[RC43 release]({{repo}}/releases/tag/v0.4.0-cs.rc.43) · [Configure staging]({{wiki}}/Backup-Services#change-a-relays-staging-folder)

## RC42 · Configure relay staging folders

- Admins can create and select a new dedicated staging folder on a connected
  SQL host from **Relay agents > Configure**.
- The relay applies permissions for the selected SQL Server service accounts.
  Existing staging files stay where they are. Active work and pending SQL
  backups block a folder change.

Update the controller and relay service to RC42. In **Configure**, enter a
new local folder under an existing parent, select the SQL service accounts
and save. Reopen **Configure** to verify the path before the next backup.
Older relays still support editing writer access at their current path.

[RC42 release]({{repo}}/releases/tag/v0.4.0-cs.rc.42) · [Configure staging]({{wiki}}/Backup-Services#change-a-relays-staging-folder)

## RC41 · Relay configuration replies

- Close the relay configuration and staging connections cleanly after sending
  the reply. This prevents Windows error 10054 from discarding the reply while
  the relay still appears connected.

Upgrade the controller and bring the SQL-host relays to RC41 while jobs and
transfers are idle. If the relay update cannot start, run the service-only
installer locally with enrollment and staging blank. After reconnection, open
**Configure** to verify that the SQL host responds.

[RC41 release]({{repo}}/releases/tag/v0.4.0-cs.rc.41) · [Relay updates]({{wiki}}/Relay-Updates)

## RC40 · Relay update completion

- Keep watching for an authenticated relay to report the exact expected version
  when the update session closes during restart. Verified reconnection clears
  the pending update and stale status.
- Read the installer result after the relay service restarts. The service
  resumes accepting configuration and backup sessions after the helper reports
  a result. An installation awaiting its result continues to defer work.

Upgrade the controller with the online installer while jobs and transfers are
idle. For an older relay stuck in the installing state, run the RC40 service
installer locally with enrollment and staging blank. Verify that the relay
reconnects and opens **Configure**.

[RC40 release]({{repo}}/releases/tag/v0.4.0-cs.rc.40) · [Relay updates]({{wiki}}/Relay-Updates)

## RC39 · Per-host controller firewall rules

- When an admin enrolls a relay on a Windows controller, PBSGui allows its
  confirmed source IP to reach the engine on the relay TCP port, on Domain and
  Private profiles. Use one IP or a DNS name that resolves to one IP.
- Manual and managed setup can specify that source address. WinRM setup reviews
  the resolved source IP before confirmation and checks reachability before
  copying files. Unlinking removes the PBSGui-owned rule for that enrollment.
- Offline registrations display **Offline**. PBSGui identifies a legacy relay
  after it connects and reports its capabilities.

Upgrade the Windows controller with the online installer when jobs, restores
and transfers are idle. Supply the IP the controller actually sees if the SQL
host has multiple addresses or uses NAT. Local Group Policy can still block
relay traffic. Verify the first connection from the intended SQL host.

[RC39 release]({{repo}}/releases/tag/v0.4.0-cs.rc.39) · [Service enrollment]({{wiki}}/Backup-Services) · [Remote installation]({{wiki}}/Remote-Service-Installation)

## RC38 · Service installer staging and certificate review

- Browse for the local parent folder for a new service staging directory. Setup
  suggests an editable path with a new `PBSGuiSqlStaging` child folder. Leave
  the staging field blank during an upgrade to keep the saved location.
- Review and copy the complete SHA-256 fingerprint from the read-only,
  wrapping certificate details. The acceptance checkbox fits above the footer.

For an existing SQL host, run the service-only installer while jobs, restores
and transfers are idle. Retain its enrollment and saved staging folder. For a
new SQL host, select the enrollment JSON and verify the controller fingerprint
before accepting it. Verify pairing on the intended SQL host.

[RC38 release]({{repo}}/releases/tag/v0.4.0-cs.rc.38) · [Backup-service setup]({{wiki}}/Backup-Services)

## RC37 · Manual installation and encrypted relay registry

- Read the existing encrypted controller service registry through PBSGui's
  configuration storage. This restores Relay agents, enrollment and the SQL
  Servers **Backup service** picker for affected controllers.
- Download the matching service-only installer and create and download the
  private enrollment JSON from the manual or managed installation screen.
  Existing relays use the installer with their current enrollment.
- Use **Delete registration** on an offline relay to revoke a failed enrollment.
  Remove any SQL connection or replica bindings first. Remote software and
  staged backups are retained.

Upgrade the controller with the online installer while jobs, restores and
transfers are idle. Keep the current configuration and machine key. Sign in
again, confirm the relay inventory loads, then retry the SQL service picker or
manual installation. Verify installation and pairing on the intended SQL host.

[RC37 release]({{repo}}/releases/tag/v0.4.0-cs.rc.37) · [Remote service installation]({{wiki}}/Remote-Service-Installation) · [Service enrollment and cleanup]({{wiki}}/Backup-Services)

## RC36 · Remote service diagnostics

- After a failed WinRM verification, the wizard shows the target, the error category,
  a sanitized message and remediation help. Copy or download the read-only script
  when offered. Retry repeats verification and preserves reviewed options when
  applicable. Rejected credentials or an expired review require fresh verification.
- Manual and managed installation guide the operator through verified service
  setup and certificate fingerprint review. The permission check now distinguishes
  read and execute access from rights that can change installation files or permissions.
- The Windows release workflow passed installer extraction, update staging, and
  package lifecycle checks. Both downloads matched their published SHA-256 digests.
  The installers are unsigned. Production WinRM installation still requires testing
  in the intended environment.

[RC36 release]({{repo}}/releases/tag/v0.4.0-cs.rc.36) · [Remote service installation with screenshots]({{wiki}}/Remote-Service-Installation)

## RC35 · Upstream sync and installer selection

- Sync seven upstream commits through `4f53e24` while retaining fork behavior.
  CI uses the checked-in dependency lockfile.
- App and relay updates, CLI component setup and controller deployments use the
  release packaging documented in the [updates guide]({{wiki}}/Automatic-Updates).
  RC35 prefers the matching online installer when an EXE and a legacy ZIP are both
  available. A changed asset or digest invalidates the cached download.

[RC35 release]({{repo}}/releases/tag/v0.4.0-cs.rc.35)

## RC34 · Push upgrade all

- Review and queue up to 64 existing, connected, managed relays in one maintenance
  window. Review host DNS names and access checks individually before confirming.
  The controller prepares one verified package and upgrades the ready relays
  sequentially, with a separate result for each relay.
- The queue continues if the browser closes. After a controller restart or a
  timeout, inspect Tasks and the target before retrying.

[RC34 release]({{repo}}/releases/tag/v0.4.0-cs.rc.34) · [Relay updates]({{wiki}}/Relay-Updates)

## RC33 · Push upgrade an existing relay

- Push the controller's published version to an existing enrolled relay, including
  an older relay that previously required ZIP assets. Verify the enrolled host,
  existing binary and service path using approved WinRM HTTPS or domain Kerberos.
  One-time Windows administrator credentials are required.
- Upgrade with jobs, restores and transfers idle. Configuration, enrollment,
  keys and staging data are preserved. Success requires the relay to reconnect
  at the expected version.

[RC33 release]({{repo}}/releases/tag/v0.4.0-cs.rc.33) · [Relay updates]({{wiki}}/Relay-Updates)

## RC32 · Two-installer releases

- The fork publishes the online controller setup EXE and the SQL-host service EXE.
  The controller setup downloads WebView2 only when Desktop needs it. Updaters
  verify the GitHub SHA-256 digest before extracting the online installer.
- For a controller or relay on RC31 or earlier, install a current matching EXE
  manually once to move to installer-only releases. RC33 or newer controllers can
  also push the update to enrolled older relays with approved WinRM access.
- Authentication diagnostics omit usernames, and remote install responses are kept
  out of browser session storage. Authorized users can find operation history in Tasks.

[RC32 release]({{repo}}/releases/tag/v0.4.0-cs.rc.32) · [Automatic updates]({{wiki}}/Automatic-Updates)

## RC31 · Configuration encryption and recovery

- Encrypt settings, jobs, connections, user records, relay configuration and
  managed TLS private keys at rest. Windows protects the configuration key using
  machine-scope DPAPI and restricted directory permissions. Normal upgrades and
  uninstall/reinstall retain the key.
- Save a password-encrypted configuration backup after upgrading and store the
  password separately. Recovery to a different Windows installation uses the
  protected export and documented key recovery commands.

[RC31 release]({{repo}}/releases/tag/v0.4.0-cs.rc.31) · [Configuration encryption]({{wiki}}/Configuration-Encryption)

## RC30 · Remote service setup, guided SQL restore and Tasks

- Bootstrap a fresh SQL-host service over an existing approved WinRM listener.
  Manual enrollment accepts the controller's reviewed SHA-256 fingerprint.
- The five-step SQL restore wizard covers target credentials, destination, recovery
  model, file placement and a post-restore action. Overwrite requires a verified,
  retained safety copy. Task history retains exact-run logs, outcomes and recovery
  details. Full and point-in-time restore still require live environment testing.
- Update handoff uses startup readiness to return to fresh sign-in, with Reconnect
  now available. Current phases show historical, elapsed, live total and remaining
  time. The release also hardens update links and Windows snapshot handling.

[RC30 release]({{repo}}/releases/tag/v0.4.0-cs.rc.30) · [SQL restore and Tasks]({{wiki}}/SQL-Restore-and-Tasks) · [Security review]({{wiki}}/Security-Alert-Review)

## RC29 · Compatible installation and relay updates

- Install all selects the available compatible interfaces, including Web and CLI
  on Server Core. SQL discovery opens in a separate dialog.
- Add automatic and manual relay updates. Older protocol-compatible relays keep
  working with a version warning. A pre-RC29 relay needs a service installer or
  the controller push upgrade introduced in RC33.
- Preserve the update progress screen during restart and return to a fresh sign-in
  with the new versioned assets.

[RC29 release]({{repo}}/releases/tag/v0.4.0-cs.rc.29) · [Installation choices]({{wiki}}/Installation-Choices) · [Relay updates]({{wiki}}/Relay-Updates)

## RC28 · Reports, live jobs and staging maintenance

- Add a resizable live-job dock, paged run history with filters and exact-run log
  downloads, plus Reports for outcomes, runtimes, committed sizes, capacity and
  retained staging.
- Add opt-in recovery with a fresh full and guarded staging cleanup after a
  verified replacement full. Cancel and delete include explicit retention choices.
  Deleting a job keeps destination backups, keys and run history.
- Upgrade waits for every active or pausing job. The update handoff remains visible
  while services restart.

[RC28 release]({{repo}}/releases/tag/v0.4.0-cs.rc.28) · [Reports and job maintenance]({{wiki}}/Reports-and-Job-Maintenance)

## RC27 · Pause for updates and component versions

- Pause SQL jobs at a database boundary after the current database and its upload
  finish. Resume skips committed databases and retains the requested backup kind.
  File and configuration jobs finish the current backup before pausing.
- Show engine, interface and loaded UI versions separately, with a warning when
  they differ.

[RC27 release]({{repo}}/releases/tag/v0.4.0-cs.rc.27) · [Pause and resume]({{wiki}}/Pause-and-Resume)

## RC26 · Job logging and runtime estimates

- Settings adds SQL INFO output, percentage thresholds, quiet-period heartbeats,
  estimated durations and configurable detailed-log retention. Run outcomes and
  duration summaries survive log cleanup.
- Send logs to a UDP, TCP or certificate-verified TLS syslog receiver. A test
  action and counters help verify delivery.

[RC26 release]({{repo}}/releases/tag/v0.4.0-cs.rc.26) · [Job logging]({{wiki}}/Job-Logging)

## RC25 · Day-zero reset and startup readiness

- Reset a job's local tracking after preview and typing `CONFIRM`. The next run
  requires a full. Staged payloads, destination backups and run history are retained.
- Web and desktop share startup readiness. Shared assets are versioned, and the
  job editor uses a persistent footer.

[RC25 release]({{repo}}/releases/tag/v0.4.0-cs.rc.25) · [Application workflows]({{wiki}}/Application-Workflows)

## RC24 · Recover an interrupted SQL backup

- Review and retain an interrupted operation when exact history and live activity
  checks confirm it qualifies. Preserve the payload, journal and checkpoint, then
  require a new full for that database. Completed backups awaiting upload remain
  eligible for normal reconciliation.

[RC24 release]({{repo}}/releases/tag/v0.4.0-cs.rc.24) · [SQL credentials and recovery]({{wiki}}/SQL-Credentials)

## RC23 · Update while SQL uploads are pending

- Install updates once active jobs and restores stop, even when SQL uploads remain
  pending. Resume the affected job after updating to reconcile completion and
  finish the retained upload.

[RC23 release]({{repo}}/releases/tag/v0.4.0-cs.rc.23) · [Automatic updates]({{wiki}}/Automatic-Updates)

## RC22 · Reopen live job output and repair SQL metadata

- Reopen retained output for manual or scheduled jobs after a reload or from a
  second session. Run identifiers keep output and cancellation tied to the exact job
  attempt. Metadata requests have deadlines and separate capacity from live controls.
- Refresh pending SQL metadata with saved or one-time credentials. Preview a scoped
  helper repair and explicitly apply it for a saved SQL connection when needed.

[RC22 release]({{repo}}/releases/tag/v0.4.0-cs.rc.22) · [SQL credentials and recovery]({{wiki}}/SQL-Credentials)

## RC21 · Sign-in recovery and conditional SQL staging

- Local users with a recovery email can request a single-use password reset or
  sign-in link over configured SMTP and an HTTPS public URL. Links expire after
  ten minutes. Proxmox users recover through Proxmox.
- SQL setup puts Backup Options second and shows Staging when selected or when
  VDI fallback is enabled. Settings and update notices refresh across tabs after sign-in.

[RC21 release]({{repo}}/releases/tag/v0.4.0-cs.rc.21) · [Local accounts]({{wiki}}/Local-Accounts) · [Application workflows]({{wiki}}/Application-Workflows)

## RC20 · Shared Settings and SQL backup options

- Restore shared listener, firewall and certificate settings, and add guided
  notification integrations and the users grid. New SQL connections default to
  VDI with optional SQL staging fallback.
- Introduce the whole-number `0.4.0-cs.rc.N` release tags, shared version stamping,
  and a single release version in the interface.

[RC20 release]({{repo}}/releases/tag/v0.4.0-cs.rc.20) · [Application workflows]({{wiki}}/Application-Workflows)

Earlier release and test history is available in [Change history]({{wiki}}/Change-History).
