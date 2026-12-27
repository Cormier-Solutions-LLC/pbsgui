## PBSGui 0.4.0-cs.rc.46

- Add **Credential Setup** immediately after **Connection** when the connection test detects sysadmin or effective CONTROL SERVER. Stage locations and Windows writer access are configured in **Staging**.
- Reuse the SQL or Windows credentials entered in **Connection** as the default temporary provisioning administrator. Choose a different administrator when needed and confirm the final preview before applying the grants.
- Add an optional `VIEW SERVER STATE` grant for a new backup login and the offline SQL generator. The grant alone does not trigger Credential Setup.

Upgrade the controller to RC46. In **SQL Servers**, add or edit a connection and select **Test connection**. Browser-based credential provisioning requires HTTPS. Verify backup readiness with your SQL Server and staging folder before the next scheduled backup.

[SQL credential setup guide](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/SQL-Credentials#guided-creation)
