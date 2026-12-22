//! Add the matching CLI without replacing the engine or changing installed interfaces.
use super::*;
fn cli_path() -> PathBuf {
    directory().join("cli/pbsgui-cli.exe")
}
fn record_path() -> PathBuf {
    directory().join("cli/component.json")
}
fn installed_path() -> anyhow::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("pbsgui-cli.exe"))
}
fn prepared(settings: &UpdateSettings) -> anyhow::Result<Option<String>> {
    let bytes = match std::fs::read(record_path()) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    ensure!(bytes.len() < 65536, "CLI component record is too large");
    let record: Value = crate::signed::deserialize(&bytes)?;
    if record["repository"] != settings.repository || record["version"] != current() {
        return Ok(None);
    }
    let expected = record["sha256"]
        .as_str()
        .context("Invalid CLI component checksum")?;
    crate::sql::native::no_reparse(&cli_path())?;
    Ok(file_hash(&cli_path()).ok().filter(|hash| hash == expected))
}
pub fn status() -> anyhow::Result<Value> {
    let settings: UpdateSettings = load(SETTINGS)?;
    let sha = prepared(&settings)?;
    let target = installed_path()?;
    Ok(
        json!({"installed":target.is_file(),"installation_path":target,"can_install":install_directory().is_ok(),"prepared":sha.is_some(),"download_sha256":sha,"download_url":"/api/settings/cli/download","version":current()}),
    )
}
pub async fn prepare() -> anyhow::Result<Value> {
    let _operation = OPERATIONS.lock().await;
    prepare_inner().await?;
    status()
}
async fn prepare_inner() -> anyhow::Result<()> {
    ensure!(
        cfg!(windows),
        "Windows CLI preparation requires a Windows PBSGui engine"
    );
    let mut settings: UpdateSettings = load(SETTINGS)?;
    if prepared(&settings)?.is_some() {
        return Ok(());
    }
    ensure!(!installing(), "An update installation is in progress");
    let tag = format!(
        "v{}",
        version(current()).context("Install a published PBSGui version to add its matching CLI")?
    );
    let data = bytes(
        &format!(
            "https://api.github.com/repos/{}/releases/tags/{tag}",
            settings.repository
        ),
        4 * 1024 * 1024,
    )
    .await?;
    let release: Value = serde_json::from_slice(&data)?;
    settings.include_prereleases = true;
    let release = choose_release(&json!([release]), &settings, "0.0.0").context(
        "The running version has no completed Windows package in the configured repository",
    )?;
    ensure!(
        release.tag == tag,
        "CLI version must match the running engine"
    );
    let mut state = State {
        repository: settings.repository.clone(),
        available: Some(release),
        transient: true,
        ..State::default()
    };
    download_inner(&settings, &mut state).await?;
    let package = package_path(state.available.as_ref().unwrap())?;
    let output = cli_path();
    std::fs::create_dir_all(output.parent().unwrap())?;
    crate::sql::native::no_reparse(&output)?;
    let temporary = output.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let content = extract_cli(&package, &temporary).await?;
    crate::signed::write_atomic(&output, &content)?;
    let sha = file_hash(&output)?;
    crate::signed::write_atomic(
        &record_path(),
        &crate::signed::serialize(
            &json!({"repository":settings.repository,"version":current(),"sha256":sha}),
        )?,
    )?;
    Ok(())
}
async fn extract_cli(package: &Path, temporary: &Path) -> anyhow::Result<Vec<u8>> {
    // Exact entry only: no archive paths are used as destinations, and no downloaded script runs.
    let script = r#"$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.IO.Compression.FileSystem; $zip=[IO.Compression.ZipFile]::OpenRead($env:PBSGUI_CLI_PACKAGE); try { $entries=@($zip.Entries | Where-Object { $_.FullName -ceq 'pbsgui-cli.exe' }); if($entries.Count -ne 1 -or $entries[0].Length -lt 2 -or $entries[0].Length -gt 67108864 -or (($entries[0].ExternalAttributes -shr 16) -band 0xF000) -eq 0xA000){throw 'Missing or invalid matching CLI executable'}; $inputStream=$entries[0].Open();$outputStream=[IO.File]::Open($env:PBSGUI_CLI_OUTPUT,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write);try{$buffer=New-Object byte[] 65536;$written=0L;while(($count=$inputStream.Read($buffer,0,$buffer.Length)) -gt 0){$written+=$count;if($written -gt $entries[0].Length -or $written -gt 67108864){throw 'CLI executable exceeds its declared length'};$outputStream.Write($buffer,0,$count)}}finally{$outputStream.Dispose();$inputStream.Dispose()};if((Get-Item -LiteralPath $env:PBSGUI_CLI_OUTPUT).Length -ne $entries[0].Length){throw 'Incomplete CLI executable'} } finally {$zip.Dispose()}"#;
    let mut command = tokio::process::Command::new(
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    );
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("PBSGUI_CLI_PACKAGE", package)
        .env("PBSGUI_CLI_OUTPUT", &temporary)
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let result = tokio::time::timeout(Duration::from_secs(60), command.output()).await;
    let valid = match result {
        Ok(Ok(result)) => result.status.success(),
        _ => false,
    };
    if !valid {
        let _ = std::fs::remove_file(&temporary);
        anyhow::bail!("Could not extract the matching CLI executable; no installed files changed")
    }
    let content = std::fs::read(&temporary)?;
    let _ = std::fs::remove_file(&temporary);
    ensure!(
        content.len() <= 64 * 1024 * 1024 && content.starts_with(b"MZ"),
        "Invalid Windows CLI executable"
    );
    Ok(content)
}
pub async fn install() -> anyhow::Result<Value> {
    let _operation = OPERATIONS.lock().await;
    ensure!(!installing(), "An update installation is in progress");
    let target = install_directory()?.join("pbsgui-cli.exe");
    crate::sql::native::no_reparse(&target)?;
    if target.is_file() {
        let mut view = status()?;
        view["message"] = "CLI is already installed beside the engine.".into();
        return Ok(view);
    }
    prepare_inner().await?;
    let settings: UpdateSettings = load(SETTINGS)?;
    let expected = prepared(&settings)?.context("Prepare and verify the matching CLI first")?;
    install_file(&cli_path(), &target, &expected)?;
    let mut view = status()?;
    view["message"] =
        "CLI installed on the PBSGui server beside the engine. Future updates will retain it."
            .into();
    Ok(view)
}

