## PBSGui 0.4.0-cs.rc.43

- Check the staging drive and parent from the Windows relay process that creates the protected directory. Report unavailable drives, missing or unreadable parents, and existing targets separately.
- If the selected drive is unavailable to the relay, show the local drives visible to its service account.

Upgrade the controller and SQL-host relay to RC43, then retry saving the staging path in **Relay agents > Configure**. Use a local drive visible to the relay service. Existing staging files stay in their previous folder.

[Configure relay staging](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Backup-Services#change-a-relays-staging-folder)
