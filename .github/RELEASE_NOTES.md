## PBSGui 0.4.0-cs.rc.35

- Merge all seven outstanding upstream commits through `sol1/pbsgui` commit `4f53e24`, retaining fork authentication, configuration encryption, SQL recovery/timeout patches, reports, shared UI, relay push upgrades and release controls.
- Retain upstream PBS IPv6 handling, bounded/redacted metadata responses and fail-closed Windows pipe security already present in the fork. Preserve its newer AWS-LC TLS provider and explicit optional certificate policy.
- Apply compatible upstream dependency lockfile updates, require locked dependency resolution in CI and document Linux OpenSSL prerequisites. Preserve fork-specific dependency patches and package versions.
- Prefer the selected release's `pbsgui_<version>_x64-setup-online.exe` for automatic app and relay updates and controller push installation, even when a legacy ZIP is also available. For example, RC34 selects its RC34 EXE and RC35 selects its RC35 EXE; future updates are not pinned to RC34. Existing ZIP-only repositories remain supported.
- Clear cached download status when the selected package or digest changes, including changes within the same release tag. Online installers still require a verified GitHub SHA-256 digest.
- Keep the two-EXE fork release format and verified online-installer payload extraction. No downloadable ZIP, checksum sidecar or bundled offline WebView2 installer is published.

Push upgrades require existing secure WinRM access and an elevated Windows administrator on the target. SQL `sa` or backup credentials are not Windows administrator credentials. PBSGui does not enable remoting, relax UAC, modify TrustedHosts or disable certificate checks for this flow. Existing optional SQL/PBS/Proxmox TLS settings are unchanged.

See [update instructions](https://github.com/Cormier-Solutions-LLC/pbsgui/blob/v0.4.0-cs.rc.35/docs/UPDATES.md) and [relay update instructions](https://github.com/Cormier-Solutions-LLC/pbsgui/blob/v0.4.0-cs.rc.35/docs/RELAY-UPDATES.md). Jobs, restores and transfers must be idle. Configuration, enrollment, machine keys, staged backups and recovery records are preserved. After a failure, timeout or controller restart, inspect Tasks and the target before retrying; no installation is automatically replayed.
