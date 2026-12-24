//! Machine-protected configuration storage. Never derive keys from public hardware IDs.
use anyhow::{ensure, Context};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

const MAGIC: &[u8] = b"PBSGUI-CONFIG-1\n";
const MARKER: &str = "configuration-protection.json";
const MAX: usize = 32 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyFile {
    version: u32,
    protected: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bound {
    purpose: String,
    name: String,
    data: String,
}
#[derive(Serialize, Deserialize)]
struct Export {
    format: String,
    version: u32,
    salt: String,
    data: String,
}

/// Separate from application settings: normal uninstall/reinstall retains this directory.
pub fn key_directory(root: &Path) -> anyhow::Result<PathBuf> {
    let name = root
        .file_name()
        .context("Configuration directory has no name")?
        .to_string_lossy();
    Ok(root.with_file_name(format!("{name}-keys")))
}
fn private_directory(path: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(path)?;
    ensure!(
        !std::fs::symlink_metadata(path)?.file_type().is_symlink(),
        "Key directory cannot be a link"
    );
    #[cfg(windows)]
    crate::config::harden_object(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
/// Write ciphertext only, including in temporary files. Flush before atomic replacement.
pub fn atomic_raw(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension(format!("{}.new", crate::accounts::random_secret()));
    let result = (|| -> anyhow::Result<()> {
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}
fn lock(root: &Path) -> anyhow::Result<std::fs::File> {
    let dir = key_directory(root)?;
    private_directory(&dir)?;
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(dir.join("configuration.lock"))?;
    file.lock()?;
    Ok(file)
}
fn key_path(root: &Path) -> anyhow::Result<PathBuf> {
    Ok(key_directory(root)?.join("configuration.key"))
}
fn load_key(root: &Path) -> anyhow::Result<[u8; 32]> {
    let path = key_path(root)?;
    let meta = std::fs::symlink_metadata(&path).context("Configuration key is missing. Restore its encrypted key backup locally with pbsgui-config configuration-key restore; existing files were preserved")?;
    ensure!(
        meta.is_file() && !meta.file_type().is_symlink() && meta.len() <= 65536,
        "Invalid configuration key file"
    );
    #[cfg(windows)]
    crate::config::harden_object(&path)?;
    let record: KeyFile = serde_json::from_slice(&std::fs::read(path)?)?;
    ensure!(record.version == 1, "Unsupported configuration key version");
    let key = unprotect(&STANDARD.decode(record.protected)?)
        .context("Configuration key belongs to another Windows installation or is damaged. Restore the password-protected key backup")?;
    key.try_into()
        .map_err(|_| anyhow::anyhow!("Invalid configuration key length"))
}
fn save_key(root: &Path, key: &[u8; 32]) -> anyhow::Result<()> {
    atomic_raw(
        &key_path(root)?,
        &serde_json::to_vec(&KeyFile {
            version: 1,
            protected: STANDARD.encode(protect(key)?),
        })?,
    )
}
fn id(key: &[u8; 32]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(key))
}
fn managed_name(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    if relative
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    let name = relative.to_str()?.replace('\\', "/");
    // Explicit configuration inventory: recovery journals, logs and external-helper reports
    // retain their existing formats. Add new settings stores here with their reader/writer.
    if matches!(
        name.as_str(),
        "web.json"
            | "users.json"
            | "jobs.json"
            | "sql-connections.json"
            | "pbs-servers.json"
            | "notifications.json"
            | "metrics.json"
            | "tls-settings.json"
            | "integrations.json"
            | "logging.json"
            | "sql-backup-settings.json"
            | "update-settings.json"
            | "configuration-schedule.json"
            | "configuration-restore.json"
            | "proxmox-auth.json"
            | "relay.json"
            | "relay-server.json"
            | "relay-staging.json"
            | "service-enrollment.pending.json"
            | "secrets-dev.json"
            | "bootstrap-key.txt"
    ) {
        return Some(name);
    }
    if (name.starts_with("web-tls/") || name.starts_with("relay/"))
        && (name.ends_with("key.pem") || name.ends_with("key.der"))
    {
        return Some(name);
    }
    None
}
fn encrypted(key: &[u8; 32], name: &str, bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    ensure!(bytes.len() <= MAX, "Configuration file exceeds 32 MiB");
    let data = serde_json::to_vec(&Bound {
        purpose: "pbsgui-configuration".into(),
        name: name.into(),
        data: STANDARD.encode(bytes),
    })?;
    let mut out = MAGIC.to_vec();
    out.extend(pbs_client::CryptConfig::new(*key).encrypt_blob(&data)?);
    Ok(out)
}
fn decrypted(key: &[u8; 32], name: &str, bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    ensure!(
        bytes.len() <= MAX * 2,
        "Encrypted configuration file is too large"
    );
    let blob = bytes
        .strip_prefix(MAGIC)
        .context("Expected encrypted configuration")?;
    let data = pbs_client::CryptConfig::new(*key).decrypt_blob(blob)
        .map_err(|_| anyhow::anyhow!("Configuration authentication failed; wrong machine key or damaged file. Files were preserved"))?;
    let bound: Bound = serde_json::from_slice(&data)?;
    ensure!(
        bound.purpose == "pbsgui-configuration" && bound.name == name,
        "Encrypted configuration belongs to a different file"
    );
    Ok(STANDARD.decode(bound.data)?)
}
fn managed_files(root: &Path) -> anyhow::Result<Vec<(PathBuf, String)>> {
    let mut files = Vec::new();
    for directory in [root.to_path_buf(), root.join("web-tls"), root.join("relay")] {
        if !directory.exists() {
            continue;
        }
        ensure!(
            !std::fs::symlink_metadata(&directory)?
                .file_type()
                .is_symlink(),
            "Configuration cannot contain links"
        );
        for entry in std::fs::read_dir(directory)? {
            let entry = entry?;
            if let Some(name) = managed_name(root, &entry.path()) {
                ensure!(
                    entry.file_type()?.is_file(),
                    "Managed configuration must be a regular file"
                );
                files.push((entry.path(), name));
            }
        }
    }
    Ok(files)
}
/// Serialize cross-process first use and migrate by atomic ciphertext replacement, without plaintext backups.
pub fn initialize_at(root: &Path) -> anyhow::Result<()> {
    let _lock = lock(root)?;
    let files = managed_files(root)?;
    let marker = root.join(MARKER);
    for (path, name) in &files {
        let metadata = std::fs::metadata(path)?;
        ensure!(
            metadata.len() <= (MAX * 2) as u64,
            "Configuration file is too large; original preserved"
        );
        let bytes = std::fs::read(path)?;
        if !bytes.starts_with(MAGIC) && name.ends_with(".json") {
            serde_json::from_slice::<serde_json::Value>(&bytes)
                .context("Legacy configuration is damaged; original preserved")?;
        }
    }
    let key = if key_path(root)?.exists() {
        load_key(root)?
    } else {
        ensure!(!marker.exists() && !files.iter().any(|(p,_)|std::fs::read(p).is_ok_and(|b|b.starts_with(MAGIC))), "Configuration key is missing. Restore its encrypted key backup; refusing to generate a replacement");
        let key = pbs_client::random_key()?;
        save_key(root, &key)?;
        key
    };
    if marker.exists() {
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&marker)?)?;
        ensure!(
            saved["key_id"].as_str() == Some(id(&key).as_str()),
            "Configuration key identity mismatch; restore the original key backup"
        );
    }
    // Validate every encrypted file before changing any legacy file.
    for (path, name) in &files {
        let bytes = std::fs::read(path)?;
        ensure!(
            !marker.exists() || bytes.starts_with(MAGIC),
            "Encrypted configuration was replaced with plaintext; file preserved: {}",
            path.display()
        );
        if bytes.starts_with(MAGIC) {
            decrypted(&key, name, &bytes)?;
        }
    }
    for (path, name) in files {
        let bytes = std::fs::read(&path)?;
        if !bytes.starts_with(MAGIC) {
            atomic_raw(&path, &encrypted(&key, &name, &bytes)?)?;
        }
    }
    atomic_raw(
        &marker,
        &serde_json::to_vec(
            &serde_json::json!({"version":1,"key_id":id(&key),"protection":if cfg!(windows){"Windows machine DPAPI + restricted ACL"}else{"owner-only key file"}}),
        )?,
    )
}
pub fn initialize() -> anyhow::Result<()> {
    let root = crate::config::config_dir();
    hold_usage(&root)?;
    initialize_at(&root)
}
fn hold_usage(root: &Path) -> anyhow::Result<()> {
    static USAGE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::BTreeMap<PathBuf, std::fs::File>>,
    > = std::sync::OnceLock::new();
    let mut files = USAGE
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| anyhow::anyhow!("Configuration usage lock failed"))?;
    if !files.contains_key(root) {
        let file = usage_file(root)?;
        file.lock_shared()?;
        files.insert(root.to_owned(), file);
    }
    Ok(())
}
fn usage_file(root: &Path) -> anyhow::Result<std::fs::File> {
    let directory = key_directory(root)?;
    private_directory(&directory)?;
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok(options.open(directory.join("usage.lock"))?)
}
/// Identifiers and protection status only; never returns key material.
pub fn status(root: &Path) -> anyhow::Result<serde_json::Value> {
    if !root.join(MARKER).exists() {
        return Ok(serde_json::json!({"enabled":false}));
    }
    let key = load_key(root)?;
    Ok(
        serde_json::json!({"enabled":true,"key_id":id(&key),"machine_bound":cfg!(windows),"key_directory":key_directory(root)?}),
    )
}
/// Reads other application data unchanged; protected configuration must authenticate before parsing.
fn storage_root(path: &Path) -> Option<PathBuf> {
    let default = crate::config::config_dir();
    path.ancestors()
        .skip(1)
        .find(|root| *root == default || root.join(MARKER).is_file())
        .map(Path::to_path_buf)
}
pub fn read(path: impl AsRef<Path>) -> std::io::Result<Vec<u8>> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    let Some(root) = storage_root(path) else {
        return Ok(bytes);
    };
    let Some(name) = managed_name(&root, path) else {
        return Ok(bytes);
    };
    if !bytes.starts_with(MAGIC) {
        if root.join(MARKER).exists() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Encrypted configuration was replaced with plaintext; file preserved",
            ));
        }
        return Ok(bytes);
    }
    let result = hold_usage(&root)
        .and_then(|()| load_key(&root))
        .and_then(|key| decrypted(&key, &name, &bytes));
    result.map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{e:#}")))
}
pub fn read_to_string(path: impl AsRef<Path>) -> std::io::Result<String> {
    String::from_utf8(read(path)?)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}
