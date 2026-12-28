# Next upstream contributions

The maintainer merged [#8](https://github.com/sol1/pbsgui/pull/8),
[#9](https://github.com/sol1/pbsgui/pull/9),
[#10](https://github.com/sol1/pbsgui/pull/10), and
[#11](https://github.com/sol1/pbsgui/pull/11), with passing hosted checks.
Those reviews are complete. Further contributions start from current upstream
main and receive their own focused draft PR.

The running [future maintenance options](FUTURE-MAINTENANCE.md) track optional
review feedback separately. Service-start logging is deferred at the user's
request and is outside the current work.

## Review approach

Each PR should deliver one observable behavior, explain the operator's motivation,
and state exactly what was tested. Include relevant regressions and preserve
the maintainer's accepted code and dependency choices. Distinguish fixture tests,
hosted Windows tests and deployment qualification in the PR description.

Keep only one upstream contribution open. After a merge, rebase the next patch
onto current upstream main and revalidate it. Report a rejection and its reason
before continuing. Maintainer suggestions enter the maintenance options file;
they do not silently expand the next feature PR.

## Proposed updater sequence

Upstream currently has its desktop application and no application updater.
The prepared fork channel branch depends on configuration/recovery and shared UI
modules that upstream does not have. Extract a small adapter for the existing
desktop/engine architecture before proposing channel selection.

| Order | Focused contribution | Dependencies | Validation |
| --- | --- | --- | --- |
| UPD-01 | Read-only release discovery, version comparison and a small desktop check-for-updates result using the original repository. | Existing desktop/engine IPC and permission model. | Deterministic release fixtures, stable/prerelease ordering, malformed responses, bounded requests and IPC compatibility. |
| UPD-02 | Original/CS dropdown and persisted source selection, defaulting to Original while retaining existing explicit choices. | Accepted UPD-01. | Source/tag isolation, equal or lower cross-channel versions, legacy settings and unsaved selections. |
| UPD-03 | Verified downloads and reviewed manual installer handoff; cache identity includes repository, tag and filename. | Accepted UPD-02. | Digest/checksum rejection, source collisions, invalid package paths and original-installer compatibility. |
| UPD-04 | Explicit installation with active-job coordination and program-file rollback. | Accepted download and installer transport. | Isolated Windows installation/upgrade/recovery scenarios and preserved component/configuration selection. |
| UPD-05 | Scheduled automatic download/installation policy. | Accepted UPD-04 and verified recovery behavior. | Installation windows, clock changes, busy jobs, retry/rollback failures and manual confirmation for source switches. |

These are proposed contribution boundaries. Implementation and actual PR sizing
still need to be established. Split UPD-04 further if its implementation cannot
be reviewed as one coherent change. Web, CLI, accounts and service management can
reuse the accepted backend through later, independently scoped contributions.

## First feature PR review packet

UPD-01 should let an operator see whether a newer upstream release is available
from the existing desktop application. Include the installed version, candidate
version and an upstream release link. It should fit the existing desktop/engine
architecture and retain the current deployment conventions.

The description should contain the concrete behavior change, its motivation,
the source base commit, focused test results, hosted check results and remaining
qualification needs. Record validation as pending until it has actually run.
The Windows service diagnostics suggestion remains in FM-001 and is not part of
this feature packet.

## Release and installer boundaries

Preserve upstream's own versioning, installer component choices and offline/online
publication conventions. The CS fork retains its 0.4.0 base and unique CS release
identifiers. Fork publication workflows and deployment packages remain separate
from upstream contributions.

PBSGui is an independent product in both repositories. Do not introduce Access,
LicensingServer, Common.UI, Install Manager, shared settings/theme clients or
suite host registration. Keep its local/Proxmox accounts and bundled interface.
The owner's December 28 decision and registry cleanup are tracked as FM-011.
That policy, suite-specific tests and cleanup notes are fork-only. Do not include
them or references to suite integration in upstream commits or PR descriptions.

Existing original installers lack the fork's extraction-only transport; account
for that explicitly when preparing download and installation changes. Reconcile
the prepared fork channel branch with current fork development before extracting
it. Fork CI results alone do not establish compatibility with upstream.

UPD-01 was approved and merged by the maintainer as
[upstream PR #12](https://github.com/sol1/pbsgui/pull/12), merge commit `1bd5729`,
with all four hosted checks passing. UPD-02 is submitted as
[draft upstream PR #13](https://github.com/sol1/pbsgui/pull/13), based on `a308fab`
and preserving the maintainer's proxy/egress documentation. Its local formatting,
strict workspace lint, update/preference tests, IPC library tests, workspace tests
excluding administrator-only socket integration, and seven Node fixtures passed.
Both hosted checks passed: Linux lint, workspace/socket and Node tests, plus the
Windows app/installer build. Native qualification remains FM-006. UPD-03 waits for
the maintainer to merge #13 with passing checks.
Non-blocking review notes are FM-007 through FM-010 in the maintenance file.

The active monitor checks every 30 minutes. Submit one small draft at a time,
after the maintainer merges its predecessor and focused validation passes.
Approval without merge does not permit another overlapping upstream PR.
Pause and report any blocker for the user's review and explicit resumption.
No merges, releases or fork main changes are authorized by this monitor.
