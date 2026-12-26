## PBSGui 0.4.0-cs.rc.39

- New relay enrollments on Windows create a controller firewall rule restricted to the approved SQL host source IP, the engine executable and the relay TCP port on Domain and Private profiles. Removing the registration removes its PBSGui-owned rule.
- Review the source IP before confirming WinRM deployment. The SQL host checks controller reachability before installer files are copied. Manual and managed enrollment accept an exact source IP or a hostname that resolves to one IP.
- Identify legacy capabilities only after a relay connects and reports them.

Upgrade the Windows **controller** using the online installer while jobs, restores and transfers are idle. If the SQL host has several addresses or uses NAT, specify the single source IP the controller sees. Existing firewall policy still applies. Verify pairing and management on the intended SQL host.

[Backup-service setup](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Backup-Services) · [Remote service installation](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Remote-Service-Installation)
