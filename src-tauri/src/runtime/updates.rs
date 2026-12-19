//! Signed offline packages. Only sessions advertising updates_v1 enter this worker.
//! A short ordered window keeps transfers moving without queuing a whole release.
mod github;
mod install;
use crate::diagnostics::record;
use anyhow::{ensure, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use glide_core::{sha256_hex, WireMessage as Msg};
pub use install::AutoInstaller;
use semver::Version;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        mpsc::{sync_channel, RecvTimeoutError, SyncSender},
        Mutex,
    },
    time::{Duration, Instant, SystemTime},
};
use tokio::sync::mpsc::UnboundedSender;

const WINDOW: usize = 4;
const BLOCK: usize = 48 * 1024;
const MAX: usize = 128 * 1024 * 1024;
const SYSTEMS: [&str; 2] = ["macos", "windows"];
const KEY: &[u8; 32] = include_bytes!("../release.pub");
type Writer = UnboundedSender<Msg>;
fn root() -> PathBuf {
    glide_net::default_data_dir().join("updates")
}
fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap()
}

#[derive(Clone)]
struct Manifest {
    header: String,
    os: String,
    version: Version,
    size: usize,
    hash: String,
}
impl Manifest {
    fn parse(header: &str) -> Result<Self> {
        ensure!(header.len() < 384);
        let (body, sig) = header.rsplit_once(' ').ok_or(anyhow::anyhow!("header"))?;
        let fields = body.split(' ').collect::<Vec<_>>();
        ensure!(fields.len() == 5 && fields[0] == "glide-v1" && SYSTEMS.contains(&fields[1]));
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, KEY)
            .verify(body.as_bytes(), &hex::decode(sig)?)
            .map_err(|_| anyhow::anyhow!("signature"))?;
        let size = fields[3].parse()?;
        ensure!((1..=MAX).contains(&size) && fields[4].len() == 64);
        Ok(Self {
            header: header.into(),
            os: fields[1].into(),
            version: Version::parse(fields[2])?,
            size,
            hash: fields[4].into(),
        })
    }
    fn verify(&self, bytes: &[u8]) -> Result<()> {
        ensure!(bytes.len() == self.size && sha256_hex(bytes) == self.hash);
        Ok(())
    }
}

