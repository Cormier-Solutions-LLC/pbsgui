# Contribution tracking

- [UPSTREAM-SERIES.md](../docs/UPSTREAM-SERIES.md): accepted contributions and order policy.
- [NEXT-UPSTREAM-FEATURES.md](../docs/NEXT-UPSTREAM-FEATURES.md): proposed feature boundaries.
- [FUTURE-MAINTENANCE.md](../docs/FUTURE-MAINTENANCE.md): running optional feedback and qualification work.
- [queue.json](queue.json): branch tips, PR state and validation evidence.

Update the maintenance options file when new review feedback, user decisions or
qualification evidence arrives. Keep optional suggestions distinct from the
selected contribution. Update queue state and document links when an option is
selected or a PR changes state. Preserve completed and deferred history.

Submit one focused draft upstream PR at a time. Revalidate after rebasing onto
current upstream main; report rejection reasons before proceeding. Preserve
maintainer changes and both main branches. Merging and publishing are outside
the contribution preparation workflow.

[Archived branches](../docs/BRANCH-ARCHIVE.md) records the obsolete branch cleanup
and restoration commands. Archive tags preserve the retired review commits.

The queue keeps historical maintenance contributions in `entries` and current
focused updater contributions in `feature_entries`. UPD-01 is draft upstream #12;
record review outcomes and any new maintenance options before advancing.
