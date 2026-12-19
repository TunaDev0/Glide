//! The network worker only caches signed files. The actor owns the decision
//! to replace the application, including the final idle check after staging.
use super::{current, glide_update_status, record, root, Package, Version};
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

const QUIET: Duration = Duration::from_secs(5);
const RETRY: Duration = Duration::from_secs(300);
pub(super) static FAILED: Mutex<Option<String>> = Mutex::new(None);

#[derive(Default)]
pub struct AutoInstaller {
    idle_since: Option<Instant>,
    waiting: Option<&'static str>,
    staging: Option<tokio::task::JoinHandle<Result<Prepared>>>,
    retry: Option<(String, Instant)>,
}

impl AutoInstaller {
    fn eligible(&mut self, idle: bool, now: Instant, version: &str) -> bool {
        if !idle {
            self.idle_since = None;
            return false;
        }
        if self
            .retry
            .as_ref()
            .is_some_and(|(v, t)| v == version && now < *t)
        {
            return false;
        }
        now.duration_since(*self.idle_since.get_or_insert(now)) >= QUIET
    }

    pub async fn tick(&mut self, blocked: Option<&'static str>) -> bool {
        if cfg!(debug_assertions) {
            return false;
        }
        let status = glide_update_status();
        let Some(version) = status.available else {
            self.idle_since = None;
            return false;
        };
        let reason = blocked.or(status.progress.map(|_| "transfer"));
        if reason != self.waiting {
            record(format!(
                "update {version} waiting for {}",
                reason.unwrap_or("idle grace period")
            ));
            self.waiting = reason;
        }
        if !self.eligible(reason.is_none(), Instant::now(), &version) {
            return false;
        }
        match self.staging.as_ref() {
            None => {
                record(format!("update staging {version}"));
                self.staging = Some(tokio::task::spawn_blocking(move || prepare(&version)));
                return false;
            }
            Some(job) if !job.is_finished() => return false,
            _ => {}
        }
        let result = self
            .staging
            .take()
            .unwrap()
            .await
            .context("staging task")
            .and_then(|r| r)
            .and_then(|prepared| {
                if prepared.version.to_string() != version {
                    return Ok(false);
                }
                prepared.commit()?;
                Ok(true)
            });
        match result {
            Ok(true) => {
                record(format!("update installed or handed to installer {version}"));
                true
            }
            Ok(false) => false,
            Err(error) => {
                record(format!("update failed {version}: {error:#}"));
                *FAILED.lock().unwrap() = Some(version.clone());
                self.retry = Some((version, Instant::now() + RETRY));
                false
            }
        }
    }
}

fn prepare(version: &str) -> Result<Prepared> {
    let os = glide_core::default_platform();
    let dir = root();
    let pkg = Package::read(&dir.join(format!("{os}.glide")), &os)?;
    ensure!(
        pkg.info.version > current() && pkg.info.version.to_string() == version,
        "stale release"
    );
    let exe = std::env::current_exe()?.canonicalize()?;
    #[cfg(target_os = "macos")]
    {
        let target = exe.ancestors().nth(3).context("not an app bundle")?;
        ensure!(
            exe == target.join("Contents/MacOS/glide")
                && target.extension().is_some_and(|s| s == "app"),
            "unexpected bundle path"
        );
        check_bundle(target, &current())?;
        stage_mac(&dir, target, &pkg)
    }
    #[cfg(windows)]
    {
        ensure!(pkg.bytes.starts_with(b"MZ"), "expected a Windows installer");
        let installer = dir.join("Glide-setup.exe");
        let tmp = dir.join(format!("setup-{:016x}.tmp", rand::random::<u64>()));
        std::io::Write::write_all(&mut fs::File::create_new(&tmp)?, &pkg.bytes)?;
        fs::rename(tmp, &installer)?;
        Ok(Prepared {
            version: pkg.info.version,
            installer,
            hash: pkg.info.hash,
            exe,
        })
    }
}

#[cfg(windows)]
struct Prepared {
    version: Version,
    installer: PathBuf,
    hash: String,
    exe: PathBuf,
}
#[cfg(windows)]
impl Prepared {
    fn commit(self) -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        // Hold the verified installer open without write or delete sharing
        // until Windows has created the child process.
        let mut file = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&self.installer)?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut bytes)?;
        ensure!(
            glide_core::sha256_hex(&bytes) == self.hash,
            "installer changed"
        );
        let parent = self
            .exe
            .parent()
            .context("missing installation directory")?;
        std::process::Command::new(&self.installer)
            .current_dir(parent)
            .args(["/S", "/UPDATE", "/R"])
            .spawn()
            .context("launch NSIS")?;
        Ok(())
    }
}

#[cfg(target_os = "macos")]
struct Staging(PathBuf);
#[cfg(target_os = "macos")]
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[cfg(target_os = "macos")]
struct Prepared {
    version: Version,
    stage: Staging,
    target: PathBuf,
    original: Version,
}

