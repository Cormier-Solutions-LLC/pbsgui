Operators currently have to leave the desktop app to find newer releases. This adds an explicit **Check for updates** dialog that shows the installed engine version, the highest newer release from `sol1/pbsgui`, and a release-page link opened in the system browser. Stable releases are the default, with an optional prerelease checkbox.

The existing desktop/engine IPC carries the read-only result. The engine preserves prerelease build identities, compares semantic version precedence, ignores drafts and invalid tags, and checks a bounded list of 100 releases. HTTPS requests have connection/overall timeouts, a 2 MiB response limit and no redirects. Release-page URLs are constructed and checked against the original repository.

This is the first small updater contribution based on `1304c2a`. Existing versioning, installer choices, publication workflows and service startup code are unchanged. Operator and developer instructions are in `docs/UPDATES.md`.

Validation:
- Workspace formatting, strict Clippy across all targets, and workspace tests excluding IPC socket integration passed locally on Windows.
- IPC library wire-format tests and three dependency-free Node dialog tests passed. Added a real-socket terminal-reply regression for hosted CI.
- The initial full local suite stopped in the unchanged generic IPC integration test with Windows error 5 (access denied). This session is not elevated; the existing pipe intentionally permits SYSTEM/Administrators. No pipe permissions were relaxed.
- Hosted Linux formatting, strict Clippy, full workspace/socket and Node tests passed, as did Linux and Windows verification jobs. The Windows installer build is still running at this update. Native dialog focus/Escape and browser handoff, elevated Windows IPC integration, and deployment smoke testing still need qualification. Live PBS/SQL and elevated ACL fixtures were not run locally.

The change performs release discovery only. Installer downloads, source/channel selection and update installation remain separate review steps.
