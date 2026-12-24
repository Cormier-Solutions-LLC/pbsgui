## PBSGui 0.4.0-cs.rc.34

- Add **Relay agents > Push upgrade all** to update multiple existing relays with one Windows administrator credential entry and one confirmation. Install RC34 on the controller first; it pushes its matching published version to the selected relays.
- Review server DNS names and access checks individually. Older connected managed relays are selected by default; offline, unmanaged, current, newer and unknown versions are skipped. Failed access checks are excluded. Up to 64 ready relays can be submitted in one batch.
- Run the queue in the controller so it continues when the browser closes. Prepare one verified package, upgrade relays one at a time in an idle maintenance window, recheck host and executable identity before each installation, and retain separate task results. Individual failures do not stop the remaining reviewed upgrades.
- Preserve configuration, machine protection keys, enrollment, staging files and access settings. Only report an upgrade as successful after the relay reconnects at the controller version. No new enrollment or WIPE is performed.
- Keep the two-EXE fork release format and verified online-installer payload extraction. No downloadable ZIP, checksum sidecar or bundled offline WebView2 installer is published.

Push upgrades require existing secure WinRM access and an elevated Windows administrator on the target. SQL `sa` or backup credentials are not Windows administrator credentials. PBSGui does not enable remoting, relax UAC, modify TrustedHosts or disable certificate checks for this flow. Existing optional SQL/PBS/Proxmox TLS settings are unchanged.

See [relay update instructions](https://github.com/Cormier-Solutions-LLC/pbsgui/blob/v0.4.0-cs.rc.34/docs/RELAY-UPDATES.md). Jobs, restores and transfers must be idle. After a failure, timeout or controller restart, inspect Tasks and the target before retrying; no installation is automatically replayed.
