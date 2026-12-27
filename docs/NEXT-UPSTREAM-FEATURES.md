# Proposed next upstream feature sequence

The maintainer accepted PRs [#8](https://github.com/sol1/pbsgui/pull/8),
[#9](https://github.com/sol1/pbsgui/pull/9),
[#10](https://github.com/sol1/pbsgui/pull/10), and
[#11](https://github.com/sol1/pbsgui/pull/11), one at a time. All four checks passed
on each PR. Nothing was merged or released by the submission agent.

The accepted maintenance subset does not bring the repositories to full feature
parity. Upstream currently has its desktop interface and no application updater.
The prepared fork channel patch uses updater, configuration/recovery and shared
UI modules that are absent upstream. Its successful fork CI does not establish
that it can be applied directly to upstream.

## Proposed order for review

This is a proposal for the next decision, not authorization for automatic
submission. Prepare and validate each patch against the then-current upstream
main, and submit one draft PR only after the preceding contribution is accepted.
A rejection stops the sequence and is reported with its reason.

| Step | Reviewable behavior | Validation boundary |
| --- | --- | --- |
| 1 | Read-only release discovery and version comparison in the existing desktop/engine architecture, starting with the original repository. | Deterministic release fixtures, malformed responses, stable/prerelease ordering, bounded requests and existing IPC compatibility. |
| 2 | Original/CS release-channel dropdown, persisted selection, Original default and source-aware version comparison. Preserve explicit existing choices. | Channel/tag isolation, equal or lower cross-channel versions, unsaved selections, legacy settings and confirmation of source switches. |
| 3 | Verified downloads and a reviewed manual installer handoff, using upstream's existing desktop installers. Bind cached assets to repository, tag and filename. | Digest/checksum failures, source collisions, invalid package paths and manual-only behavior for original EXEs without extraction support. |
| 4 | Explicit installation, active-job coordination and rollback, followed separately by scheduled automatic installation if accepted. | Isolated elevated Windows package lifecycle, upgrade/recovery checks and failure handling. Split this further if its implementation exceeds a focused review. |

The first adapter should reuse upstream's current desktop/engine permission
model. Web and CLI frontends, local accounts and service-management features can
be planned as separate contributions after the shared backend is accepted.

Keep upstream's versioning, original installer choices and offline/online
publication conventions. The CS fork retains its 0.4.0 base and unique CS release
identifiers. Fork-only publication workflows, packaging policy and deployment
packages stay on the fork; they are excluded from upstream maintenance PRs.
Reconcile the prepared channel branch with the current fork before extracting
future feature patches, because fork development continues independently.

## Maintainer follow-up

During [#10](https://github.com/sol1/pbsgui/pull/10), the maintainer suggested a
separate improvement to record refused Windows service startup reasons in the
Windows event log or a protected file. It is recorded as a future maintenance
option, not an automatically queued PR. The maintainer also plans an upgrade
and startup check under LocalSystem during the Windows release pass.

Automatic monitoring stopped at this boundary. A new decision is needed on the
next feature sequence before further upstream submissions.
