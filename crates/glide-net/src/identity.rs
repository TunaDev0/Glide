//! Persistent per-installation identity. The private key never leaves the data directory.
//! MVP tradeoff: private key file is 0600; moving it to Keychain is tracked as hardening.

use anyhow::{anyhow, bail, Context, Result};
use glide_core::{sha256_hex, is_device_id};
use rcgen::{generate_simple_self_signed, CertifiedKey};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Identity {
    pub device_id: String,
    pub cert_der: Vec<u8>,
    pub key_der: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct StoredIdentity {
    cert_der: Vec<u8>,
    key_der: Vec<u8>,
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(path) = std::env::var("GLIDE_DATA_DIR") {
        return PathBuf::from(path);
    }
    directories::ProjectDirs::from("com", "Glide", "Glide")
        .map(|dirs| dirs.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".glide-data"))
}

pub fn ensure_private_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("creo la cartella dati {}", dir.display()))?;
    restrict_private_path(dir, true)?;
    Ok(())
}

fn restrict_private_path(path: &Path, directory: bool) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if directory { 0o700 } else { 0o600 };
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
            .with_context(|| format!("permessi privati per {}", path.display()))?;
    }
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").unwrap_or_default();
        if user.is_empty() {
            bail!("USERNAME non disponibile per proteggere {}", path.display());
        }
        let user_grant = if directory {
            format!("{user}:(OI)(CI)F")
        } else {
            format!("{user}:F")
        };
        let system_grant = if directory {
            "SYSTEM:(OI)(CI)F"
        } else {
            "SYSTEM:F"
        };
        use std::os::windows::process::CommandExt;
        let status = std::process::Command::new("icacls")
            .arg(path)
            .args(["/inheritance:r", "/grant:r", &user_grant, "/grant:r", system_grant])
            .creation_flags(0x08000000)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .with_context(|| format!("icacls {}", path.display()))?;
        if !status.success() {
            bail!("icacls non ha protetto {}", path.display());
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (path, directory);
    }
    Ok(())
}

pub fn write_private_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or_else(|| anyhow!("percorso senza cartella"))?;
    ensure_private_dir(parent)?;
    let tmp = parent.join(format!(".glide-{:016x}.tmp", rand::random::<u64>()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    let result = (|| {
        restrict_private_path(&tmp, false)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

impl Identity {
    pub fn load_or_create(dir: &Path) -> Result<Self> {
        ensure_private_dir(dir)?;
        let path = dir.join("identity.json");
        if path.exists() {
            restrict_private_path(&path, false)?;
            let bytes = fs::read(&path).with_context(|| format!("leggo {}", path.display()))?;
            let stored: StoredIdentity = serde_json::from_slice(&bytes)
                .context("identità locale corrotta: non genero una nuova identità automaticamente")?;
            let device_id = sha256_hex(&stored.cert_der);
            if !is_device_id(&device_id) || stored.key_der.is_empty() {
                bail!("identità locale non valida");
            }
            return Ok(Self {
                device_id,
                cert_der: stored.cert_der,
                key_der: stored.key_der,
            });
        }

        let CertifiedKey { cert, signing_key } =
            generate_simple_self_signed(vec!["glide.local".to_string()])
                .map_err(|e| anyhow!("genero certificato locale: {e}"))?;
        let cert_der = cert.der().to_vec();
        let key_der = signing_key.serialize_der();
        let device_id = sha256_hex(&cert_der);
        let stored = StoredIdentity {
            cert_der: cert_der.clone(),
            key_der: key_der.clone(),
        };
        write_private_file(&path, &serde_json::to_vec(&stored)?)?;
        Ok(Self {
            device_id,
            cert_der,
            key_der,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_stable_identity_on_reload() {
        let dir = std::env::temp_dir().join(format!(
            "glide-identity-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first = Identity::load_or_create(&dir).unwrap();
        let second = Identity::load_or_create(&dir).unwrap();
        assert_eq!(first.device_id, second.device_id);
        assert_eq!(first.cert_der, second.cert_der);
        assert_eq!(first.key_der, second.key_der);
        assert_eq!(sha256_hex(&first.cert_der), first.device_id);
        let _ = fs::remove_dir_all(dir);
    }
}
