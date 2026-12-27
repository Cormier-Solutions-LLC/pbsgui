## PBSGui 0.4.0-cs.rc.42

- Admins can set the staging folder for a connected SQL-host relay from **Relay agents > Configure**. The relay creates a new dedicated folder with access for the selected SQL Server service accounts.
- Existing staging files stay in the previous folder. A folder change waits for controller jobs and transfers to finish and requires pending SQL backups for the affected relay to be resolved.

Upgrade both the controller and the relay service to RC42. Enter a new local folder beneath an existing parent, select the SQL service accounts and save. Older relays continue to support editing writer access at their current path.

[Configure relay staging](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Backup-Services#change-a-relays-staging-folder)
