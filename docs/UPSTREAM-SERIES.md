# PBSGui upstream feature series

This series extracts the fork into 52 incremental draft reviews. Each branch
is based directly on the preceding feature branch, starting at current upstream
`4f53e24d7425a3bd55f02ab66fe3ee9a49d2838e`. The preserved source reference is
[`b970e416b328`](https://github.com/Cormier-Solutions-LLC/pbsgui/tree/codex/upstream-source-b970e41).

Start upstream with [sol1/pbsgui#8](https://github.com/sol1/pbsgui/pull/8).
The remaining reviews live in the fork because upstream base branches can only
be created by its maintainers. They will be promoted one at a time after their
predecessors merge, or mirrored into maintainer-provided upstream stack branches.
Opening the first contribution does not commit upstream to the remaining features.

## Review and merge order

1. Review the incremental diff against the displayed base branch. These are
   reconstructed feature snapshots, not the old release PRs renamed.
2. Keep every layer draft until its feature and platform validation passes.
   Source fixes were consolidated at coherent historical boundaries; later fixes
   remain explicit follow-up layers. Early snapshots are not production releases.
3. Only the bottom outstanding layer may be promoted to upstream `main`.
   Do not merge fork review PRs into their feature bases: that changes subsequent
   review diffs. Close the matching fork review after upstream accepts the feature.
4. The required `PBSGui upstream merge order` status blocks normal fork merges
   until the preceding contribution is confirmed merged into `sol1/main`.
   Repository administrators retain an explicit bypass for maintaining/restacking
   these contribution branches. No bypass or automatic merge is used here.
5. Reviews are registered in native GitHub stacks of four. The full dependency
   chain continues between batches through their base branches and the required
   order check. Never request a bulk/asynchronous top-of-stack merge: it can include
   all open downstack PRs in that batch.

The original repository must adopt its own required order check to enforce
upstream merges. A fork ruleset cannot impose rules on `sol1/pbsgui`.

## Feature reviews

| Layer | Feature review | Depends on | Native stack |
| --- | --- | --- | --- |
| 01 | [Update Windows authentication RNG dependency](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/57) | upstream main | 109 |
| 02 | [Add a configurable Server Core web interface](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/58) | [layer 1](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/57) | 109 |
| 03 | [Add scriptable and interactive command-line management](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/59) | [layer 2](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/58) | 109 |
| 04 | [Add operational recovery tests and precise file change detection](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/60) | [layer 3](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/59) | 109 |
| 05 | [Add selectable desktop, web and CLI installation](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/61) | [layer 4](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/60) | 110 |
| 06 | [Harden configuration access and automate security validation](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/62) | [layer 5](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/61) | 110 |
| 07 | [Configure optional HTTPS, machine certificates and listener diagnostics](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/63) | [layer 6](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/62) | 110 |
| 08 | [Manage listener firewall access with copyable PowerShell commands](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/64) | [layer 7](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/63) | 110 |
| 09 | [Add local uninstall, full wipe and optional WinRM maintenance](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/65) | [layer 8](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/64) | 111 |
| 10 | [Manage listener, certificates and sessions from the application](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/66) | [layer 9](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/65) | 111 |
| 11 | [Include full deployment versions in installer filenames](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/67) | [layer 10](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/66) | 111 |
| 12 | [Preview and explicitly accept SQL Server certificates](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/68) | [layer 11](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/67) | 111 |
| 13 | [Guide PBS setup with connection and datastore discovery](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/69) | [layer 12](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/68) | 112 |
| 14 | [Require sign-in and enforce local application roles](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/70) | [layer 13](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/69) | 112 |
| 15 | [Add native SQL staging and scoped credential provisioning](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/71) | [layer 14](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/70) | 112 |
| 16 | [Restrict firewall cleanup to verified application-owned rules](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/72) | [layer 15](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/71) | 112 |
| 17 | [Separate SQL-host backup services from application management](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/73) | [layer 16](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/72) | 113 |
| 18 | [Authenticate through Proxmox realms and application groups](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/74) | [layer 17](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/73) | 113 |
| 19 | [Review SQL provisioning and discovered replica connections](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/75) | [layer 18](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/74) | 113 |
| 20 | [Export and recover encrypted application configuration](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/76) | [layer 19](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/75) | 113 |
| 21 | [Route Always On metadata safely and configure SQL certificate policy](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/77) | [layer 20](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/76) | 114 |
| 22 | [Schedule application updates with rollback and immutable assets](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/78) | [layer 21](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/77) | 114 |
| 23 | [Document vulnerability reporting and security policy](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/79) | [layer 22](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/78) | 114 |
| 24 | [Repair nested installer extraction and guided SQL setup](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/80) | [layer 23](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/79) | 114 |
| 25 | [Separate SQL backup timeouts from interactive command timeouts](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/81) | [layer 24](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/80) | 115 |
| 26 | [Move setup into modal wizards and clarify SQL authentication](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/82) | [layer 25](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/81) | 115 |
| 27 | [Schedule configuration recovery copies and preserve recovery credentials](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/83) | [layer 26](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/82) | 115 |
| 28 | [Organize settings editors and expose job history](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/84) | [layer 27](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/83) | 115 |
| 29 | [Preserve backup schedules when work is deferred](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/85) | [layer 28](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/84) | 116 |
| 30 | [Expose listener and certificate settings in the desktop application](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/86) | [layer 29](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/85) | 116 |
| 31 | [Guide notification integrations and user management](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/87) | [layer 30](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/86) | 116 |
| 32 | [Select SQL backup methods and safely fall back to staging](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/88) | [layer 31](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/87) | 116 |
| 33 | [Recover sign-in by email and document administrator token access](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/89) | [layer 32](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/88) | 117 |
| 34 | [Keep settings and update notices visible across application tabs](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/90) | [layer 33](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/89) | 117 |
| 35 | [Retain job logs and refresh pending SQL completion metadata](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/91) | [layer 34](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/90) | 117 |
| 36 | [Reconcile interrupted SQL backups without blocking idle updates](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/92) | [layer 35](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/91) | 117 |
| 37 | [Review job state resets and report startup readiness](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/93) | [layer 36](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/92) | 118 |
| 38 | [Configure job logging and stream runtime feedback](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/94) | [layer 37](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/93) | 118 |
| 39 | [Pause jobs durably and expose component version diagnostics](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/95) | [layer 38](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/94) | 118 |
| 40 | [Add operational reports and reviewed staging cleanup](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/96) | [layer 39](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/95) | 118 |
| 41 | [Install compatible components and refresh update sign-in readiness](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/97) | [layer 40](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/96) | 119 |
| 42 | [Review and install remote SQL-host services with phase estimates](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/98) | [layer 41](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/97) | 119 |
| 43 | [Validate update links and tighten security boundaries](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/99) | [layer 42](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/98) | 119 |
| 44 | [Repair service certificate enrollment and restore dialog layout](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/100) | [layer 43](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/99) | 119 |
| 45 | [Guide SQL restores and retain durable task history](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/101) | [layer 44](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/100) | 120 |
| 46 | [Install available components and repair recovery qualification](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/102) | [layer 45](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/101) | 120 |
| 47 | [Encrypt stored configuration with a recoverable machine key](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/103) | [layer 46](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/102) | 120 |
| 48 | [Show and hide passwords and version shared application assets](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/104) | [layer 47](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/103) | 120 |
| 49 | [Tighten credential handling while preserving archive update compatibility](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/105) | [layer 48](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/104) | 121 |
| 50 | [Push reviewed upgrades to existing relay agents](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/106) | [layer 49](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/105) | 121 |
| 51 | [Upgrade all eligible relay agents with per-agent results](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/107) | [layer 50](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/106) | 121 |
| 52 | [Prefer matching online setup installers for automatic updates](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/108) | [layer 51](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/107) | 121 |

## What is included and excluded

The series includes web/configuration and CLI interfaces; selectable installation
and local maintenance; firewall ownership; PBS discovery; SQL certificate review,
restricted credentials, staging and Always On support; local roles and Proxmox
authentication; configuration recovery/encryption; notifications; application
updates; service-only and remote service installation; restore tasks; job logs,
reports, durable pause/reset and relay upgrades. Shared IPC, clients, tests and
documentation move with their feature.

The SQL certificate layer contains the large Tiberius source import. Review the
original source/license import separately from its application integration and
small driver patch. Windows authentication retains the published SSPI source and
its licenses; layer 1 changes its dependency manifest and adds focused validation.

Fork release workflows and candidate counters, expedited-validation switches,
fork-only packaging policy and repository-specific alert disposition records are
excluded. Repository defaults and documentation links target upstream. Version
comparison fixtures retain distinct counters using generic upstream labels.
Upstream signing requirements, pinned tools, IPC fail-closed behavior and bounded
PBS response handling are preserved. Generic release packaging and immutable
publication support accompany the installer/updater layers.

See [manifest](../contributions/manifest.json), [source commit attribution](../contributions/source-commits.json),
[source residuals](../contributions/source-residual.txt) and
[dependency changes](../contributions/dependency-delta.json).

## Validation status

Layer 1 passed local Windows SSPI testing and hosted Linux/Windows CI, including
the Windows installer build. All 52 branches passed direct-parent, nonempty-diff,
dependency-resolution and unresolved-conflict checks during extraction.
Later reviews remain draft: full per-layer CI, operational and security
qualification is required before promotion. The final snapshot's additional
local results are recorded in [validation](../contributions/validation.json).
Live SQL/PBS restore, VSS, failover, remote service installation and provider
delivery checks require disposable infrastructure; they are not inferred from
source extraction or historical fork release checks.

## Promote after an upstream merge

No merge or promotion is performed automatically by this series tooling.

1. Confirm the predecessor PR is actually merged into upstream `main`; record its
   merge commit and URL in the manifest. Confirm that commit is an ancestor of
   fetched upstream `main`. Approval or a closed PR is insufficient.
2. Save every current fork head SHA from the manifest and verify remote heads
   still match. Abort on unexpected changes. Use an isolated clean worktree.
3. Restack the next branch with `git rebase --onto upstream/main OLD_PARENT NEXT`.
   Restack each remaining descendant with `git rebase --onto NEW_PARENT OLD_PARENT
   BRANCH`, using the original saved parent SHA, not a branch name already moved.
   This also works after an upstream squash merge.
4. Resolve conflicts with the upstream implementation, preserving the feature
   boundary, then run the relevant platform/operational/security checks.
5. Push each branch with `--force-with-lease=refs/heads/BRANCH:OLD_HEAD`; never use
   an unqualified force push. Update the fork baseline and the bottom review base
   to current upstream. Maintain the native stack metadata when closing reviews.
6. Update the manifest, run `python contributions/refresh_order.py
   contributions/manifest.json`, and open only the next draft upstream PR.
   The helper only refreshes statuses; it never pushes, retargets or merges.
7. Record the new upstream PR URL, retain draft status until qualification passes,
   push the updated contribution manifest, then remove the temporary worktree.

The fork's released `main`, tags and existing unrelated draft PR are preserved.
The pre-existing local `docs/FORK-FEATURES.md` is not included or altered.
