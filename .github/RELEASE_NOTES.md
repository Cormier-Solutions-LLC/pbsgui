## PBSGui 0.4.0-cs.rc.36

- Correct the remote new-install and push-upgrade ACL masks to distinguish read-only access from actual write, delete and permission-changing rights. Genuine unsafe ownership, write access and reparse paths remain blocking.
- Add a conditional Diagnostics and remediation step for failed read-only access checks, with an error category, target, sanitized original message, explanatory instructions, and copy/download of local read-only diagnostic scripts where applicable.
- Retry the failed verification step without replaying an installation. Preserve reviewed options when retrying the options check; expired reviews and rejected credentials require a fresh verification.
- Add manual installation (local console or existing administrator session) and existing authorized management platform guidance. These paths use the verified service installer and the established fingerprint-verified enrollment or local upgrade workflow; they do not initiate new remote connections or submit Windows credentials.
- Preserve strict WinRM HTTPS certificate validation, existing domain Kerberos authentication, authenticated review tokens, and explicit installation confirmation. Certificate remediation and fingerprint verification remain the alternatives to disabling validation.

The fork continues to publish only the two EXE installers. Review [remote installation](https://github.com/Cormier-Solutions-LLC/pbsgui/blob/v0.4.0-cs.rc.36/docs/REMOTE-SERVICE-INSTALL.md) and [service enrollment](https://github.com/Cormier-Solutions-LLC/pbsgui/blob/v0.4.0-cs.rc.36/docs/SERVICE.md). Jobs, restores and transfers should be idle before an upgrade. No live production installation is performed by the regression tests.
