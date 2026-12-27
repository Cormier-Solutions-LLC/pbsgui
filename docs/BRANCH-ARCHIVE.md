# Archived branches

The obsolete branch cleanup preserved every exact branch tip as a remote tag
before deleting the branch. No feature commits, release tags or main branches
were deleted or merged. The [archive manifest](../contributions/branch-archive.json)
records all 92 original names, commit IDs, archive tags, reasons and related PRs.

- 37 branches had already been merged into fork main at their current tip.
- 52 branches belonged to the retired fork review stack, whose PRs were closed.
- 3 focused maintenance branches had been accepted upstream.

All 92 remote archive tags were read back and matched against the recorded
commit before branch deletion. Remote branch deletion used each expected tip as
a lease. Fork main stayed at `d521914e91e8b55597f27f53bae2af3b7af2f7cc`.
86 matching local branches were also removed; the other six were remote-only.

## Restore a branch

Use the exact original branch and archive tag from the manifest. For example:

```powershell
git fetch origin --tags
git switch -c codex/upstream-02-web-host archive/obsolete-branches/codex/upstream-02-web-host
git push -u origin codex/upstream-02-web-host
```

The tags retain the full reachable history, including retired review work that
was never merged. Existing closed PR discussions remain available on GitHub.
Archive tags begin with `archive/`, so they do not match the release tag triggers.

## Changes that still need reconciliation

Keep `codex/release-channels-original-installers`: it contains unmerged Original/CS
selection and installer/publication changes. Adapt those against current fork
main in a focused future review; do not discard or merge the old snapshot blindly.

Keep `codex/upstream-series`, `codex/upstream-source-b970e41`, active feature,
release and development branches, and extraction checkpoints that have not been
proven obsolete. Active worktrees and open PR heads were excluded from deletion.

## Do upstream contribution branches need merging into the fork?

Usually no. They extract or adapt existing fork features to upstream's smaller
codebase. Merging the whole extraction stack back can duplicate changes and
introduce conflicts. Compare each accepted contribution with current fork main
and port only genuinely new fixes through a focused fork PR. Keep fork-specific
features and release configuration intact. No merge is authorized by cleanup.
