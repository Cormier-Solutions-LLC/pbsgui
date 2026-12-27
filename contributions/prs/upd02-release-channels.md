Adds an **Original / CS** release-channel dropdown to the update-check dialog accepted in #12. Original remains the default. **Check now** previews an unsaved choice; **Save channel** explicitly remembers it. Opening the dialog reads local preferences and does not contact GitHub.

The source is a typed allowlist carried through the existing desktop/engine IPC. The engine stores only the channel in a small atomic JSON file under its protected configuration directory. Explicit CS choices and supported legacy repository identities are retained; malformed, oversized, unknown or conflicting preferences are reported and preserved rather than silently reset.

Release selection keeps Original and CS tag families separate, including legacy cormier-core tags. A deliberate source change can show an equal-numbered or lower release and is labeled as a **manual channel change**, not a normal upgrade. Both the result and browser link stay bound to the requested repository. The existing bounded HTTP behavior and the maintainer's proxy/egress documentation are retained.

Based on upstream `a308fab`, following merged #12. Installer choices, versions, publishing workflows and service startup code are unchanged. There are no new dependencies or lockfile changes. Downloads, installer execution and automatic update policy remain later contributions.

Validation on Windows:
- Workspace formatting and strict workspace/all-target Clippy passed; the final transport-fixture adjustment also passed strict IPC/all-target Clippy.
- All workspace tests excluding administrator-only IPC socket integration passed, as did all 3 IPC library tests.
- All 10 update-check/preference tests and 7 Node dialog fixtures passed. Coverage includes source separation, lower-numbered channel switches, preserving saved/legacy choices and corrupt files, unsaved previews, loading failures, request races and stale links.
- The source-aware real-socket regression passed in hosted Linux CI; an elevated Windows run remains pending. As documented with #12, this local session is not elevated; pipe permissions were preserved. Native dialog/browser behavior and production migration/downgrade scenarios have not been qualified.

Operator details and preference recovery are in `docs/UPDATES.md`. Hosted Linux formatting, strict workspace lint, full workspace/socket tests and seven Node fixtures passed. The Windows installer build is still running at this update.
