# Cormier fork release policy

This packaging policy belongs only to `Cormier-Solutions-LLC/pbsgui`. Exclude this
document, `release-cs.yml`, and fork release scripts from upstream maintenance PRs.
Do not merge fork main into upstream to contribute a small fix.

The original repository's publishing workflow and naming remain unchanged. The
CS workflow runs only in this fork and retains the **0.4.0** base with unique
`0.4.0-cs.rc.N` versions. Each release contains exactly seven files:

- `pbsgui_<version>_x64-setup.exe` (offline WebView2 runtime)
- `pbsgui_<version>_x64-setup-online.exe` (download WebView2 when needed)
- `pbsgui-service_<version>_x64-setup.exe` (SQL-host service only)
- `pbsgui-windows-v<version>-windows-x64.zip` and its `.sha256`
- `pbsgui-service-v<version>-windows-x64.zip` and its `.sha256`

The normal desktop installer again defaults to the original desktop and engine,
without an interface-selection page. Explicit unattended component options and
existing component selections remain supported. Separate CS console packages
provide Web, CLI and service deployment choices; see [installation](../docs/INSTALLATION.md).
Only desktop installations need WebView2; service and headless deployments do not.

Before publication the workflow checks the complete asset allowlist, binds ZIP
checksums to filenames, and compares GitHub asset digests to the local files.
Both desktop installers and both ZIPs undergo native package lifecycle checks.
`Test-ReleaseChannels.ps1` separately checks synthetic layout, missing assets,
conflicting names and corrupt checksums without installing software.
The headless CI workflow builds the same seven-file layout with a unique
`-headless.<run>.<attempt>-g<commit>` suffix. Its validator requires `-CiBuild`;
ordinary release validation continues to require a plain `0.4.0-cs.rc.N` version.

The Original release channel is the default in new settings, while existing CS
selections are preserved. Channel selection, cross-channel version handling and
original-installer transport limits are documented in [updates](../docs/UPDATES.md).
Neither channel is automatically allowed to downgrade or replace the other.

Normal upgrades preserve configuration, keys, enrollment and staged backup data.
Stop or safely pause running work before installing. Do not select WIPE.
Repository guards prevent accidental publication upstream; they do not replace
reviewing each contribution's file list and keeping fork packaging separate.
