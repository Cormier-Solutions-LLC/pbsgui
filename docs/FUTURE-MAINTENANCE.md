# Future maintenance options

This running file records optional maintainer feedback and remaining qualification
work. An entry is an option, not an automatically scheduled change. Keep resolved
entries here so the decision and evidence remain available.

Current work: UPD-01 read-only upstream release discovery and desktop result.
The [branch archive](BRANCH-ARCHIVE.md) preserves 92 obsolete branch tips.
No bulk merge into fork main is needed; reconcile the retained release-channel
branch separately before bringing its new changes into the fork.
Service-start logging is deferred at the user's request.

## Options

| ID | Option | Status | Source |
| --- | --- | --- | --- |
| FM-001 | Record Windows service startup failure reasons outside stderr. | Deferred by user; excluded from current work. | [Maintainer review of #10](https://github.com/sol1/pbsgui/pull/10#pullrequestreview-6518942372) |
| FM-002 | Qualify an upgrade from an existing RC with the service running as LocalSystem. | Pending deployment qualification; maintainer planned a Windows release pass. | [Maintainer review of #10](https://github.com/sol1/pbsgui/pull/10#pullrequestreview-6518942372) |
| FM-003 | Reduce the six warnings from the vendored Windows authentication crate. | Optional, non-blocking maintenance. | [Maintainer review of #8](https://github.com/sol1/pbsgui/pull/8#pullrequestreview-6517930194) |
| FM-004 | Revisit maintenance status of the test-only timezone dependency. | Accepted limitation; monitor. | [Maintainer review of #11](https://github.com/sol1/pbsgui/pull/11#pullrequestreview-6519238114) |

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
