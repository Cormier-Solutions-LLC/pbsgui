## PBSGui 0.4.0-cs.rc.33

- Add **Relay agents > Push upgrade** to upgrade existing connected managed relays from the controller, including older relays whose updater requires ZIP releases. Install this controller version first; then push its matching version to the relays without interactive installation on each SQL host.
- Use a three-step review with one-time Windows administrator credentials over authenticated WinRM HTTPS or domain Kerberos. Verify the enrolled host, machine identity, protected service location and existing executable before replacing files.
- Require idle jobs, restores and transfers, retain task progress, and verify reconnection at the controller version. Preserve existing configuration, machine protection keys, enrollment, staging files and access settings. No new enrollment or WIPE is performed.
- Keep the two-EXE fork release format and verified online-installer payload extraction. No downloadable ZIP, checksum sidecar or bundled offline WebView2 installer is published.

Push upgrades require existing secure WinRM access and an elevated Windows administrator on the target. SQL `sa` or backup credentials are not Windows administrator credentials. PBSGui does not enable remoting, relax UAC, modify TrustedHosts or disable certificate checks for this flow. Existing optional SQL/PBS/Proxmox TLS settings are unchanged.

See [relay update instructions](https://github.com/Cormier-Solutions-LLC/pbsgui/blob/v0.4.0-cs.rc.33/docs/RELAY-UPDATES.md). After a failure or timeout, inspect the target before retrying; no installation is automatically replayed.
