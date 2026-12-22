PBSGui 0.4.0-cs.rc.20

Settings restores listener, firewall and all certificate controls in both web and
desktop. Desktop uses the running web host's authenticated settings handlers.
Notifications and metrics now live in Settings. Notifications has event, webhook,
email and integration tabs. Integrations provides guided Slack, Teams, Bird and
SparkPost setup, editable lists grouped by delivery type and explicit tests.
Bird supports Email, SMS, WhatsApp templates, open Apple Messages conversations
and published Voice sequences, with optional read-access discovery.

Users is a grid with Add, Edit and Enable/Disable actions and separate editors.
Local recovery administrators stay protected; Proxmox disable controls application
access and leaves infrastructure identities unchanged.

SQL connection setup explains VDI and SQL staging. New connections default to
VDI and can enable Fall back to SQL staging, requiring both configurations.
VDI uses an existing sysadmin connection and Windows on the SQL host; PBSGui does
not grant sysadmin. Failed databases retry through configured SQL staging while
successful VDI backups remain complete. Cancellation never starts fallback.
A failed VDI log stream falls back to a new full to establish a recoverable chain.
Existing connections retain their configured staging behavior.

Packages and the GUI now use 0.4.0-cs.rc.20, with whole-number release candidates
moving forward. The header shows Self Hosted and the release version once.
Release builds stamp every workspace package from the tag. Windows numeric
product metadata remains 0.4.0; asset names retain the full release version.

Optional release-wide validation is skipped for this expedited build. Targeted
local behavior tests and compilation are recorded in the merged PRs. Both actual
Windows installers must still pass extraction and payload hash verification
before publication. Live SQL/PBS backup, failover and provider delivery were not
performed against production targets. These fork artifacts are unsigned.