pub fn seal_for_path(path: &Path, bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    let Some(root) = storage_root(path) else {
        return Ok(bytes.to_vec());
    };
    let Some(name) = managed_name(&root, path) else {
        return Ok(bytes.to_vec());
    };
    hold_usage(&root)?;
    let key = load_key(&root)?;
    if root.join(MARKER).exists() && path.exists() {
        let original = std::fs::read(path)?;
        ensure!(
            original.starts_with(MAGIC),
            "Encrypted configuration was replaced with plaintext; refusing to overwrite it"
        );
        decrypted(&key, &name, &original)?;
    }
    encrypted(&key, &name, bytes)
}
/// Only place this value inside an already password-encrypted recovery snapshot.
pub fn key_for_backup(root: &Path) -> anyhow::Result<Option<String>> {
    if !root.join(MARKER).exists() {
        return Ok(None);
    }
    Ok(Some(STANDARD.encode(load_key(root)?)))
}
fn derive(password: &str, salt: &[u8]) -> anyhow::Result<pbs_client::CryptConfig> {
    ensure!(
        (12..=256).contains(&password.len()) && salt.len() == 32,
        "Recovery password must be 12–256 bytes"
    );
    // Argon2 overwrites the complete output. Keep the buffer secret-valued even
    // before derivation rather than introducing a constant key-shaped value.
    let mut key = pbs_client::random_key()?;
    argon2::Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon2::Params::new(19 * 1024, 2, 1, Some(32))
            .map_err(|_| anyhow::anyhow!("Invalid recovery parameters"))?,
    )
    .hash_password_into(password.as_bytes(), salt, &mut key)
    .map_err(|_| anyhow::anyhow!("Cannot derive recovery key"))?;
    Ok(pbs_client::CryptConfig::new(key))
}
pub fn export_key(root: &Path, password: &str) -> anyhow::Result<String> {
    let key = load_key(root)?;
    let salt = pbs_client::random_key()?;
    let bytes = serde_json::to_vec(&serde_json::json!({"machine_key":STANDARD.encode(key)}))?;
    Ok(serde_json::to_string(&Export {
        format: "pbsgui-config-key".into(),
        version: 1,
        salt: STANDARD.encode(salt),
        data: STANDARD.encode(derive(password, &salt)?.encrypt_blob(&bytes)?),
    })?)
}
/// Offline recovery: caller must require OS administration and stopped application services.
/// Accept either a key-only export or an application configuration recovery backup.
pub fn restore_key(root: &Path, data: &str, password: &str) -> anyhow::Result<String> {
    ensure!(data.len() <= 24 * 1024 * 1024, "Recovery file is too large");
    let envelope: Export = serde_json::from_str(data)?;
    ensure!(
        envelope.version == 1
            && matches!(
                envelope.format.as_str(),
                "pbsgui-config-key" | "pbsgui-configuration"
            ),
        "Unsupported key recovery file"
    );
    let bytes = derive(password, &STANDARD.decode(envelope.salt)?)?
        .decrypt_blob(&STANDARD.decode(envelope.data)?)
        .map_err(|_| anyhow::anyhow!("Wrong recovery password or damaged recovery file"))?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)?;
    let key:[u8;32]=STANDARD.decode(value["machine_key"].as_str().context("This older backup has no machine key; use its configuration restore on a fresh installation")?)?.try_into().map_err(|_|anyhow::anyhow!("Invalid recovery key"))?;
    let usage = usage_file(root)?;
    usage.try_lock().map_err(|_|anyhow::anyhow!("Close PBSGui applications and stop the engine and web services before restoring the key"))?;
    let _lock = lock(root)?;
    for (path, name) in managed_files(root)? {
        let bytes = std::fs::read(path)?;
        ensure!(
            !root.join(MARKER).exists() || bytes.starts_with(MAGIC),
            "Encrypted configuration was replaced with plaintext; file preserved"
        );
        if bytes.starts_with(MAGIC) {
            decrypted(&key, &name, &bytes)?;
        }
    }
    if root.join(MARKER).exists() {
        let marker: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join(MARKER))?)?;
        ensure!(
            marker["key_id"].as_str() == Some(id(&key).as_str()),
            "Recovery key does not match this installation; current key preserved"
        );
    }
    save_key(root, &key)?;
    Ok(id(&key))
}

#[cfg(windows)]
fn dpapi(bytes: &[u8], encrypt: bool) -> anyhow::Result<Vec<u8>> {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::{LocalFree, HLOCAL},
            Security::Cryptography::{
                CryptProtectData, CryptUnprotectData, CRYPTPROTECT_LOCAL_MACHINE,
                CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
            },
        },
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // DPAPI allocates output; copy it and release it with LocalFree on both paths.
    unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        }
        ensure!(
            !output.pbData.is_null(),
            "Windows returned no protected key data"
        );
        let value = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(output.pbData.cast()));
        Ok(value)
    }
}
#[cfg(windows)]
fn protect(bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    dpapi(bytes, true)
}
#[cfg(windows)]
fn unprotect(bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    dpapi(bytes, false)
}
// Unix builds use a separate owner-only key file; Windows is the deployed product.
#[cfg(not(windows))]
fn protect(bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    Ok(bytes.to_vec())
}
#[cfg(not(windows))]
fn unprotect(bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    Ok(bytes.to_vec())
}

#[cfg(test)]
mod tests;
