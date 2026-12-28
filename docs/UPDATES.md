# Automatic application updates

Starting with RC32, this fork publishes only the online setup and service EXEs.
Install RC32 manually once on RC31-or-older controllers and relays; their old
updaters require ZIP assets. RC32 supports verified installer-only releases for
subsequent updates, remote installation and CLI downloads. See the
[fork release policy](../.github/FORK-RELEASE.md) for the compatibility transition.

RC35 prefers `pbsgui_<release-version>_x64-setup-online.exe` for automatic app
updates, relay updates and controller push installation, even when a legacy ZIP
also exists. For example, RC34 uses `pbsgui_0.4.0-cs.rc.34_x64-setup-online.exe`;
RC35 uses its corresponding RC35 asset. This does not pin future updates to RC34.
The service-only EXE remains available for manual SQL-host installation. Legacy
ZIP-only repositories remain compatible. A changed selected asset or digest
invalidates the cached download status before installation.

Open **Settings > Application updates** as a PBSGui administrator. In **Update
checks**, the repository dropdown offers `sol1/pbsgui` (Default) and
`Cormier-Solutions-LLC/pbsgui` (Experimental). Existing saved sources stay
selected. An installation that previously checked the experimental repository
also keeps it when its updater state records that source. Choose **Add a repo**
to enter another GitHub repository as `owner/repository` or as its HTTPS URL.

When changing repositories or release channels, load versions if
needed, and select **Version to use** before saving. The list includes recent
published releases with a supported Windows installer or verified archive.
You can choose a release with an equal or lower version because version
numbering differs across repositories. PBSGui checks the release's declared
configuration schema and relay protocol against the controller's saved relay,
connection, and job inventory. A compatibility warning names affected items.
Choose **Cancel** to return to the settings or **Continue** to save the selection.
On a compatible controller, each affected relay path stays unavailable until an
updated relay authenticates. Jobs can still use a working eligible replica.

Complete the switch from **Available update**. Automatic controller and relay
upgrades pause during the pending switch. Older installers that do not publish
compatibility information require manual installation, and PBSGui cannot
guarantee that they will read the configuration or enforce relay holds. Export
a configuration backup before using an unverified release.

An available application update marks the Settings header and **Available update**
tab with a red circled exclamation. The same indicator appears for errors in
other sections. Yellow indicates warnings, including a saved SQL login whose
connection check found excessive permissions.

Automatic checks run in the engine every six hours by default. Downloads and
installation are off until you enable them.

Choose stable releases only or stable plus release candidates. The 0.4.0-cs.rc.N series uses release candidates with whole-number
counters. Include prereleases to receive candidate updates. Releases are considered available only after the online installer has uploaded
with a valid GitHub SHA-256 digest, or a legacy Windows ZIP and its checksum
have both finished uploading. Regular update checks offer only newer versions
from the selected source.

Automatic installation supports Windows x64 management installations with the
PBSGui engine service registered to the current installation directory. Isolated
foreground instances and Linux installations cannot automatically install a
Windows package. SQL-host agents are maintained separately.

## Outbound proxy

Open **Settings > Outbound proxy** as an administrator. **Use system proxy
settings** uses the HTTP proxy configured for the running service account. On
Windows this includes the configured static machine WinHTTP proxy. Process
environment settings such as `HTTPS_PROXY` and `NO_PROXY` also apply. Each
relay downloads its own updates using its host's system settings.

Choose **Use one proxy for PBSGui** to set an HTTP or HTTPS proxy URL and an
optional comma-separated bypass list. The controller uses this configuration
for HTTPS release checks, installer and CLI downloads, and supported outbound
HTTP requests. Updates go from GitHub to the controller through the proxy,
then through the existing authenticated relay connection. Relays that receive
the package from the controller need no GitHub access or proxy credentials.

Upgrade a relay to RC48 or later once with **Push upgrade** or the service-only
installer before using controller-delivered updates. Its existing enrollment
and staged backups are retained. The application proxy applies to outbound HTTP.
SQL Server, PBS backup traffic, SMTP, and browser downloads use their existing
connections. The explicit proxy URL accepts an origin without embedded credentials.
Windows system mode supports static settings and proxy environment variables.

## Download and install options

**Download updates automatically** stages a release in the engine's protected
configuration folder. Online installers require a matching GitHub SHA-256
asset digest. Legacy ZIPs require the release checksum and must also match
GitHub's asset digest when provided. GitHub downloads use normal HTTPS certificate
validation, independently of the optional SQL/PBS/Proxmox certificate override.

**Install updates automatically** additionally requires automatic checks and
downloads. Set the installation time in the server's local timezone and choose:

- Every day.
- Selected weekdays, including any combination from Monday through Sunday.
- A numbered day of the month, such as the 1st. A day beyond the month's end
  uses that month's last day.
- First, second, third, fourth or last occurrence of a weekday, such as first
  Monday or last Friday.

The installation window defaults to two hours. Updates retry while the engine is
busy, within that window; a missed window does not install later on an unselected
day. An overnight window may extend into the following day. The engine installs
at most once per scheduled window, including during a daylight-saving clock
repetition. Explicit **Install now** is independent of the automatic schedule.

The engine waits for active backups/restores. Pending SQL uploads do not block
installation: their staged files, signed journals, checkpoints and credentials
remain in place. Resume the affected job after updating to reconcile SQL
completion metadata and finish upload/confirmation before starting another backup. Close the
desktop, CLI and configuration console before automatic installation. A manual
CLI install command can exit before the helper checks for open windows. Web
users can leave the browser open and reconnect after the services restart.

The updater retains the installed interface combination, application settings,
connections and credentials. It verifies the package, extracts the online
installer into protected staging, validates paths, preserves the previous program
files, then runs the package's installer with `-Components Existing -NonInteractive`.
If installation fails after services
stop, the helper attempts to restore those program files and restart services.
Update status, the helper log and any rollback directory remain under
`%ProgramData%\pbsgui\updates`. Program-file rollback does not replace a separate
application configuration backup.

## Manual controls and CLI

Settings provides **Check now**, **Download update** and **Install now (restart
services)**. The latest result and installation restrictions appear alongside
the installed and available versions.

```powershell
pbsgui-cli updates status
pbsgui-cli updates check
pbsgui-cli updates download
pbsgui-cli --yes updates install
pbsgui-cli updates configure --file C:\Protected\updates.json
pbsgui-cli updates versions sol1/pbsgui
pbsgui-cli updates configure --file C:\Protected\source-change.json --release v0.3.0-rc.8
```

Example: automatically install on the first Monday of each month at 03:00:

```json
{
  "enabled": true,
  "check_interval_minutes": 360,
  "include_prereleases": true,
  "auto_download": true,
  "auto_install": true,
  "schedule": {"type":"monthly_weekday","week":1,"weekday":1,"hour":3,"minute":0},
  "install_window_minutes": 120
}
```

Weekday numbers use Sunday=0, Monday=1 through Saturday=6. A weekly schedule uses
`{"type":"weekly","days":[1,2,3,4,5],"hour":3,"minute":0}`; a monthly day uses
`{"type":"monthly","day":1,"hour":3,"minute":0}`. Use `week: -1` for the last
weekday of a month. Update settings are included in configuration backups;
downloaded packages, logs and transient update state are excluded.
Normal configuration restoration disables automatic installation unless original
schedules are explicitly resumed.
