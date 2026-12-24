# Configuration encryption and key recovery

PBSGui encrypts application settings and connection definitions with a randomly generated 256-bit key. It uses the existing `pbs-client` AES-256-GCM implementation with a fresh random nonce per write. Authenticated payloads are bound to their configuration filename, so copying one encrypted settings file over another is rejected. Hardware IDs, hostnames and Windows machine GUIDs are not encryption keys.

On Windows the key is wrapped with machine-scope DPAPI and stored in `%ProgramData%\pbsgui-keys\configuration.key`, separately from `%ProgramData%\pbsgui`. Both directories are restricted to SYSTEM and local administrators. The key does not depend on the interactive user's profile or Credential Manager. The AD engine uses its own profile and separate key directory. Unix development builds use a random key in an owner-only directory/file rather than Windows DPAPI.

Normal upgrades, uninstall and reinstall retain the configuration and key. **Explicitly choosing the existing destructive WIPE action removes both.** Reinstalling Windows, deleting the key directory or moving the encrypted files to another machine requires the password-encrypted recovery backup. Copying a DPAPI-wrapped key file alone to a different Windows installation will not work.

## What is protected

- Jobs, SQL/PBS connections, notification and integration settings, accounts, Proxmox authentication policy, listener settings, outbound TLS policy, metrics, logging, update settings and configuration-backup schedules.
- Application-managed web and relay TLS private keys, relay configuration, bootstrap setup key and pending service-enrollment credentials.
- Saved Windows credential secrets remain in Credential Manager. Application backups include those credentials inside the existing password-encrypted recovery envelope.

Backup data has its own existing encryption setting. Operational history, logs, SQL recovery journals, public certificates, installer/update-helper reports and external administrator-managed PEM files keep their existing formats. This feature protects the installed default configuration directories; an explicitly supplied development `--config` file outside them is not automatically encrypted. Do not put production secrets in that development override.

This protects files copied from the configuration directory and access by ordinary Windows users. It cannot hide secrets from an administrator who can take ownership, execute code as SYSTEM, inspect the application's memory or control the running service. Keep recovery backups and their passwords separate. Older plaintext copies, filesystem snapshots and previously exported files need their own protection; rewriting a file is not guaranteed physical secure erasure.

## Upgrade and migration

Stop the old engine/web services before installing the new version. At first startup PBSGui creates the protected key, validates any already-encrypted files, then atomically replaces legacy settings with ciphertext. Temporary replacement files contain ciphertext and are flushed before rename. Existing signing envelopes are preserved inside the encryption layer. There is no plaintext migration backup. Interrupted migration can resume using the same saved key.

After migration, plaintext replacement settings are rejected. Missing keys, incorrect keys, damaged ciphertext and ciphertext copied to another settings filename are errors; PBSGui preserves the files and does not silently generate a new key or reset the installation. Use PBSGui settings/CLI rather than directly editing encrypted JSON.

## Back up

In **Settings → Application configuration backup → Download backup**, save an encrypted application backup with a strong recovery password. Automatic configuration backups include the same machine key. The key is only present inside the password-encrypted payload; it is not displayed in the browser or returned by the status response. Existing TLS and administrator authorization requirements still apply.

To export only the machine key, run locally in elevated PowerShell:

```powershell
& "$env:ProgramFiles\PBSGui\pbsgui-config.exe" configuration-key backup --file 'D:\Recovery\pbsgui-key.pbsgui'
```

The command prompts twice for a 12–256-byte recovery password and refuses to overwrite an existing file. Store the file away from the server and keep the password separately. Key recovery uses Argon2id (19 MiB, two iterations, one lane) and authenticated encryption, as do existing application configuration backups. No password is passed on the command line.

Show only the public identifier and encryption status:

```powershell
& "$env:ProgramFiles\PBSGui\pbsgui-config.exe" configuration-key status
```

## Recover a missing machine key

1. Close desktop/CLI/config applications and stop the engine and web services. Do not delete encrypted configuration. The command requires OS administrator rights and refuses while services or protected configuration readers are active.
2. Run the recovery command below with either a key-only export or an application configuration backup produced by this version. Enter the backup's recovery password when prompted.
3. PBSGui validates the recovered key against every encrypted configuration file and its saved identifier **before** replacing the machine-wrapped key. Wrong passwords, wrong keys or damaged files leave the installed key and configuration unchanged. The recovered key is wrapped for the destination Windows installation.
4. Start the engine and web services again. If the key directory was the only missing item on the same Windows installation, saved credentials remain in Credential Manager.

```powershell
Stop-Service pbsgui-web -ErrorAction SilentlyContinue
Stop-Service pbsgui-engine -ErrorAction SilentlyContinue
& "$env:ProgramFiles\PBSGui\pbsgui-config.exe" configuration-key restore --file 'D:\Recovery\pbsgui-key.pbsgui' --confirmation RESTORE
Start-Service pbsgui-engine
Start-Service pbsgui-web
```

Key recovery does not need application sign-in or a functioning engine connection. It does not restore Credential Manager records, backup payloads or SQL recovery journals.

## Replace the server

The recommended replacement-host flow is a fresh install followed by **Restore application configuration** using the encrypted application backup. Settings are decrypted from that backup and encrypted under the destination's local machine key; credentials are imported into that host's service credential store. Existing local ciphertext and the destination key are not replaced during ordinary configuration restore. Schedules remain disabled unless explicitly resumed.

A key-only backup cannot recover Windows Credential Manager contents. If manually moving encrypted configuration files, recover the original machine key before starting PBSGui, then use the application backup to restore credentials as needed. Backups predating this feature contain no machine key but remain usable for normal application configuration restore on a fresh installation.

## Qualification

Tests cover randomized authenticated ciphertext, filename/key mismatch, damage, DPAPI wrapping, legacy migration, reinstall persistence, interrupted/missing-key recovery, cross-host rewrapping, password errors, rejected plaintext downgrade, concurrent initialization and active-reader recovery exclusion. Windows lifecycle tests require an elevated disposable fixture; CI runs them explicitly. Test credentials and temporary directories are isolated from installed PBSGui data.
