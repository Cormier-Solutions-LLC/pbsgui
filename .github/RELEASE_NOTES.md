## PBSGui 0.4.0-cs.rc.40

- Treat a connection reset during the relay update reply as an uncertain outcome and keep watching for the exact requested version. Verified reconnection completes the update and clears stale relay status.
- Reconcile the saved installer result when a relay restarts and when it receives work. Configuration and backup sessions remain deferred while the installer still owes a result.

Upgrade the controller using the online installer while jobs and transfers are idle. If an older relay remains connected but reports an installation is blocking configuration, run the RC40 service-only installer locally with enrollment and staging blank. Verify that it reconnects and opens **Configure**.

[Relay update and recovery guide](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Relay-Updates)
