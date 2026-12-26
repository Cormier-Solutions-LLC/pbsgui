# Cormier fork release policy

This packaging policy belongs only to `Cormier-Solutions-LLC/pbsgui`.
Do not include the fork packaging commit, this document, `release-cs.yml` or
`Test-CsRelease.ps1` in contributions to `sol1/pbsgui`. Cherry-pick the separate
security-fix commit when preparing an upstream contribution; do not merge the
fork main branch into upstream.

`release-cs.yml` runs only for the exact fork repository. The original release
workflow and full Windows CI build still run in other repositories, including
upstream. The fork retains Linux tests, Windows authentication/encryption tests,
one online installer build, the service installer and native package lifecycle
checks. It publishes exactly these two assets:

- `pbsgui_<version>_x64-setup-online.exe`
- `pbsgui-service_<version>_x64-setup.exe`

No offline WebView2 bundle, downloadable package ZIP or checksum sidecar is
published. Before publication, the workflow checks the complete asset allowlist
and compares GitHub SHA-256 digests with the validated local files.

Installer-only updates require RC32 or later. RC31 and older controllers and
relay agents discover updates using ZIP assets, so install RC32 manually once
with the appropriate EXE, or upgrade the controller to RC33 and use its
**Relay agents > Push upgrade** flow with one-time Windows administrator
credentials over existing secure WinRM. Configuration, encryption keys, enrollment, staged
backups and recovery records are preserved by a normal upgrade. Stop or safely
pause running work before installing. Do not select WIPE.

RC32 verifies the GitHub asset SHA-256 digest, then uses the online installer
extraction-only mode. It never runs a normal installation just to extract files.
Private ZIPs are still used inside the protected staging directory for rollback,
selective component installation and authenticated remote transfer; these are
transport files, not extra release builds or downloadable assets. Legacy
ZIP-based releases remain supported for other configured repositories.

Repository guards prevent this workflow from running upstream even if its file
is copied there accidentally. They cannot prevent someone deliberately copying
commits; review the upstream PR file list and exclude the fork packaging commit.

## Documentation for each release

1. Update the user guides and screenshots for the release. Write the GitHub
   release body in `.github/RELEASE_NOTES.md` and add the version to
   `docs/wiki/Release-Notes.md`, including the release link, upgrade steps and
   any validation limits. Update the current release link on the wiki home.
2. After the release is verified, publish the wiki from the reviewed docs
   checkout with `./scripts/Publish-Wiki.ps1 -Branch main`. Use
   `-GenerateOnly -WikiDirectory <path>` to preview the generated pages.
3. Verify the live wiki release entry, affected guide links and screenshots.
