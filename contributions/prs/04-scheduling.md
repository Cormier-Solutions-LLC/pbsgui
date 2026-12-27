A fixed one-hour adjustment can lose scheduled backups in zones with a 30-minute daylight-saving gap or a skipped civil day. Resolve gaps using the actual offsets on either side of the transition, while retaining the earlier occurrence during a repeated time. Keep the existing Chrono implementation and add chrono-tz only for deterministic tests.

Validation: Lord Howe's half-hour gap and Apia's skipped day fail before the patch. All 12 scheduler tests pass afterward, including ordinary schedules, the New York gap/fold, leap days and invalid clocks. Strict engine/core Clippy checks pass.

Workspace formatting also passes (`cargo fmt --all -- --check`). The lockfile preserves existing dependency versions while adding the timezone fixtures.

