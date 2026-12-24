# Automatic application updates

Open **Settings > Application updates** as a PBSGui administrator. The
**Release channel** dropdown offers **Original (sol1/pbsgui)** and
**CS (Cormier-Solutions-LLC/pbsgui)**. New configurations default to Original;
an existing explicit CS selection is preserved. A legacy custom repository is
shown with a warning and must be replaced with a dropdown choice before saving.
The release-type choice separately controls stable releases versus prereleases.

The engine checks every six hours by default without an open browser. Automatic
downloads and installation are off initially. Save a changed channel before using
Check, Download or Install. Changing the channel turns off automatic installation.

CS releases retain the **0.4.0** base and include **cs** in their version and
installer names, for example `pbsgui_0.4.0-cs.rc.36_x64-setup-online.exe`.
The Original channel excludes CS tags; the CS channel excludes unqualified tags.
Within a channel, only newer semantic versions are offered. An explicit channel
switch can offer an equal or lower version because upstream and CS numbering are
independent. The interface identifies both sources and requires confirmation for
manual installation; background installation cannot switch sources. Switching to
an older or original build may require a reviewed manual configuration migration.
Back up configuration and check component compatibility before proceeding.

Downloads are cached under repository, tag and asset name. Changing the source
invalidates the selected download, including legacy caches without recorded source.
Identical version numbers or filenames from different repositories cannot share a
cached package. CS prefers its full-version online installer; Original prefers a
compatible complete ZIP if one is published, otherwise its original numeric-version
online installer. Required checksums/digests must be uploaded before selection.

Existing original desktop installers do not implement PBSGui's verified
extraction-only update transport. They can be discovered and downloaded, but
automatic replacement is disabled: review and run the original installer manually.
This also prevents a desktop installer from silently replacing a headless deployment.
Compatible ZIP releases retain the component-aware installation path.

CS packaging again publishes both offline and online desktop installers, plus the
separate management and SQL-host packages described in the
[fork release policy](../.github/FORK-RELEASE.md). Original repository naming and
publishing remain governed by its own workflow. RC31 and older CS controllers can
discover the restored ZIP downloads; RC32 and newer also support verified EXEs.

Automatic installation supports Windows x64 management installations with the
PBSGui engine service registered to the current installation directory. Isolated
foreground instances and Linux installations cannot automatically install a
Windows package. SQL-host agents are maintained separately.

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
connections and credentials. It verifies the staged ZIP again, validates archive
paths, preserves the previous program files, then runs the package's installer
with `-Components Existing -NonInteractive`. If installation fails after services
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