struct Package {
    info: Manifest,
    bytes: Vec<u8>,
}
impl Package {
    fn read(path: &Path, os: &str) -> Result<Self> {
        use std::io::Read;
        let mut bytes = Vec::new();
        fs::File::open(path)?
            .take((MAX + 385) as u64)
            .read_to_end(&mut bytes)?;
        let end = bytes
            .iter()
            .take(384)
            .position(|b| *b == b'\n')
            .ok_or(anyhow::anyhow!("header"))?;
        let info = Manifest::parse(std::str::from_utf8(&bytes[..end])?)?;
        ensure!(info.os == os);
        bytes.drain(..=end);
        info.verify(&bytes)?;
        Ok(Self { info, bytes })
    }
    fn save(&self, dir: &Path) -> Result<()> {
        use std::io::Write;
        self.info.verify(&self.bytes)?;
        let dest = dir.join(format!("{}.glide", self.info.os));
        let tmp = dest.with_extension("part");
        let mut f = fs::File::create(&tmp)?;
        writeln!(f, "{}", self.info.header)?;
        f.write_all(&self.bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(tmp, dest)?;
        Ok(())
    }
    fn chunk(&self, offset: u64) -> Result<Msg> {
        let start = usize::try_from(offset)?;
        ensure!(start < self.bytes.len() && start % BLOCK == 0);
        Ok(Msg::UpdateData {
            hash: self.info.hash.clone(),
            offset,
            data: STANDARD.encode(&self.bytes[start..(start + BLOCK).min(self.bytes.len())]),
        })
    }
}

struct Transfer {
    source: u64,
    package: Package,
    last: Instant,
    started: Instant,
    requested: usize,
}
impl Transfer {
    fn refill(&mut self, w: &Writer) {
        let limit = self
            .package
            .info
            .size
            .min(self.package.bytes.len() + WINDOW * BLOCK);
        while self.requested < limit {
            if w.send(Msg::UpdatePull {
                hash: self.package.info.hash.clone(),
                offset: self.requested as u64,
            })
            .is_err()
            {
                break;
            }
            self.requested += BLOCK;
        }
    }
    fn accept(&mut self, source: u64, offset: u64, data: &str) -> Result<bool> {
        let p = &mut self.package;
        ensure!(
            source == self.source && offset == p.bytes.len() as u64 && data.len() <= BLOCK * 4 / 3
        );
        let bytes = STANDARD.decode(data)?;
        ensure!(bytes.len() == BLOCK.min(p.info.size - p.bytes.len()));
        p.bytes.extend(bytes);
        self.last = Instant::now();
        Ok(p.bytes.len() == p.info.size)
    }
}

#[derive(serde::Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    macos: Option<String>,
    windows: Option<String>,
    /// Version advertised by GitHub or a peer, waiting for user approval.
    pub(crate) available: Option<String>,
    /// Downloading or transferring the accepted package.
    pub(crate) downloading: bool,
    /// Verified package ready for the explicit "restart and update" action.
    pub(crate) ready: Option<String>,
    progress: Option<usize>,
    invalid: bool,
    failed: bool,
    download_failed: bool,
    pub(crate) restarting: bool,
    waiting: bool,
}
static STATUS: Mutex<Option<Status>> = Mutex::new(None);
#[tauri::command]
pub fn glide_update_status() -> Status {
    let mut status = STATUS.lock().unwrap().clone().unwrap_or_default();
    status.restarting = install::RESTARTING.load(std::sync::atomic::Ordering::Acquire);
    status.waiting = install::WAITING.load(std::sync::atomic::Ordering::Acquire);
    status.failed = status.ready.is_some() && *install::FAILED.lock().unwrap() == status.ready;
    status
}

fn bundled_packages() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    #[cfg(target_os = "macos")]
    return Some(exe.parent()?.parent()?.join("Resources"));
    #[cfg(windows)]
    return Some(exe.parent()?.to_owned());
}

// A first installation can start distributing signed releases on its own.
// Never replace a newer release already received over the network.
fn import_bundled(resources: &Path, dir: &Path) {
    for os in SYSTEMS {
        let file = format!("{os}.glide");
        let source = resources.join(&file);
        if !source.is_file() {
            continue;
        }
        let Ok(pkg) = Package::read(&source, os) else {
            record(format!("invalid bundled package {os}"));
            continue;
        };
        if Package::read(&dir.join(&file), os)
            .is_ok_and(|local| local.info.version >= pkg.info.version)
        {
            continue;
        }
        if pkg.save(dir).is_ok() {
            record(format!("imported bundled {os} {}", pkg.info.version));
        } else {
            record(format!("cannot cache bundled {os}"));
        }
    }
}

