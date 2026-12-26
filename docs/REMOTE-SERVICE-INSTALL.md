# Remote backup service installation

Open Relay agents > Install on a server. This is a fresh-install bootstrap for Windows
SQL hosts. Automated installation uses an existing secure WinRM listener; the wizard also guides manual and approved endpoint management installations. It does not replace existing PBSGui roles.

1. **Server and credentials:** enter the server DNS name, WinRM transport/port and a
   Windows administrator. HTTPS (5986) validates the remote certificate. Domain Kerberos
   (5985) provides authenticated, encrypted remoting and requires DNS/domain trust.
   The browser must use HTTPS. Local desktop and CLI can use local IPC.
   For local console, an existing RDP or SSH session, or an approved management
   platform, select the corresponding connection method and **Open manual installation**.
2. **Diagnostics and remediation (conditional):** if either read-only verification fails, the wizard classifies the error, shows the target and sanitized original message, and provides local instructions, copyable/downloadable diagnostic PowerShell where applicable, Retry verification or Change connection method. Correct the reported issue through approved local administration before retrying. A successful check skips this step. A genuine unsafe directory remains blocking; the corrected ACL mask distinguishes read/list/execute rights from actual mutation rights.
3. **Verify access and options:** read-only checks report the actual Windows identity,
   elevated administrator token, x64/PowerShell compatibility, SQL services and free
   space. Choose a unique relay name, reachable controller address, the SQL host
   source address for the controller firewall, a new dedicated staging folder,
   optional PATH registration and SQL staging writers. The application
   installs in the protected Program Files/PBSGui location. Custom application locations
   use the local installer. Setup checks TCP reachability after creating the scoped
   controller rule and before copying any remote files.
4. **Confirm and install:** review the machine, paths, version and permissions, then check
   the confirmation box and install. The target identity/options are rechecked and the
   review token is consumed once. PBSGui downloads its matching published Windows package,
   verifies its checksum, transfers it over WinRM, verifies it again, extracts only the
   service components into a private temporary folder, and installs/enrolls the service.
   Selected staging writer permissions are applied only after authenticated reconnection.

## Manual or managed installation

1. Select **Download service-only installer** for the controller's release.
2. For a new relay, review its service name and the controller address reachable
   from the SQL host. On Windows, review the SQL host address for the controller
   firewall rule. Confirm enrollment, select **Create enrollment JSON**, and
   download the private file.
3. Run the installer elevated on the SQL host. Select the file and verify the
   controller certificate fingerprint. Refresh **Relay agents**, confirm the
   service connects, and delete the downloaded JSON.

![RC39 manual installation after creating a sample enrollment, showing the firewall source and both downloads](screenshots/rc39-relay-enrollment-firewall.jpg)

Manual and managed installation use no WinRM connection. For an existing relay,
use the installer after jobs and transfers are idle and retain its enrollment.
See [service enrollment and failed registration cleanup](SERVICE.md).

The supplied Windows password is kept only in attempt memory and sent to the local
PowerShell helper through stdin, never command arguments or a credential file. Request
Debug output redacts it. The relay enrollment is a separate dedicated credential, stored
through the existing protected pending import and Windows credential store. Deployment
status IDs may survive a browser reload in session storage; no password is stored there.
The controller serializes deployments, bounds helper time/output, and exposes phase status.

New enrollment on Windows creates a controller rule for the confirmed source IP,
relay port and engine executable on Domain and Private profiles. Existing firewall
policy still applies. For a service-only host without working WinRM certificate
trust, the manual installer supports an independently verified controller TLS
fingerprint. Diagnostic scripts inspect ACLs, listeners, firewall rules or
services. PowerShell policy must permit the bundled helper. The SQL host
needs WinRM access from the controller and outbound access to its relay port; it does not
need GitHub access for this initial transfer. SQL grants and backup jobs are unchanged.

If a transfer, installation or connection fails, inspect the target and reserved relay
registration before retrying. Installation is never automatically replayed. Existing
application folders are refused, and enrollment is retained after uncertain failures.
Temporary payload cleanup is confined to the uniquely named private installation folder.
A controller restart loses runtime status/reviews; inspect the host before another attempt.

## WinRM diagnostics example

The screenshots use a sample SQL host. After a connection failure, review the
target and error before running any read-only diagnostics. If you correct the issue,
select **Retry verification** to repeat the failed check.

![Diagnostics and remediation after a sample WinRM connection failure](screenshots/rc36-remote-service-diagnostics.jpg)

## Related fixes

The update handoff now polls public `/health/startup` for version/readiness; management
metadata remains authenticated. The previous `/api/info` poll received 401 after restart
cleared its session and could leave an already-running service behind a stuck update
screen. Reconnect now is always available and fresh sign-in bypasses an obsolete handoff.

Phase timing shows historical average, actual elapsed time, a live total calculated as
elapsed/fraction complete, and approximate remaining time. Live projections need a valid
reported percentage and can change when SQL reports coarse progress increments. Whole-job
historical estimates remain separate from the current phase percentage.
