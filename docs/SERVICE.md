# Install only the backup service on a SQL host

Install PBSGui management on your administration host. Install the separate
**PBSGui Backup Service** package on each SQL host that needs a local agent.
The service package contains one runtime executable, `pbsgui-engine.exe`, plus
installation/removal scripts and this guide. It installs no desktop, web host,
configuration application, backup CLI application or WebView2 runtime.

For guided WinRM installation or help choosing a manual deployment method, open
**Relay agents > Install on a server**. See [remote service installation](REMOTE-SERVICE-INSTALL.md)
for verification, diagnostics and manual options.

## Pair a SQL host

Use **Relay agents > Install on a server > Manual** to download the matching
service installer and create the private enrollment JSON in one place.

1. In PBSGui, open **Relay agents** as Admin. Enter a unique service name and
   the reachable controller hostname and relay port (normally `proxy:8317`).
   On a Windows controller, also enter this SQL host's source IP as seen by the
   controller, or a hostname that resolves to one IP. Confirming enrollment
   creates a Windows Firewall rule for that IP, relay TCP port and engine
   executable on Domain and Private profiles.
2. Review and download the private enrollment file. Browser enrollment requires
   HTTPS. It includes this service's credential and the pinned controller TLS
   fingerprint; keep it private and delete your download after successful pairing.
3. Run the service installer elevated on the SQL host and select that file.
   The interactive installer shows the controller, service name and SHA-256
   fingerprint. Compare it with the controller and check **I accept this controller
   certificate** to continue. Self-signed certificates are supported by pinning;
   accepting one does not disable verification of the exact fingerprint. Both
   colon-separated and compact SHA-256 fingerprints are accepted. If the file
   changes after review, installation stops before applying the enrollment.
   Alternatively, if you built a service ZIP, extract it and run:

   ```powershell
   .\Install-PBSGui.ps1 -Components Service -NonInteractive -EnrollmentFile .\DB01-enrollment.json
   ```

   On a fresh install, use **Browse…** beside the staging field to choose an
   existing local parent folder. Setup suggests a new `PBSGuiSqlStaging` child
   folder. Edit the full path if you want a different name, or leave the field
   blank to use the default. For scripted setup, use
   `-ServiceStagingDirectory D:\PBSGuiSqlStaging`.

   On an upgrade, leave staging blank to retain the saved location. An existing
   management installation cannot be silently converted to a service-only SQL host.
4. Refresh **Relay agents**, select the connected service and load its setup.
   Select the discovered local SQL Database Engine service identities allowed to
   write. Saving creates/protects the dedicated staging directory. It cannot
   adopt an existing unrelated directory or grant arbitrary Windows identities.
5. In **SQL Servers**, use **Add connection** beside a host under
   **Relay hosts without a SQL connection** to prefill the server and relay.
   For a saved connection, open its **Backup service** action to link the relay.
   Enter the SQL instance and credentials, configure its database scope, and
   save before setting up backup jobs or choosing it as a restore target. Admin runs manual backups/restores; Config edits settings,
   connections and jobs. Read-only can view status.

![SQL Servers with a connected relay host ready to add as a connection](screenshots/rc44-sql-relay-hosts.jpg)

## SQL connection routes

Update both the controller and the enrolled SQL-host service to RC50. A saved
SQL connection linked to a relay uses the relay for SQL traffic by default.
The agent opens a connection to its local SQL port and PBSGui verifies the SQL
certificate. For a named instance, enter its actual TCP port.

In **SQL Servers > Connection**, select **Use a direct connection as primary**
to bypass the relay for this connection. You can also enable **Fall back to a
direct connection if the relay cannot open the connection**. This fallback
applies during connection startup. Direct native staging on a remote SQL host
needs a protected UNC path and a controller-readable folder. Direct VDI
requires the controller and the SQL instance on the same host.

When backup verification reports a failed relay staging check, **Run remote**
uses the relay's built-in staging configuration command with the approved SQL
service identities. The result appears below the PowerShell instructions.

## Change a relay's staging folder

Upgrade the controller and SQL-host service to RC42 or newer. Sign in to the
controller as Admin and open **Relay agents > Configure** on the connected
service. Enter a new folder on a local SQL-host drive, such as
`D:\PBSGuiSqlStaging`. Its parent must already exist. Select the SQL Server
service identities that should write there and save.

![Relay Configure dialog showing an editable staging folder and selected SQL writer](screenshots/rc42-relay-staging-folder.jpg)

PBSGui creates the dedicated folder with restricted permissions and uses it
for subsequent native backups. It keeps the previous folder and its contents.
Wait for running jobs and transfers to finish and resolve pending SQL backups
for the host before saving a different folder. Older relays let you manage
writer access at their current path until they are upgraded.

Starting with RC43, the relay checks the drive and parent folder under the
PBSGui Backup Service account and reports the result in **Configure**. If the
relay cannot see the drive letter as a local volume, the error lists the local
drives it can see. A drive mapped in a Windows sign-in can be absent in the
service session.

The SQL host opens an outbound pinned-TLS connection to the controller. It needs
no inbound web listener. The controller needs access to SQL TDS and PBS.
For scripted CLI enrollment on Windows, pass `--sql-host` to create the scoped
rule. For enrollments without a managed rule, allow the relay port from this
SQL host through local policy. The service holds only its own enrollment
credential in the LocalSystem credential vault; SQL/PBS credentials stay on the
controller. A protected temporary enrollment copy is removed after vault import.

Use [Install on a server, Replace relay, or Push upgrade](RELAY-UPDATES.md#push-upgrades-from-the-controller)
for an existing enrolled relay with approved WinRM access. PBSGui verifies the existing
enrollment before replacing the service. An unavailable or incompatible relay blocks
the SQL backup and restore paths that require it until it reconnects with a working
enrollment and compatible version. For a local upgrade,
run the matching service installer after jobs and transfers are idle and retain
the existing enrollment. Use the local service controls for restart or uninstall.

## Delete a failed registration

If an installation failed after enrollment, inspect the SQL host and wait for
any installation attempt to finish. In **Relay agents**, select **Delete
registration** for the offline entry and confirm the service name. This
revokes the old enrollment, so create a new JSON before retrying. Registered
services that are connected use **Unlink**. Remove any SQL connection or replica
bindings before deleting a registration. PBSGui removes the controller firewall
rule it created for that enrollment. Remote software and staged files are retained.

If **Relay agents** or **SQL Servers > Backup service** reports an invalid
controller registry after configuration encryption was enabled, upgrade the
controller to RC37. Keep the existing configuration and machine key.

For local removal, use the installed uninstaller or
`Manage-PBSGui.ps1 -Operation Uninstall`. Add `-Wipe` only when you intend to
delete this application's settings and stored credentials. SQL backup staging
files, SQL databases and PBS repositories are retained.