#[cfg(target_os = "macos")]
fn check_bundle(bundle: &Path, version: &Version) -> Result<()> {
    use std::process::Command;
    let plist = bundle.join("Contents/Info.plist");
    let expected = version.to_string();
    for (field, value) in [
        ("CFBundleIdentifier", "app.glide.mac"),
        ("CFBundleExecutable", "glide"),
        ("CFBundleShortVersionString", expected.as_str()),
    ] {
        let out = Command::new("/usr/bin/plutil")
            .args(["-extract", field, "raw"])
            .arg(&plist)
            .output()?;
        ensure!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == value,
            "unexpected {field}"
        );
    }
    ensure!(
        bundle.join("Contents/MacOS/glide").is_file(),
        "missing executable"
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn stage_mac(dir: &Path, target: &Path, pkg: &Package) -> Result<Prepared> {
    use std::{os::unix::fs::DirBuilderExt, process::Command};
    let temp = dir.join(format!(".stage-{:016x}", rand::random::<u64>()));
    fs::DirBuilder::new().mode(0o700).create(&temp)?;
    let stage = Staging(temp);
    let archive = stage.0.join("release.zip");
    fs::write(&archive, &pkg.bytes)?;
    ensure!(
        Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(&archive)
            .arg(&stage.0)
            .status()?
            .success(),
        "extract archive"
    );
    let new_app = stage.0.join("Glide.app");
    check_bundle(&new_app, &pkg.info.version)?;
    ensure!(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&new_app)
            .status()?
            .success(),
        "invalid app signature"
    );
    let original = current();
    Ok(Prepared {
        version: pkg.info.version.clone(),
        stage,
        target: target.into(),
        original,
    })
}

#[cfg(target_os = "macos")]
impl Prepared {
    fn commit(self) -> Result<()> {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};
        check_bundle(&self.target, &self.original)?;
        let staged = self.stage.0.join("Glide.app");
        let old = CString::new(self.target.as_os_str().as_bytes())?;
        let new = CString::new(staged.as_os_str().as_bytes())?;
        // Never unlink the installed app first. A read-only disk, missing
        // permission or a different volume leaves the running copy intact.
        if unsafe { libc::renamex_np(old.as_ptr(), new.as_ptr(), libc::RENAME_SWAP) } != 0 {
            return Err(std::io::Error::last_os_error()).context("swap Glide.app");
        }
        let backup = self.stage.0.parent().unwrap().join("previous.bundle");
        if backup.exists() {
            let _ = fs::remove_dir_all(&backup);
        }
        if fs::rename(&staged, &backup).is_err() {
            record("update: previous app retained in staging directory");
            std::mem::forget(self.stage);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn activity_restarts_the_quiet_period() {
        let mut state = AutoInstaller::default();
        let t = Instant::now();
        assert!(!state.eligible(true, t, "2.0.0"));
        assert!(!state.eligible(false, t + QUIET, "2.0.0"));
        assert!(!state.eligible(true, t + QUIET, "2.0.0"));
        assert!(state.eligible(true, t + QUIET + QUIET, "2.0.0"));
        state.retry = Some(("2.0.0".into(), t + RETRY));
        assert!(!state.eligible(true, t + QUIET + QUIET, "2.0.0"));
        assert!(state.eligible(true, t + QUIET + QUIET, "2.1.0"));
    }
}

#[cfg(all(test, target_os = "macos"))]
#[test]
#[ignore = "requires local packaged releases"]
fn signed_release_install() {
    let releases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../releases");
    let temp = std::env::temp_dir().join(format!("glide-install-{:016x}", rand::random::<u64>()));
    let cache = temp.join("updates");
    fs::create_dir_all(&cache).unwrap();
    super::import_bundled(
        &releases
            .join(current().to_string())
            .join("Glide.app/Contents/Resources"),
        &cache,
    );
    let pkg = Package::read(&cache.join("macos.glide"), "macos").unwrap();
    assert_eq!(pkg.info.version, current());
    let target = temp.join("Glide.app");
    assert!(std::process::Command::new("/usr/bin/ditto")
        .arg(releases.join("1.3.0/Glide.app"))
        .arg(&target)
        .status()
        .unwrap()
        .success());
    let old = Version::parse("1.3.0").unwrap();
    assert!(stage_mac(&cache, &target, &pkg).unwrap().commit().is_err());
    check_bundle(&target, &old).unwrap();
    let mut ready = stage_mac(&cache, &target, &pkg).unwrap();
    ready.original = old.clone();
    ready.commit().unwrap();
    check_bundle(&target, &current()).unwrap();
    check_bundle(&cache.join("previous.bundle"), &old).unwrap();
    fs::remove_dir_all(temp).unwrap();
}
