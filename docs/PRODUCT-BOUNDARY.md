# Independent product

PBSGui runs independently of Universal Access Management (Access), LicensingServer,
Common.UI and Install Manager. It does not require a suite account, license,
application registration, host check-in, centralized settings token or hosted theme.
All interface scripts and styles ship with PBSGui. Dialogs, wizards and password
controls use PBSGui's own selectors and styles.

Authentication remains PBSGui-owned: local accounts and roles, initial access-key
setup, and optional Proxmox VE realm sign-in. The Proxmox `/access` API is unrelated
to the Access product. PBS/SQL credentials, direct notification-provider settings,
metrics and GitHub release sources remain under the operator's control.

The product boundary is also recorded in [AGENTS.md](../AGENTS.md). A source-level
regression in `ui/tests/product-boundary.test.cjs` checks for suite service URLs,
SDKs, configuration clients and shared UI selectors. Run it with the UI suite:

```powershell
node --test ui/tests/*.test.cjs
```

This policy, its fork-specific regression and the registry cleanup record stay
in this fork. Exclude them from extracted upstream commits and PR descriptions.
Upstream contributions should describe only their functional changes and checks.

Suite registries must not advertise or grant access to PBSGui. Removing a suite
registration does not remove a PBSGui installation, backup, repository or release.
Existing installations continue to authenticate through their own configured
PBSGui or Proxmox accounts.

## Registry cleanup

On December 28, 2026, the serving suite registries were checked for PBSGui,
including identifier variants with spaces, underscores or hyphens:

- Access: no OIDC client, integration profile, application token or settings binding.
- LicensingServer: removed its PBSGui product, one unused lifetime license, one
  free entitlement and that license's issuance event in one guarded transaction.
  No activations, installations, usage, purchases or other dependencies existed.
  Verification through the other serving replica found zero PBSGui matches across
  all 13 product/application registries checked.
- Common.UI: no application registration or theme assignment.

The operation did not change other products or accounts. The three serving
services returned HTTP 200 from their readiness endpoints afterward. No PBSGui
release or installation was removed. Historical audit records and Git history
are not active integrations and are not purged by this cleanup.
