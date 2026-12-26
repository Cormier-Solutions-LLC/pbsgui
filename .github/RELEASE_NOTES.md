## PBSGui 0.4.0-cs.rc.37

- Read the existing encrypted controller service registry through PBSGui's configuration storage. This restores Relay agents, service enrollment and the SQL Servers **Backup service** picker on controllers affected by the registry parse error.
- Download the matching service-only installer and create and download a private enrollment JSON directly from the manual or managed installation screen. Upgrading an existing relay uses the installer and its existing enrollment.
- Use **Delete registration** on an offline relay to revoke failed enrollment and free the name for a retry. Remove any SQL connection or replica bindings first. Remote software and staged backups are retained.

Upgrade the **controller** using the online installer with jobs, restores and transfers idle. Keep the existing configuration and machine key. After signing in again, open **Relay agents** to verify the registrations and retry the SQL service picker or manual installation. Production SQL host installation and pairing require verification in the target environment.

[Remote service installation](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Remote-Service-Installation) · [Service enrollment and cleanup](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Backup-Services)
