The backup change detector currently stores file modification times in whole seconds. A same-size edit within the same second can therefore leave the fingerprint unchanged and skip a required backup. Use nanosecond metadata for files and directory entries while preserving exclusions and the existing 32-byte fingerprint format.

Validation: the two controlled rapid-edit regressions fail before this patch; all three change-detection tests pass afterward. Existing stored fingerprints remain readable. The first backup after upgrading can run once because the timestamp representation changed.

Workspace formatting also passes (`cargo fmt --all -- --check`).
