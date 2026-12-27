# Sequential upstream contributions

Only one contribution is submitted to `sol1/pbsgui` at a time. Nothing is merged
automatically. The original author can review or decline each change independently.

| Order | Contribution | State |
| --- | --- | --- |
| 1 | [Windows authentication RNG dependency](https://github.com/sol1/pbsgui/pull/8) | Merged by the maintainer |
| 2 | [Precise file change detection](https://github.com/sol1/pbsgui/pull/9) | Merged by the maintainer |
| 3 | [Configuration permissions and fail-closed startup](https://github.com/sol1/pbsgui/pull/10) | Merged by the maintainer |
| 4 | [Scheduling across clock changes](https://github.com/sol1/pbsgui/pull/11) | Merged by the maintainer |
| 5 | [Original/CS release channels and desktop packaging](https://github.com/Cormier-Solutions-LLC/pbsgui/tree/codex/release-channels-original-installers) | Prepared on the fork; upstream updater prerequisites needed |

All four submitted contributions (#8-#11) have been merged by the maintainer.
Automatic submission monitoring has stopped at the updater prerequisite boundary.
The [restructured feature sequence](NEXT-UPSTREAM-FEATURES.md) describes focused
updater contributions. [Future maintenance options](FUTURE-MAINTENANCE.md) records
optional feedback and qualification work; service-start logging is deferred by
the user. No additional PR is open. Full fork feature parity remains future work.

[queue.json](../contributions/queue.json) records exact source tips, old parent
tips, focused validation commands and contribution boundaries. The PR descriptions
are in [contributions/prs](../contributions/prs). The
[tracking guide](../contributions/README.md) explains how to maintain the plan,
options and queue. Local checks do not replace
upstream CI or elevated native Windows tests.

After a confirmed merge into upstream main, rebase only the next patch onto the
updated main using its saved old parent tip, run its focused checks, and submit
one draft PR against upstream main. Preserve maintainer changes after squash
merges. Use an explicit expected-head lease if updating a prepared branch. Record
the new tip and PR before advancing. Do not merge PRs or create upstream bases.

If the current PR is closed unmerged or explicitly rejected, stop and report the
maintainer's reason with a link. If no reason was given, say so. Changes requested,
failed CI, conflicting edits or ambiguous feedback hold the queue for review.
Keep existing contributions draft unless the user changes that instruction.

The release-channel branch defaults new settings to Original, preserves existing
CS selections, isolates caches by repository and requires manual channel switches.
It retains the 0.4.0 base and unique CS installer names, restores offline/online
desktop downloads and the normal desktop component default, and keeps separate
CS management/service packages. Original installers without extraction support
are download/manual-migration only. Upstream currently lacks the updater and
web settings on which this patch depends; do not send the entire fork as this PR.
Fork publishing configuration stays out of upstream maintenance contributions.

The previous 52 fork review PRs (#57-#108) are closed without merging. Their
exact branch tips remain available as [archive tags](BRANCH-ARCHIVE.md).
The temporary fork merge-order ruleset was removed;
existing security rules were preserved. The old review manifest and helper are
archived under `contributions/archive/initial-stack` and are no longer active.
The larger feature inventory is reference material, not a bulk submission plan.

## Active feature contribution

[Draft upstream PR #12](https://github.com/sol1/pbsgui/pull/12) adds read-only
desktop release checks from the original repository. It is the sole open upstream
contribution. Local validation and the administrator-only IPC limitation are
recorded in the queue; native follow-up is FM-006. Hosted Linux tests and both
verification jobs passed; the Windows installer build is still running.
Await the maintainer's review before submitting the next contribution. No merges
were performed. Fork main and its feature set remain independent of this patch.
