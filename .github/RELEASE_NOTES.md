## PBSGui 0.4.0-cs.rc.31

- Encrypt application settings, jobs, SQL/PBS connections, account records, relay configuration and managed TLS private keys at rest using authenticated encryption.
- Protect the random configuration key with Windows machine-scope DPAPI and SYSTEM/Administrator permissions. Normal application upgrades, uninstall and reinstall retain the key in a separate protected directory.
- Include the machine key in password-encrypted application backups. Add local administrator commands to export, inspect and recover the key when the application cannot start; passwords are prompted rather than passed on the command line.
- Migrate existing configuration atomically and preserve files when a key is missing, ciphertext is damaged, or plaintext replaces an encrypted file. Configuration restore re-encrypts settings under the destination machine's key.
- Keep installer listener inspection and HTTP/HTTPS configuration compatible with encrypted settings. Validate encrypted account setup, backup-key recovery and real HTTPS listener restarts on Windows and Linux.

After upgrading, save an encrypted application configuration backup and keep its recovery password separately. Reinstalling Windows or moving encrypted configuration to another Windows installation requires recovery; copying the machine-wrapped key file alone is insufficient. The explicitly confirmed WIPE action removes the key.

See the [configuration encryption and key recovery guide](https://github.com/Cormier-Solutions-LLC/pbsgui/blob/v0.4.0-cs.rc.31/docs/CONFIGURATION-ENCRYPTION.md) for scope, recovery commands and administrator access limits. Existing optional TLS compatibility settings and destination backups are preserved.
