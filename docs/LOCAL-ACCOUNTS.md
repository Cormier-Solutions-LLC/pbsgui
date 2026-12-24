# Application accounts

In local-password mode, web, desktop and CLI require a PBSGui username and password. Windows pipe
permissions remain an additional restriction. The engine service and saved
scheduler continue unattended; user sessions authorize interactive operations.

Core 13 can instead use [Proxmox VE users and realms](PROXMOX-AUTH.md). Core 15
retains saved local Admin passwords after joining, including when Proxmox or its
certificate is unavailable. Non-Admin local accounts use Proxmox after joining.
One-use `admin-token` recovery remains available. An elevated local administrator
can create/reset a permanent account with `pbsgui-config local-admin`.

On first use, enter the existing access key, then create the master administrator.
The key alone cannot open application data. For a CLI-only installation or a lost
unclaimed key, run `pbsgui-config bootstrap-key` locally as an administrator (or
the CLI bootstrap prompt). This operation works only before the first account
exists. An upgrade retains the existing access-key hash; it does not create a
default username/password or erase jobs, secrets or encryption keys.

| Role | Permissions |
| --- | --- |
| Admin | All settings, connections and jobs; manual backups/restores; user management |
| Config | Edit settings, connections, jobs and schedules; SQL credential provisioning |
| Read-only | View application data, readiness/status and pending uploads |

Config schedule changes run automatically on the saved schedule. No administrator
approval is required. Manual run, cancel and restore operations require Admin.
Every role can change its own password. Read-only users cannot test notifications
or perform configuration changes. User management is Admin-only.

Use the account controls in the header, or:

```powershell
pbsgui-cli users list
pbsgui-cli users save operator --role config --prompt-password
pbsgui-cli users save auditor --role read-only --prompt-password
pbsgui-cli password
```

Noninteractive CLI/config commands accept `--username` and `--password-file`;
protect that file with Windows ACLs and remove it when no longer needed. Passwords
and application session tokens are not accepted in command arguments. Initial
CLI setup also supports `--access-key-file`. The CLI prompts for missing secrets.

Passwords use salted Argon2id hashes in the protected machine account store.
Sessions expire according to the configured session minutes and are revoked by
password/role changes, disabling/deleting a user, logout or engine restart. The
master cannot be disabled, deleted or demoted. There must always be an enabled
administrator. Back up the protected machine configuration together with the
machine's existing secret-store recovery material; hashes are not passwords.

`pbsgui-config` uses the same account store and role rules locally, including when
the engine is stopped. Service/access-key administration requires Admin. Initial
service installation/key creation remains a local OS-administrator bootstrap step.
The web host can be configured over HTTP by default; enable TLS before submitting
temporary SQL provisioning/restore passwords through the browser. Certificate
installation remains a separate Settings/configuration step.

Core 9 is an expedited test release. Normal verification and security scans are
deferred to Core 10. No claim of live SQL/PBS qualification is implied.

## Email sign-in and password recovery

Enable SMTP email in Settings > Notifications > Email and configure a valid HTTPS
public URL in Settings > Listener. In Settings > Users / authentication, edit each
local user and assign a Recovery email. The address is optional and unique; only
administrators can change it. Email settings for backup alerts do not determine
which address receives an account recovery message.

When SMTP and the HTTPS URL are configured, the shared sign-in page offers Forgot
password and Email me a magic login link. Enter a local username or its saved
recovery email. The response is the same for unavailable accounts and failed or
throttled deliveries. Check SMTP settings with the existing notification test if
messages do not arrive. No account address or delivery detail is exposed publicly.

Links expire after 10 minutes, work once, and require an explicit action after
opening. Resetting a password revokes prior sessions and outstanding links. User
edits, disabling an account, changing the recovery address and engine restarts
also invalidate links. Links are held only in engine memory as hashes and are not
included in configuration backups. Request limits apply to reduce email spam.

These links authenticate local application accounts. When Proxmox sign-in is
configured, only local Admin recovery accounts remain eligible; Proxmox identities
and MFA stay managed in Proxmox. Links open the configured web GUI; they do not
launch or automatically sign in a separate desktop window.

The question-mark button beside Password or admin token opens numbered local
recovery instructions. A Windows administrator on the engine computer can run
`pbsgui-config.exe admin-token` from an elevated PowerShell terminal. Tokens expire
after 10 minutes and work once; running the command again replaces the old token
and revokes its recovery sessions. Sign in as `admin` with that token, or run
`pbsgui-config.exe local-admin` to create/reset a permanent local administrator.
