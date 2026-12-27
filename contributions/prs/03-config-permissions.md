Secure the application configuration directory before reading settings or opening engine IPC. Return directory/ACL errors instead of continuing startup, secure existing Windows children, and reject reparse points. Keep the Windows service in StartPending until this succeeds and report a stopped/error state if it fails.

Validation: the isolated engine-startup test confirms a blocked configuration path exits before IPC starts; configuration error propagation and strict engine/core Clippy checks pass. The native Windows ownership/junction test is wired into elevated hosted Windows CI; it was not run locally. No account, web UI or configuration encryption changes are included.

Workspace formatting also passes (`cargo fmt --all -- --check`).

