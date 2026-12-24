## PBSGui 0.4.0-cs.rc.32

- Address the three remaining security alerts: generate per-test recovery passwords, omit usernames from sign-in diagnostics and keep remote-install responses out of browser session storage. Authenticated Tasks history retains installation progress after reload.
- Publish only the online application installer and the backup-service installer on this fork. Remove downloadable ZIPs, checksum sidecars and the bundled WebView2 installer; the online setup downloads WebView2 only when required.
- Support verified installer-only releases in the updater, relay updater, remote service installation and CLI download/install flow. Validate GitHub SHA-256 digests before extraction and preserve the existing selective-install and rollback behavior.
- Avoid duplicate fork Windows installer builds while retaining Linux/Windows tests, encryption recovery, authentication and native HTTPS/service lifecycle checks. The fork release workflow is restricted to Cormier-Solutions-LLC/pbsgui; upstream retains its existing packaging.

**One-time transition:** RC31 and older controllers and relay agents require ZIP assets in their old updater. Install RC32 manually using the appropriate EXE below. Stop or safely pause running jobs first. Normal upgrades preserve configuration, encryption keys, enrollment, staging files and recovery records; do not select WIPE. RC32 supports installer-only updates going forward.

The optional TLS certificate-error bypass remains available as the previously accepted compatibility risk. The service installer does not install WebView2 or a local GUI.
