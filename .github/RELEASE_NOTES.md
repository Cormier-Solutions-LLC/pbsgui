## PBSGui 0.4.0-cs.rc.48

- **Settings > Outbound proxy** defaults to the service account's system settings. Administrators can supply one HTTP or HTTPS proxy and optional bypass hosts.
- With a global proxy, PBSGui downloads and verifies relay updates on the controller and transfers the packages over enrolled relay connections. In system mode each relay uses its local proxy settings.

Upgrade the controller to RC48. Upgrade older relays once by WinRM or with the service-only installer before using controller delivery. Explicit proxy URLs omit embedded credentials. Windows system mode supports static proxy settings and proxy environment variables.

[Outbound proxy guide](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Automatic-Updates#outbound-proxy)
