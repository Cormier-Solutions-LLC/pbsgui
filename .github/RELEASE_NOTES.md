## PBSGui 0.4.0-cs.rc.21

- SQL setup now puts Backup Options second, with VDI selected by default. Use SQL Staging if VDI fails or choose SQL Staging to insert a separate Staging step, followed by credentials. Step numbers update and Back preserves entered fields.
- The browser and desktop sign-in pages offer Forgot password and magic login email when SMTP and an HTTPS public URL are configured. Administrators assign recovery emails to local users in Settings.
- Email links expire after 10 minutes, work once and require explicit redemption. Password resets revoke prior sessions. Disabled users and changed accounts cannot redeem old links. Proxmox authentication and MFA remain managed in Proxmox.
- Apply Changes and update banners refresh after sign-in across all tabs. Background notice reads preserve unsaved editor fields; update availability is visible to non-admins while installation controls remain Admin-only.
- The question-mark button next to admin token explains local elevated recovery, token replacement and permanent local administrator recovery.

This expedited candidate includes targeted local UI, account, engine and web adapter checks. Live production SQL, Proxmox/PBS and external SMTP delivery are not qualified by these checks. Both packaged Windows installers must pass payload extraction/hash verification before publication.