enum Event {
    GitHubOffer(Manifest),
    GitHub(Package),
    GitHubFailed(String),
    Download(String),
    Connect(u64, Writer),
    Packet(u64, Msg),
}
pub struct Worker(SyncSender<Event>);
impl Worker {
    pub fn start() -> Self {
        let (tx, rx) = sync_channel(16);
        github::start(tx.clone());
        let worker_tx = tx.clone();
        std::thread::spawn(move || {
            let mut hub = Hub::default();
            let dir = root();
            if fs::create_dir_all(&dir).is_err() {
                record("update directory unavailable");
                return;
            }
            if let Some(resources) = bundled_packages() {
                import_bundled(&resources, &dir);
            }
            let mut next = Instant::now();

            loop {
                if Instant::now() >= next {
                    hub.scan(&dir);
                    next = Instant::now() + Duration::from_secs(8);
                }
                match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => continue,
                    Ok(Event::GitHubOffer(info)) => {
                        let os = info.os.clone();
                        let newer = hub
                            .cache
                            .get(&os)
                            .is_none_or(|cached| cached.info.version < info.version);
                        if newer && info.version > current() {
                            record(format!("update GitHub available {os} {}", info.version));
                            hub.github.insert(os, info);
                        }
                    }
                    Ok(Event::Download(version)) => {
                        let os = glide_core::default_platform();
                        if hub.downloading || !hub.incoming.is_empty() {
                            continue;
                        }
                        hub.download_failed = false;
                        if hub
                            .offer(&os)
                            .is_none_or(|m| m.version.to_string() != version)
                        {
                            record("update offer changed before acceptance");
                        } else if hub
                            .offered
                            .get(&os)
                            .is_some_and(|(_, m)| m.version.to_string() == version)
                            && hub.start_offer(&os)
                        {
                            record(format!("update accepted from peer {os} {version}"));
                        } else if let Some(info) = hub
                            .github
                            .get(&os)
                            .filter(|m| m.version.to_string() == version)
                            .cloned()
                        {
                            record(format!("update accepted from GitHub {os} {version}"));
                            hub.downloading = true;
                            let sender = worker_tx.clone();
                            std::thread::spawn(move || {
                                let event = match github::fetch_now(&info) {
                                    Ok(pkg) => Event::GitHub(pkg),
                                    Err(error) => {
                                        record(format!("update GitHub download failed: {error}"));
                                        Event::GitHubFailed(os)
                                    }
                                };
                                let _ = sender.send(event);
                            });
                        } else {
                            hub.download_failed = true;
                        }
                    }
                    Ok(Event::GitHubFailed(os)) => {
                        hub.downloading = false;
                        hub.download_failed = true;
                        record(format!(
                            "update GitHub download failed {os}; retry available"
                        ));
                    }
                    Ok(Event::GitHub(pkg)) => {
                        let os = &pkg.info.os;
                        if hub
                            .cache
                            .get(os)
                            .is_none_or(|p| p.info.version < pkg.info.version)
                        {
                            if pkg.save(&dir).is_ok() {
                                record(format!("update GitHub verified {os} {}", pkg.info.version));
                                hub.stamps.remove(os);
                                hub.scan(&dir);
                            } else {
                                hub.download_failed = true;
                                record("update GitHub cache write failed");
                            }
                        }
                        hub.downloading = false;
                    }
                    Ok(Event::Connect(id, writer)) => {
                        hub.advertise(&writer);
                        hub.peers.insert(id, writer);
                    }
                    Ok(Event::Packet(id, msg)) => {
                        if hub.packet(&dir, id, msg).is_err() {
                            record(format!("update rejected conn={id}"))
                        }
                    }
                }
                hub.status();
            }
        });
        Self(tx)
    }
    pub fn connect(&self, id: u64, writer: Writer) {
        let _ = self.0.try_send(Event::Connect(id, writer));
    }
    pub fn packet(&self, id: u64, msg: Msg) {
        let _ = self.0.try_send(Event::Packet(id, msg));
    }
    /// Starts the accepted download. No payload is fetched before this call.
    pub fn download(&self, version: String) {
        if self.0.try_send(Event::Download(version)).is_err() {
            if let Some(status) = STATUS.lock().unwrap().as_mut() {
                status.download_failed = true;
            }
        }
    }
}

