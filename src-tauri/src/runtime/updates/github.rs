//! Public release discovery. Only the update worker writes the shared cache.
use super::*;
use anyhow::Context;
use std::io::Read;
#[cfg(windows)]
use std::path::PathBuf;
use std::process::{Command, Stdio};

const RELEASES: &str = "https://github.com/TunaDev0/Glide/releases";

fn download(url: &str, limit: usize) -> Result<Vec<u8>> {
    download_with(url, limit, download_once)
}

fn download_with(
    url: &str,
    limit: usize,
    mut request: impl FnMut(&tauri::Url, usize, Duration) -> Result<(u16, String, Vec<u8>)>,
) -> Result<Vec<u8>> {
    let mut url = tauri::Url::parse(url)?;
    let deadline = std::time::Instant::now() + Duration::from_secs(180);
    for _ in 0..=5 {
        ensure!(
            url.scheme() == "https"
                && url.username().is_empty()
                && url.password().is_none()
                && url.port().is_none()
                && url.host_str().is_some_and(crate::runtime::guard::download_host_allowed),
            "unexpected update URL"
        );
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        ensure!(!remaining.is_zero(), "update download timed out");
        let (status, redirect, body) = request(&url, limit, remaining)?;
        if status == 200 {
            return Ok(body);
        }
        ensure!(
            matches!(status, 301 | 302 | 303 | 307 | 308) && !redirect.is_empty(),
            "unexpected update status or missing redirect"
        );
        url = url.join(&redirect)?;
    }
    anyhow::bail!("too many update redirects")
}

fn download_once(
    url: &tauri::Url,
    limit: usize,
    remaining: Duration,
) -> Result<(u16, String, Vec<u8>)> {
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
            "--proto",
            "=https",
            "--connect-timeout",
            "10",
            "--max-time",
            &format!("{:.3}", remaining.as_secs_f64().max(0.001)),
            "--write-out",
            "%{stderr}%{http_code}\n%{redirect_url}",
            "--",
            url.as_str(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stderr = child.stderr.take().unwrap();
    let metadata = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.take(16_385).read_to_end(&mut bytes)?;
        Ok::<_, std::io::Error>(bytes)
    });
    let mut body = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(limit as u64 + 1)
        .read_to_end(&mut body);
    if read.is_err() || body.len() > limit {
        let _ = child.kill();
    }
    let status = child.wait();
    let metadata = metadata.join().map_err(|_| anyhow::anyhow!("curl metadata reader failed"))??;
    read?;
    ensure!(status?.success() && body.len() <= limit, "download failed");
    ensure!(metadata.len() <= 16_384, "unexpected update metadata");
    let metadata = std::str::from_utf8(&metadata)?;
    let (code, redirect) = metadata.split_once('\n').context("missing update status")?;
    Ok((code.parse()?, redirect.to_owned(), body))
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
    fn validates_each_redirect_before_making_the_request() {
        let mut hosts = Vec::new();
        let result = download_with(RELEASES, 384, |url, limit, _| {
            assert_eq!(limit, 384);
            hosts.push(url.host_str().unwrap().to_owned());
            let next = if hosts.len() == 1 {
                "https://release-assets.githubusercontent.com/package"
            } else {
                "https://example.com/package"
            };
            Ok((302, next.into(), Vec::new()))
        });
        assert!(result.is_err());
        assert_eq!(hosts, ["github.com", "release-assets.githubusercontent.com"]);
    }

    #[test]
    fn accepted_redirect_returns_only_the_final_response() {
        let result = download_with(RELEASES, 384, |url, _, _| {
            if url.path().ends_with("/download") {
                Ok((200, String::new(), b"manifest".to_vec()))
            } else {
                Ok((302, "releases/download".into(), b"redirect".to_vec()))
            }
        });
        assert_eq!(result.unwrap(), b"manifest");
    }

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
