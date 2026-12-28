# Future maintenance options

This running file records optional maintainer feedback and remaining qualification
work. An entry is an option, not an automatically scheduled change. Keep resolved
entries here so the decision and evidence remain available.

Current work: UPD-02 is [draft upstream PR #13](https://github.com/sol1/pbsgui/pull/13).
Its predecessor #12 was merged by the maintainer with all checks passing. Local
validation and both hosted CI checks passed for #13, including the Windows
app/installer build. It remains open without maintainer review. UPD-03 remains
gated on maintainer merge of #13 with passing checks.
The active monitor checks every 30 minutes, keeps one upstream PR open, records
non-blocking notes here, and pauses on blockers for the user's review. It never
merges PRs. Service-start logging remains deferred.
The [branch archive](BRANCH-ARCHIVE.md) preserves 92 obsolete branch tips.
No bulk merge into fork main is needed; reconcile the retained release-channel
branch separately before bringing its new changes into the fork.

## Options

| ID | Option | Status | Source |
| --- | --- | --- | --- |
| FM-001 | Record Windows service startup failure reasons outside stderr. | Deferred by user; excluded from current work. | [Maintainer review of #10](https://github.com/sol1/pbsgui/pull/10#pullrequestreview-6518942372) |
| FM-002 | Qualify an upgrade from an existing RC with the service running as LocalSystem. | Pending deployment qualification; maintainer planned a Windows release pass. | [Maintainer review of #10](https://github.com/sol1/pbsgui/pull/10#pullrequestreview-6518942372) |
| FM-003 | Reduce the six warnings from the vendored Windows authentication crate. | Optional, non-blocking maintenance. | [Maintainer review of #8](https://github.com/sol1/pbsgui/pull/8#pullrequestreview-6517930194) |
| FM-004 | Revisit maintenance status of the test-only timezone dependency. | Accepted limitation; monitor. | [Maintainer review of #11](https://github.com/sol1/pbsgui/pull/11#pullrequestreview-6519238114) |
| FM-005 | Reconcile release-channel and original-installer changes with fork main. | Pending focused fork review; branch retained. | [Preserved branch](https://github.com/Cormier-Solutions-LLC/pbsgui/tree/codex/release-channels-original-installers) |
| FM-006 | Qualify the update dialog and elevated Windows IPC flow. | Pending native Windows qualification; hosted Linux tests passed. | [Upstream #12](https://github.com/sol1/pbsgui/pull/12) |
| FM-007 | Document update-check HTTPS egress and manual fallback. | Documented, non-blocking. | [Review of #12](https://github.com/sol1/pbsgui/pull/12#pullrequestreview-6519910993) |
| FM-008 | Rebuild the engine when PBSGUI_VERSION changes. | Optional when the build script is next touched. | [Review of #12](https://github.com/sol1/pbsgui/pull/12#pullrequestreview-6519910993) |
| FM-009 | Add an explicit update-check proxy URL and manual-update failure hint. | Non-blocking follow-up. | [Review of #12](https://github.com/sol1/pbsgui/pull/12#pullrequestreview-6519910993) |
| FM-010 | Verify installer asset signatures before future execution. | Required for future execution, not a blocker for read-only discovery. | [Review of #12](https://github.com/sol1/pbsgui/pull/12#pullrequestreview-6519910993) |
| FM-011 | Keep PBSGui segregated from the Cormier application suite. | Owner-required boundary; live registry removal complete, fork source cleanup in draft review. | [Fork #142](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/142) |

## FM-001: Windows service failure diagnostics

The maintainer observed that a refused service start can appear as a generic SCM
error while its detailed reason goes only to stderr. A future contribution could
record the reason in the Windows event log or a suitably protected file.

Status: **Deferred by user.** No service-start code change is part of the current
work. The merged fail-closed startup behavior remains the accepted baseline.

If selected later, first decide the log destination and behavior when configuration
permissions cannot be secured. Validate retention of the original failure reason,
SCM failure reporting, logging failure handling and protection of sensitive data.
Native service or elevated event-log checks belong in an isolated Windows
qualification environment. Capture the resulting PR and evidence here.

## FM-002: LocalSystem upgrade qualification

The hosted ACL test used an elevated administrator token. The maintainer planned
to confirm installation over an existing RC and subsequent service startup under
LocalSystem during the Windows release pass. Passing the administrator test does
not establish that deployment result.

Status: **Pending qualification.** This is a validation option, not an application
code change. Record the old/new build identities, Windows version, actual service
identity, startup result and preservation of configuration. Use an isolated test
installation and fixtures. Add the evidence and final outcome when available.

## FM-003: Vendored authentication warnings

The maintainer suggested a manifest lint setting as an optional follow-up to the
Windows authentication dependency PR. Preserve the vendored source provenance and
runtime behavior when considering that change.

Status: **Optional.** Before selecting it, distinguish intentional upstream
warnings from actionable application diagnostics. Validate warning output, strict
workspace checks and the native Windows authentication handshake in hosted CI.
Record the exact warning policy and the resulting PR if this option is taken.

## FM-004: Test-only timezone dependency maintenance

The maintainer recorded an audit maintenance warning for the deterministic
timezone fixtures and accepted the test-only dependency in #11. This entry
records that review decision; it is not a new scan result.

Status: **Accepted limitation; monitor.** If the dependency's status or available
alternatives change, assess a focused replacement while retaining deterministic
New York gap/fold, Lord Howe half-hour and Apia skipped-day coverage. Record the
advisory/source checked, dependency reachability and validation before changing
the accepted implementation.

## FM-005: Preserve and reconcile unmerged fork work

Branch cleanup found that `codex/release-channels-original-installers` contains
changes that have not reached fork main. Keep its exact source tip
`6e9f1336524b3eb4f614848e6e1e8ade1e0912b9` and reconcile the Original/CS selector,
source identity and original installer/publication defaults against current fork
development in a focused future review. Compare and port genuinely new work;
merging the retired upstream extraction stack wholesale is unnecessary.

Status: **Pending focused fork review.** Cleanup did not merge or discard this
branch. The [archive manifest](../contributions/branch-archive.json) records the
obsolete branches that were safely retained as tags. Current UPD-01
is an independent adaptation for upstream and does not replace the fork updater.

## FM-006: Update-check qualification

[Upstream PR #12](https://github.com/sol1/pbsgui/pull/12), commit `355f74e`,
adds explicit read-only release discovery and a desktop result. Local formatting,
strict Clippy, workspace tests excluding the IPC socket integration, IPC library
wire tests and three Node dialog tests passed. The initial full local suite
stopped in the unchanged generic IPC socket test with Windows error 5 because the
session is not elevated. Production pipe permissions were not relaxed.

Status: **Pending native Windows qualification.** Hosted Linux formatting,
strict Clippy, full workspace/socket and Node tests passed, including the new
terminal-reply regression. Both verification jobs and the Windows installer build
passed. The maintainer also reported clean Windows cross-compilation and an
unchanged audit. In an isolated Windows test environment, qualify an elevated IPC
run and the actual desktop dialog's focus, Escape/Close and system-browser link.
No live PBS/SQL or elevated configuration fixtures were run locally. The merged
feature does not establish production deployment qualification.

UPD-02 is [draft upstream PR #13](https://github.com/sol1/pbsgui/pull/13), commit
`8ac9c00`. All 10 update/preference tests, 3 IPC library tests, 7 Node fixtures,
workspace tests excluding administrator-only IPC integration, formatting and strict
workspace lint passed locally. The final socket fixture also passed strict IPC
lint. Hosted Linux tests, including the source-aware socket regression, passed.
The Windows app/installer build also passed. Extend the native smoke pass to
saved/unsaved channel
choices, reopening during a request and browser handoff to both repositories.
The known elevated Windows socket limitation remains separate from these passing
local fixture tests. No new maintainer feedback is present at submission.

## FM-007: Update-check egress documentation

The maintainer's [non-blocking review of #12](https://github.com/sol1/pbsgui/pull/12#pullrequestreview-6519910993) notes that the service
identity makes an explicit outbound request to `api.github.com` only when the
operator checks. Direct egress is required today. The release page itself opens
in the operator's browser.

Status: **Documented, non-blocking.** The maintainer has added a warning and
manual-update guidance to upstream `docs/UPDATES.md` and release notes. Preserve
those additions when adapting UPD-02. This does not provision network access or
expand the current feature scope.

## FM-008: Engine build-version environment tracking

The same [review](https://github.com/sol1/pbsgui/pull/12#pullrequestreview-6519910993) notes that `updates.rs` reads `PBSGUI_VERSION` as a
fallback while `crates/pbsgui-engine/build.rs` currently watches only
`PBSGUI_BUILD`. Fresh CI builds were accepted; the suggestion is non-blocking.

Status: **Optional when the build script is next touched.** Add the missing
rerun directive in a focused future change and verify incremental rebuilds when
either build identity variable changes. Do not silently add this to UPD-02.

## FM-009: Explicit proxy configuration

The maintainer's [non-blocking follow-up request](https://github.com/sol1/pbsgui/pull/12#pullrequestreview-6519910993) is one explicit proxy
URL setting for release checks, with no automatic discovery. The current engine
client does not use Windows proxy settings; sites requiring a proxy must update
manually. The requested failure hint should explain that the operator can use
the releases page and install by hand.

Status: **Non-blocking follow-up.** Track a separately scoped configuration and
error-message change. The documentation warning is already on upstream main;
the setting and runtime hint are not implemented by this tracking update.
Validate the chosen proxy path and actionable failures if this option is selected.

## FM-010: Signature verification before asset execution

The [review](https://github.com/sol1/pbsgui/pull/12#pullrequestreview-6519910993) requires signature verification before a future downloaded
asset runs. The maintainer explicitly accepted keeping this outside read-only
release discovery.

Status: **Required before future execution; non-blocking for #12 and source
selection.** Carry this requirement into the UPD-03/UPD-04 design. Use established
verification mechanisms and qualify rejection of invalid or untrusted assets
before enabling execution. No download, execution or trust-policy change is made
by this tracking update.

## FM-011: Independent product boundary

On December 28, 2026, the owner requested removal of all Access, licensing and
other suite integrations, and removal of PBSGui from suite application registries.
This is an owner decision, not a maintainer review suggestion or an expansion of
UPD-02/UPD-03.

Status: **Required ongoing boundary.** The live PBSGui product, unused lifetime
license, free entitlement and issuance event were removed from LicensingServer in
one guarded transaction, after checking dependencies and protecting a scoped
recovery snapshot. A second serving replica verified zero PBSGui matches across
13 product/application registries. Access had no PBSGui client, settings profile,
token or binding. Common.UI had no application or theme assignment. All three
services passed readiness afterward; no other products or accounts were changed.

[Fork draft PR #142](https://github.com/Cormier-Solutions-LLC/pbsgui/pull/142),
head `6049815`, replaces bundled UI's remaining shared selectors and token names
with PBSGui-owned styles, records the boundary and adds a source-level regression.
All 230 local Node UI tests and the patch whitespace check passed. Hosted checks
were pending at submission. This PR is not merged or released, and is not a
second upstream submission. The primary checkout and its untracked feature
inventory were preserved.

Do not reintroduce suite OIDC, licensing, registration/check-ins, centralized
settings or hosted theme dependencies when extracting future contributions.
Preserve PBSGui local accounts, optional Proxmox VE sign-in, operator-owned
notifications and GitHub update sources. Historical audit records and Git
history are not active integrations and were not purged.

The owner clarified that this policy, suite-specific tests and cleanup record
belong only in the fork. Exclude them and any commentary about suite integration
from upstream commits, PR titles, descriptions and comments. The pending upstream
PR #13's branch tree, both commit messages and live PR description were checked:
they contain none of these product references, so its head and description were
left unchanged. The merged #12 description also contains no such reference.

The owner stopped release work, then explicitly resumed only the 30-minute
upstream monitor. Fork #142 remains unmerged and release preparation remains
stopped. The queue excludes both #142 commits and its entire change set, including
UI selector/token renames, from upstream contributions. Future features must be
adapted independently from accepted upstream code. The monitor never merges PRs.

## Keeping this file current

1. Add feedback with a stable ID, source link, scope and initial status.
2. Record user decisions separately from maintainer suggestions. Keep deferred
   options outside the selected PR's scope.
3. When selected, add its branch/PR link and required validation. Selection does
   not authorize merging, releases or deployment.
4. Record actual results, remaining limitations and the final outcome after review.
5. Retain completed, declined and superseded entries with their explanations.

Suggested statuses are optional, selected, in progress, awaiting validation,
submitted, completed, deferred by user, accepted limitation and declined. Review
the file whenever maintainer feedback or validation results arrive.

The [feature contribution plan](NEXT-UPSTREAM-FEATURES.md) tracks updater and
release-channel prerequisites. The [contribution queue](../contributions/queue.json)
tracks active submission state.
