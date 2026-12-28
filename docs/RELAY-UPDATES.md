# Relay agents and updates

Relay agents have their own navigation tab, consolidating the previous Backup Services
controls. SQL Servers contains saved connections; Discover opens a separate form for
local/network discovery and probe results.

Settings > Application updates > **Update relay agents as soon as possible** defaults
to enabled, independently of automatic controller installation. After the controller is
updated, idle enrolled Windows services can update to its exact release from the
controller build's repository. Disable this setting to use each relay's **Update relay** button
manually. Controller jobs and agent sessions must be idle. New agent work is refused
during installation. Existing staging files, recovery records and enrollment are retained.

Older compatible relay protocols continue running existing features with a version
warning; new features require updating. A breaking protocol mismatch keeps the
authenticated management connection visible but disables backup/restore/staging commands
until updating. Outdated relays do not block the controller upgrade. Unknown future
management formats may require local installation.

Pre-RC29 agents require one local service-only installer upgrade to gain remote-update
support; the disabled button explains this. Agents need access to GitHub release assets.
From RC48, agents that receive updates through the [controller proxy](UPDATES.md#outbound-proxy)
only need to reach the enrolled controller. Upgrade older relays once by WinRM
or with the service-only installer before selecting the global proxy for relay updates.
Updates verify the published ZIP and SHA-256 metadata before using the existing service
installer and rollback helper. No SQL permissions are added. Only administrators can
queue updates. Manual queues/status are runtime state; requeue after controller restart.

Starting with RC40, a reset during the update response leaves the controller
waiting for the relay to report the exact requested version. A verified
reconnection completes the update. On the SQL host, the service reads the local
installer result after restart and resumes accepting SQL work after the helper
reports completion.

If an older relay stays connected but **Configure** reports that an update is
blocking the session, upgrade the controller and run the RC40 service-only
installer locally on the affected SQL host. Leave enrollment and staging blank
to retain their saved values.

If a connected RC40 or older relay reports Windows error 10054 when you open
**Configure** after refreshing status, update the SQL host to RC41 or newer.
RC41 closes the relay connection cleanly after sending the response. Verify
that **Configure** opens after the updated relay reconnects.

After a controller update, the browser waits for the target version and engine readiness,
then opens a fresh sign-in page with the new version in its cache-busting URL. The previous
session is discarded during the readiness check; late old-session responses cannot lock
a newer login. The installation screen is persisted before sending the install request.

Once both the controller and the relay reach RC42, Admin can change the
SQL-host staging folder in **Relay agents > Configure**. See
[Change a relay's staging folder](SERVICE.md#change-a-relays-staging-folder).

## Push upgrades from the controller

Starting with RC33, open **Relay agents > Push upgrade** to upgrade an existing
connected managed relay, including pre-RC32 agents that cannot consume EXE-only
GitHub releases. Upgrade the controller first; the push installs the matching
published controller version. No interactive installation is needed on the relay.

Starting with RC47, **Install on a server** also offers **Replace or update**
for existing relays. Select the enrolled relay, or open **Replace relay** on its
row to reinstall the controller build. The wizard verifies the authenticated
enrollment and the installed relay identity before replacing service files.
An offline or unpaired relay requires local service repair or re-enrollment.
SQL backup and restore paths that require it remain unavailable until an
authenticated, compatible relay reconnects.

1. Enter the SQL host DNS name and one-time **Windows administrator** credentials.
   These are Windows credentials, not the SQL backup login or `sa`. Use existing
   WinRM HTTPS with a validated certificate or domain Kerberos with an FQDN.
2. Verify access and review the existing host and protected service installation.
   Enrollment, staging and access fields are preserved and cannot be edited here.
3. Confirm **Push upgrade**. The controller requires idle jobs and transfers,
   sends checksum-verified service components and waits for the authenticated
   relay to reconnect at its version. Progress is retained in Tasks.

Existing configuration, machine protection keys, enrollment credentials and staged
backups are retained. No new enrollment, WIPE, staging cleanup, PATH, firewall,
TrustedHosts or certificate-verification change is requested. One-time Windows
credentials are not persisted. A failed or timed-out upgrade requires reviewing
the target before retrying; an installation is never automatically replayed.

The initial push path requires an existing managed relay in the protected
`Program Files\PBSGui` service location, an elevated remote administrator token,
and working WinRM. It does not enable remoting or relax UAC/security policies.

### Push upgrade all

Use **Relay agents > Push upgrade all** to review up to 64 relays with one set of
one-time Windows administrator credentials. Older connected managed relays are
selected by default. Offline, unmanaged, current, newer and unknown versions are
listed with a skip reason. Edit each server's DNS name if needed; domain Kerberos
requires its full DNS name. Use separate batches for servers needing different
credentials.

**Verify access** inspects each selected server without installing anything.
Failed access checks are excluded; review the per-server results, then confirm
**Push upgrades** for the ready relays. The controller prepares one verified
package and upgrades relays sequentially in a single idle maintenance window.
One failed relay does not prevent the remaining reviewed relays from being
attempted. A relay is successful only after it reconnects at the controller
version. Host, enrollment and executable identities are checked again before
each installation.

The queue continues when the dialog or browser closes. Individual results and
the batch summary are retained in **Tasks**. Windows credentials are held only
in the engine's current attempt and are never persisted. Restarting the controller
interrupts the queue; inspect Tasks and the relays before submitting another
batch. Failed installations are never replayed automatically. Existing
configuration, protection keys, enrollment and staged backups are preserved.
