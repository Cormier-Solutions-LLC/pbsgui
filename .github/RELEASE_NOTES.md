## PBSGui 0.4.0-cs.rc.25

- Job details include **Reset backups to day 0**, with a reviewed preview and exact `CONFIRM` entry. It clears local tracking and requires a new full on the next run. Destination backups, staged payloads, history and detailed logs remain available. Original tracking is archived for recovery.
- Reset refuses running jobs, active SQL operations and shared SQL checkpoints. Interrupted resets can resume, while new runs remain blocked until the reset completes. Existing schedules remain in control of the next run.
- Web and desktop share a startup health screen. Sign-in waits for the engine and local authentication readiness, with automatic single-flight retries.
- Every shared JavaScript/CSS URL carries the release version. Open web pages refresh after the server version changes; main pages and assets remain served with no-store headers.
- The job editor uses matching tabs and a persistent Back / Cancel / Save footer. Generic starting/running progress placeholders are hidden; staged SQL backups report the active database/phase.
- Missing-history refresh errors open the recovery section without suggesting that already-approved administrator credentials are insufficient.

Targeted reset, authorization, UI and HTTP tests cover confirmation, preservation and readiness. Live production SQL recovery and native desktop installation were not exercised locally. Installer extraction/hash verification remains required before publication. Detailed SQL INFO output, runtime estimates, and the Logging settings panel are a separate follow-up.