#[derive(Default)]
struct Hub {
    peers: HashMap<u64, Writer>,
    cache: HashMap<String, Package>,
    incoming: HashMap<String, Transfer>,
    offered: HashMap<String, (u64, Manifest)>,
    github: HashMap<String, Manifest>,
    downloading: bool,
    download_failed: bool,
    stamps: HashMap<String, (SystemTime, u64)>,
    invalid: bool,
}
impl Hub {
    fn offer(&self, os: &str) -> Option<&Manifest> {
        let installed = current();
        let floor = self
            .cache
            .get(os)
            .map(|p| &p.info.version)
            .unwrap_or(&installed)
            .max(&installed);
        self.offered
            .get(os)
            .map(|(_, m)| m)
            .into_iter()
            .chain(self.github.get(os))
            .filter(|m| &m.version > floor)
            .max_by(|a, b| a.version.cmp(&b.version))
    }

    fn status(&self) {
        let os = glide_core::default_platform();
        let version = |os: &str| self.cache.get(os).map(|p| p.info.version.to_string());
        let cached = self.cache.get(&os).map(|p| p.info.version.clone());
        let ready = cached
            .as_ref()
            .filter(|version| **version > current())
            .map(|version| version.to_string());
        let available = self.offer(&os).map(|m| m.version.to_string());
        *STATUS.lock().unwrap() = Some(Status {
            macos: version("macos"),
            windows: version("windows"),
            available,
            downloading: self.downloading || !self.incoming.is_empty(),
            ready,
            invalid: self.invalid,
            failed: false,
            download_failed: self.download_failed,
            restarting: false,
            waiting: false,
            progress: self
                .incoming
                .values()
                .next()
                .map(|t| t.package.bytes.len() * 100 / t.package.info.size),
        });
    }
    fn advertise(&self, w: &Writer) {
        for p in self.cache.values() {
            let _ = w.send(Msg::UpdateOffer {
                header: p.info.header.clone(),
            });
        }
    }
    fn scan(&mut self, dir: &Path) {
        self.peers.retain(|_, w| !w.is_closed());
        self.offered
            .retain(|_, (id, _)| self.peers.contains_key(id));
        self.incoming.retain(|_, t| {
            let active =
                self.peers.contains_key(&t.source) && t.last.elapsed() < Duration::from_secs(15);
            if !active {
                self.download_failed = true;
                record(format!(
                    "update interrupted conn={} bytes={}/{}",
                    t.source,
                    t.package.bytes.len(),
                    t.package.info.size
                ));
            }
            active
        });
        self.invalid = false;
        for os in SYSTEMS {
            let path = dir.join(format!("{os}.glide"));
            let Ok(meta) = fs::metadata(&path) else {
                self.cache.remove(os);
                self.stamps.remove(os);
                continue;
            };
            let stamp = (
                meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                meta.len(),
            );
            if self.stamps.get(os) != Some(&stamp) {
                self.stamps.insert(os.into(), stamp);
                match Package::read(&path, os) {
                    Ok(p) => {
                        record(format!("update verified {os} {}", p.info.version));
                        self.cache.insert(os.into(), p);
                    }
                    Err(_) => {
                        record(format!("update invalid {os}"));
                        self.cache.remove(os);
                    }
                }
            }
            self.invalid |= !self.cache.contains_key(os);
        }
        for w in self.peers.values() {
            self.advertise(w);
        }
        self.status();
    }
    /// Starts a transfer only after explicit user approval. Offers alone never
    /// fetch bytes, so a newly discovered release is just a UI notification.
    fn start_offer(&mut self, os: &str) -> bool {
        let Some((source, info)) = self.offered.get(os).cloned() else {
            return false;
        };
        if self
            .cache
            .get(os)
            .is_some_and(|cached| cached.info.version >= info.version)
            || self.incoming.contains_key(os)
        {
            return false;
        }
        let Some(writer) = self.peers.get(&source).filter(|writer| !writer.is_closed()) else {
            return false;
        };
        record(format!(
            "update receiving {} {} conn={source}",
            info.os, info.version
        ));
        let mut transfer = Transfer {
            source,
            package: Package {
                info,
                bytes: Vec::new(),
            },
            last: Instant::now(),
            started: Instant::now(),
            requested: 0,
        };
        transfer.refill(writer);
        self.incoming.insert(os.to_string(), transfer);
        true
    }

