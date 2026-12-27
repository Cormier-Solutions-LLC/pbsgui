## PBSGui 0.4.0-cs.rc.44

- Show enrolled relay hosts in SQL Servers. Start a new SQL connection with the host and relay prefilled, or link the relay to an existing connection.
- Label relay-backed SQL jobs and restore targets. Relay hosts without a saved SQL connection appear in the target list with a setup action.

Upgrade the controller to RC44. Save or link a SQL connection for an enrolled host before using it as a restore target. Restore credentials and SQL host verification are still required. Existing compatible relay services can connect using the current protocol.

[SQL restore wizard](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/SQL-Restore-and-Tasks)