fn install_file(source: &Path, target: &Path, expected: &str) -> anyhow::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)?;
    let result = (|| -> anyhow::Result<()> {
        std::io::copy(&mut std::fs::File::open(source)?, &mut file)?;
        file.sync_all()?;
        ensure!(
            file_hash(&target)? == expected,
            "Installed CLI verification failed"
        );
        Ok(())
    })();
    drop(file);
    if let Err(error) = result {
        let _ = std::fs::remove_file(&target);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cli_downloads_do_not_replace_the_application_update_selection() {
        let path = crate::config::config_dir().join(STATE);
        let previous = std::fs::read(&path).ok();
        let active = State {
            repository: "owner/application".into(),
            checked_at: 123,
            ..State::default()
        };
        save_state(&active).unwrap();
        let expected = std::fs::read(&path).unwrap();
        save_state(&State {
            repository: "owner/cli".into(),
            transient: true,
            ..State::default()
        })
        .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), expected);
        match previous {
            Some(bytes) => crate::signed::write_atomic(&path, &bytes).unwrap(),
            None => std::fs::remove_file(&path).unwrap(),
        }
    }
    #[test]
    fn adding_cli_preserves_existing_files_and_rejects_changed_bytes() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("verified.exe");
        let target = temp.path().join("installed.exe");
        std::fs::write(&source, b"MZfixture verified CLI").unwrap();
        let expected = file_hash(&source).unwrap();
        install_file(&source, &target, &expected).unwrap();
        assert_eq!(file_hash(&target).unwrap(), expected);
        assert!(install_file(&source, &target, &expected).is_err());
        assert_eq!(file_hash(&target).unwrap(), expected);
        let invalid = temp.path().join("invalid.exe");
        assert!(install_file(&source, &invalid, &"0".repeat(64)).is_err());
        assert!(!invalid.exists());
    }
    #[cfg(windows)]
    #[tokio::test]
    async fn extraction_selects_only_the_exact_cli_entry() {
        let temp = tempfile::tempdir().unwrap();
        let package = temp.path().join("package.zip");
        let output = temp.path().join("cli.tmp");
        let script = r#"$ErrorActionPreference='Stop';Add-Type -AssemblyName System.IO.Compression.FileSystem;Add-Type -AssemblyName System.IO.Compression;$zip=[IO.Compression.ZipFile]::Open($env:PBSGUI_TEST_PACKAGE,[IO.Compression.ZipArchiveMode]::Create);try{foreach($name in @('pbsgui-cli.exe','../never-extract.txt')){$entry=$zip.CreateEntry($name);$stream=$entry.Open();try{$bytes=[Text.Encoding]::UTF8.GetBytes('MZfixture');$stream.Write($bytes,0,$bytes.Length)}finally{$stream.Dispose()}}}finally{$zip.Dispose()}"#;
        let result = tokio::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("PBSGUI_TEST_PACKAGE", &package)
            .output()
            .await
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(extract_cli(&package, &output).await.unwrap(), b"MZfixture");
        assert!(!temp.path().join("never-extract.txt").exists());
        assert!(!output.exists());
    }
}