    fn packet(&mut self, dir: &Path, id: u64, msg: Msg) -> Result<()> {
        let Some(w) = self.peers.get(&id).filter(|w| !w.is_closed()) else {
            return Ok(());
        };
        match msg {
            Msg::UpdateOffer { header } => {
                let info = Manifest::parse(&header)?;
                if (info.os == glide_core::default_platform() && info.version < current())
                    || self
                        .cache
                        .get(&info.os)
                        .is_some_and(|p| p.info.version >= info.version)
                    || self.incoming.contains_key(&info.os)
                {
                    return Ok(());
                }
                // A peer's signed offer is only an update notification. The
                // actual transfer starts in start_offer after user approval.
                if self.offered.get(&info.os).is_none_or(|(source, old)| {
                    old.version <= info.version
                        || self.peers.get(source).is_none_or(|w| w.is_closed())
                }) {
                    self.offered.insert(info.os.clone(), (id, info));
                }
            }
            Msg::UpdatePull { hash, offset } => {
                if let Some(p) = self.cache.values().find(|p| p.info.hash == hash) {
                    if offset == 0 || offset >= p.bytes.len().saturating_sub(BLOCK) as u64 {
                        record(format!(
                            "update sending {} {} conn={id} offset={offset} bytes={}",
                            p.info.os,
                            p.info.version,
                            p.bytes.len()
                        ));
                    }
                    let _ = w.send(p.chunk(offset)?);
                }
            }
            Msg::UpdateData { hash, offset, data } => {
                let Some(t) = self
                    .incoming
                    .values_mut()
                    .find(|t| t.package.info.hash == hash)
                else {
                    return Ok(());
                };
                if !t.accept(id, offset, &data)? {
                    t.refill(w);
                    return Ok(());
                }
                let elapsed = t.started.elapsed().as_millis();
                let os = t.package.info.os.clone();
                let p = self.incoming.remove(&os).unwrap().package;
                if self
                    .cache
                    .get(&os)
                    .is_some_and(|old| old.info.version >= p.info.version)
                {
                    return Ok(());
                }
                if let Err(error) = p.save(dir) {
                    self.download_failed = true;
                    return Err(error);
                }
                self.download_failed = false;
                record(format!(
                    "update received {os} {} bytes={} transfer_ms={elapsed}",
                    p.info.version,
                    p.bytes.len()
                ));
                self.cache.insert(os, p);
                for peer in self.peers.values() {
                    self.advertise(peer);
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn open(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let command = "/usr/bin/open";
    #[cfg(windows)]
    let command = "explorer.exe";
    std::process::Command::new(command)
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn glide_open_logs() -> Result<(), String> {
    let path = glide_net::default_data_dir().join("logs");
    fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    open(&path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc::unbounded_channel;

    #[test]
    fn only_a_newer_offer_for_this_platform_is_selectable() {
        let mut hub = Hub::default();
        let os = glide_core::default_platform();
        let mut info = Manifest {
            header: String::new(),
            os: os.clone(),
            version: current(),
            size: 1,
            hash: String::new(),
        };
        hub.offered.insert(os.clone(), (1, info.clone()));
        assert!(hub.offer(&os).is_none());
        info.version.patch += 1;
        hub.offered.insert(os.clone(), (1, info.clone()));
        info.version.patch += 1;
        hub.github.insert(os.clone(), info.clone());
        assert_eq!(hub.offer(&os).unwrap().version, info.version);
        assert!(hub.incoming.is_empty());
        hub.cache.insert(
            os.clone(),
            Package {
                info,
                bytes: vec![],
            },
        );
        assert!(hub.offer(&os).is_none());
    }

    #[test]
    fn old_permissions_do_not_enable_distribution() {
        let msg:Msg=serde_json::from_str(r#"{"type":"permissions_info","accessibility":true,"input_monitoring":true,"post_events":true}"#).unwrap();
        assert!(matches!(
            msg,
            Msg::PermissionsInfo {
                updates_v1: false,
                ..
            }
        ));
    }

    #[test]
    fn rejects_unsigned_and_misdirected_chunks() {
        assert!(Manifest::parse(&format!(
            "glide-v1 macos 99.0.0 1 {} {}",
            "a".repeat(64),
            "0".repeat(128)
        ))
        .is_err());
        let bytes = vec![42; BLOCK + 1];
        let info = Manifest {
            header: String::new(),
            os: "macos".into(),
            version: current(),
            size: bytes.len(),
            hash: sha256_hex(&bytes),
        };
        let mut t = Transfer {
            source: 1,
            package: Package {
                info,
                bytes: Vec::new(),
            },
            last: Instant::now(),
            started: Instant::now(),
            requested: 0,
        };
        let (writer, mut reader) = tokio::sync::mpsc::unbounded_channel();
        t.refill(&writer);
        t.refill(&writer);
        for expected in [0, BLOCK as u64] {
            assert!(
                matches!(reader.try_recv(), Ok(Msg::UpdatePull {offset,..}) if offset==expected)
            );
        }
        assert!(reader.try_recv().is_err());
        let chunk = STANDARD.encode(&bytes[..BLOCK]);
        assert!(t.accept(2, 0, &chunk).is_err());
        assert!(t.accept(1, 1, &chunk).is_err());
        assert!(t.accept(1, 0, "AA==").is_err());
        assert!(!t.accept(1, 0, &chunk).unwrap());
        assert!(t.accept(1, 0, &chunk).is_err());
        assert!(t.accept(1, BLOCK as u64, "AA==").unwrap());
        assert!(t.package.info.verify(&t.package.bytes).is_err());
    }

    // Exercise the real release key and archive without embedding any signing secret.
    #[test]
    #[ignore = "requires a signed release in releases/macos.glide"]
    fn signed_release_relay() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../releases");
        let dir = std::env::temp_dir().join(format!("glide-relay-{}", rand::random::<u64>()));
        fs::create_dir(&dir).unwrap();
        let mut a = Hub::default();
        let mut b = Hub::default();
        let (ab, mut inbox_b) = unbounded_channel();
        let (ba, mut inbox_a) = unbounded_channel();
        let (bc, mut inbox_c) = unbounded_channel();
        a.peers.insert(1, ab);
        b.peers.insert(1, ba);
        b.peers.insert(2, bc);
        a.scan(&src);
        let wire =
            |msg: Msg| serde_json::from_slice::<Msg>(&serde_json::to_vec(&msg).unwrap()).unwrap();
        while let Ok(msg) = inbox_b.try_recv() {
            b.packet(&dir, 1, wire(msg)).unwrap();
        }
        // The offer is visible, but no bytes move until the user accepts.
        assert!(b.incoming.is_empty());
        assert!(inbox_a.try_recv().is_err());
        assert!(b.start_offer("macos"));
        for _ in 0..6000 {
            if let Ok(msg) = inbox_b.try_recv() {
                b.packet(&dir, 1, wire(msg)).unwrap();
            } else if let Ok(msg) = inbox_a.try_recv() {
                a.packet(&src, 1, wire(msg)).unwrap();
            } else {
                break;
            }
        }
        let p = Package::read(&dir.join("macos.glide"), "macos").unwrap();
        assert_eq!(p.bytes, a.cache["macos"].bytes);
        assert!(std::iter::from_fn(|| inbox_c.try_recv().ok())
            .any(|m| matches!(m,Msg::UpdateOffer{header} if header==p.info.header)));
        assert!(Package::read(&dir.join("macos.glide"), "windows").is_err());
        assert!(Manifest::parse(&p.info.header.replace("macos", "windows")).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
