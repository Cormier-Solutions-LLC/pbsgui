# Security alert review

This review covers 115 open CodeQL alerts on the default branch at commit
`544e7976fec0a3a01a6647d822d5aa6608a79ebf`. GitHub reported no open Dependabot
or secret-scanning alerts. Per-alert evidence and source links are recorded in
[codeql-review.json](../.github/security/codeql-review.json).

| Disposition | Count | Treatment |
| --- | ---: | --- |
| Code changes | 5 | Validate update links, check VSS pointers, strengthen two test assertions |
| Verified false positives | 106 | Record evidence individually; retain scanning and regression tests |
| Accepted compatibility risk | 4 | Preserve the explicit SQL TLS bypass, as authorized by the owner |

All 85 critical hard-coded-value alerts were reviewed. Eighty-one concern test-only
fixtures. Four identify an unavailable-account dummy value, two omitted connection
credential defaults, and a key-derivation output buffer. None supplies a working
deployed default credential or fixed production encryption key.

The password-hashing alert concerns fingerprints of random bootstrap tokens or
saved account records whose passwords are already hashed with Argon2. Password
creation and verification continue using salted Argon2. Test diagnostics and
interactive account-name displays are distinct from logging passwords or private keys.

The update handoff stores only a public version tag and start time in sessionStorage.
It does not retain certificates or credentials. No CodeQL rule is disabled; tests
and vendor sources remain scanned. New alerts still require individual review.
Code changes are not closed until GitHub analyzes the merged code.

GitHub read-back after applying the review confirmed 106 false-positive/test-fixture
dispositions and four accepted-risk dispositions. Five code-change findings remain
open. Each dismissal links its rationale to PR #49; this report is not a blanket
allowlist for future findings.

## Accepted SQL TLS compatibility risk

The owner explicitly requested preservation of the existing opt-in certificate
bypass while accepting these four findings for compatibility. Native and OpenTLS
branches disable certificate and hostname verification only when `config.trust.bypass`
is enabled. This PR changes neither the setting nor its defaults. Encryption alone
does not authenticate the server in this mode; prefer a trusted CA or approved
certificate pin. These are accepted risks, not false-positive findings.

## Separate configuration-encryption PR

Configuration encryption follows this security PR. Use a randomly generated key
protected by the machine secure store and service identity. A public machine ID
alone is not a secret key. Preserve the protected key across upgrades and reinstalls,
and provide a separately encrypted recovery export for same-machine or replacement
machine restore. Credentials and connection metadata must not appear in plaintext
configuration, logs or exports.

Migration must be atomic and recoverable, with a verified recovery backup and clear
failure behavior if the machine key is unavailable. Use established authenticated
encryption and key-storage libraries. Verify tampering, incorrect recovery credentials,
reinstall and migration behavior. Do not claim protection from administrators who
control the process or operating system. This PR records that follow-up scope; it
does not change the configuration storage format.

## RC32 follow-up

The three remaining findings are addressed without changing TLS compatibility:
#124 replaces the fixed recovery fixture password with a new random password
per test; #123 removes the username from the console sign-in diagnostic; #116
keeps remote-install responses in memory instead of browser session storage.
Live dialog polling continues. After a page reload, installation progress and
results remain available through the authenticated Tasks history.

The existing explicitly enabled TLS bypass remains an accepted compatibility
risk. Installer-only release downloads require a valid GitHub SHA-256 digest;
extraction refuses mismatched bytes and executables without the safe-mode marker.
