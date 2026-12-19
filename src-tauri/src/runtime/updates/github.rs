//! Public release discovery. Only the update worker writes the shared cache.
use super::*;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const RELEASES: &str = "https://github.com/TunaDev0/Glide/releases";

fn download(url: &str, limit: usize) -> Result<Vec<u8>> {
    ensure!(url.starts_with("https://github.com/"), "unexpected update url");
    let output = std::env::temp_dir().join(format!(
        "glide-update-{}-{}.part",
        std::process::id(),
        rand::random::<u64>()
    ));
    let output_arg = output.to_string_lossy().into_owned();
    #[cfg(target_os = "macos")]
    let mut command = Command::new("/usr/bin/curl");
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(
            PathBuf::from(
                std::env::var_os("SystemRoot").ok_or_else(|| anyhow::anyhow!("SystemRoot"))?,
            )
            .join("System32/curl.exe"),
        );
        cmd.creation_flags(0x08000000);
        cmd
    };
    let mut child = command
        .args([
            "-q",
            "--silent",
            "--fail",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "5",
            "--connect-timeout",
            "10",
            "--max-time",
            "180",
            "--write-out",
            "%{url_effective}",
            "--output",
            &output_arg,
            "--",
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut effective = Vec::new();
    let result = child.stdout.take().unwrap().take(2048).read_to_end(&mut effective);
    let status = child.wait()?;
    let cleanup = || {
        let _ = std::fs::remove_file(&output);
    };
    if result.is_err() || !status.success() {
        cleanup();
        anyhow::bail!("download failed");
    }
    let effective = String::from_utf8_lossy(&effective);
    let host = effective
        .trim()
        .strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("");
    if !crate::runtime::guard::download_host_allowed(host) {
        cleanup();
        anyhow::bail!("update redirect left GitHub");
    }
    let mut data = Vec::new();
    let read = std::fs::File::open(&output)
        .and_then(|file| file.take(limit as u64 + 1).read_to_end(&mut data));
    cleanup();
    read?;
    ensure!(data.len() <= limit, "download failed");
    Ok(data)
}

fn discover(
    os: &str,
    installed: &Version,
    mut get: impl FnMut(&str, usize) -> Result<Vec<u8>>,
) -> Result<Option<Manifest>> {
    ensure!(SYSTEMS.contains(&os));
    let header = get(&format!("{RELEASES}/latest/download/{os}.manifest"), 384)?;
    let info = Manifest::parse(std::str::from_utf8(&header)?.trim_end())?;
    ensure!(info.os == os, "wrong platform");
    if info.version <= *installed {
        return Ok(None);
    }
    // Discovery is intentionally metadata-only: the payload is downloaded only
    // after the user accepts the update in the UI.
    Ok(Some(info))
}

fn fetch(info: &Manifest, mut get: impl FnMut(&str, usize) -> Result<Vec<u8>>) -> Result<Package> {
    let url = format!(
        "{RELEASES}/download/v{}/{os}.glide",
        info.version,
        os = info.os
    );
    let mut bytes = get(&url, info.size + info.header.len() + 1)?;
    let prefix = format!("{}\n", info.header);
    ensure!(bytes.starts_with(prefix.as_bytes()), "release mismatch");
    bytes.drain(..prefix.len());
    info.verify(&bytes)?;
    Ok(Package {
        info: info.clone(),
        bytes,
    })
}

pub(super) fn fetch_now(info: &Manifest) -> Result<Package> {
    fetch(info, download)
}

pub(super) fn start(tx: SyncSender<Event>) {
    if cfg!(debug_assertions) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(15));
        let os = glide_core::default_platform();
        loop {
            let cached = Package::read(&root().join(format!("{os}.glide")), &os)
                .ok()
                .map(|p| p.info.version)
                .unwrap_or_else(current);
            let delay = match discover(&os, &cached.max(current()), download) {
                Ok(Some(info)) => {
                    if tx.send(Event::GitHubOffer(info)).is_err() {
                        break;
                    }
                    6 * 3600
                }
                Ok(None) => 6 * 3600,
                Err(e) => {
                    record(format!("update GitHub unavailable: {e}"));
                    1800
                }
            };
            std::thread::sleep(Duration::from_secs(delay));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unsigned_release_before_download() {
        assert!(discover("macos", &current(), |_, _| Ok(
            b"glide-v1 macos 99.0.0 1 bad bad".to_vec()
        ))
        .is_err());
    }

    #[test]
    fn discovery_does_not_download_the_payload() {
        let mut calls = Vec::new();
        let result = discover("macos", &Version::new(1, 0, 0), |url, _| {
            calls.push(url.to_string());
            Err(anyhow::anyhow!("manifest unavailable"))
        });
        assert!(result.is_err());
        assert_eq!(
            calls,
            ["https://github.com/TunaDev0/Glide/releases/latest/download/macos.manifest"]
        );
    }

    #[test]
    #[ignore = "requires local packaged releases"]
    fn signed_release_github() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../releases")
            .join(current().to_string());
        let load = |url: &str, _| {
            if url.ends_with("/latest/download/macos.manifest") {
                return Ok(fs::read(path.join("macos.manifest"))?);
            }
            assert_eq!(
                url,
                format!("{RELEASES}/download/v{}/macos.glide", current())
            );
            Ok(fs::read(path.join("macos.glide"))?)
        };
        let old = Version::new(1, 4, 4);
        let info = discover("macos", &old, load).unwrap().unwrap();
        assert_eq!(info.version, current());
        assert!(fetch(&info, load).is_ok());
        assert!(discover("macos", &current(), |url, n| {
            assert!(url.ends_with(".manifest"));
            load(url, n)
        })
        .unwrap()
        .is_none());
        assert!(fetch(&info, |url, n| {
            let mut b = load(url, n)?;
            if url.ends_with(".glide") {
                *b.last_mut().unwrap() ^= 1;
            }
            Ok(b)
        })
        .is_err());
    }
}
