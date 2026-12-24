# Relay agents and updates

Relay agents have their own navigation tab, consolidating the previous Backup Services
controls. SQL Servers contains saved connections; Discover opens a separate form for
local/network discovery and probe results.

Settings > Application updates > **Update relay agents as soon as possible** defaults
to enabled, independently of automatic controller installation. After the controller is
updated, idle enrolled Windows services are updated to its exact release from the
configured repository. Disable this setting to use each relay's **Update relay** button
manually. Controller jobs and agent sessions must be idle. New agent work is refused
during installation. Existing staging files, recovery records and enrollment are retained.

Older compatible relay protocols continue running existing features with a version
warning; new features require updating. A breaking protocol mismatch keeps the
authenticated management connection visible but disables backup/restore/staging commands
until updating. Outdated relays do not block the controller upgrade. Unknown future
management formats may require local installation.

Pre-RC29 agents require one local service-only installer upgrade to gain remote-update
support; the disabled button explains this. Agents need access to GitHub release assets.
Updates verify the published ZIP and SHA-256 metadata before using the existing service
installer and rollback helper. No SQL permissions are added. Only administrators can
queue updates. Manual queues/status are runtime state; requeue after controller restart.

After a controller update, the browser waits for the target version and engine readiness,
then opens a fresh sign-in page with the new version in its cache-busting URL. The previous
session is discarded during the readiness check; late old-session responses cannot lock
a newer login. The installation screen is persisted before sending the install request.
