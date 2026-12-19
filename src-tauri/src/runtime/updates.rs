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
pub struct Status {
    macos: Option<String>,
    windows: Option<String>,
    available: Option<String>,
    progress: Option<usize>,
    invalid: bool,
    failed: bool,
}
static STATUS: Mutex<Option<Status>> = Mutex::new(None);
#[tauri::command]
pub fn glide_update_status() -> Status {
    let mut status = STATUS.lock().unwrap().clone().unwrap_or_default();
    status.failed =
        status.available.is_some() && *install::FAILED.lock().unwrap() == status.available;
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
    GitHub(Package),
    Connect(u64, Writer),
    Packet(u64, Msg),
}
pub struct Worker(SyncSender<Event>);
impl Worker {
    pub fn start() -> Self {
        let (tx, rx) = sync_channel(16);
        github::start(tx.clone());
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
                    Ok(Event::GitHub(pkg)) => {
                        hub.scan(&dir);
                        let os = &pkg.info.os;
                        if pkg.info.version > current()
                            && !hub
                                .cache
                                .get(os)
                                .is_some_and(|p| p.info.version >= pkg.info.version)
                        {
                            if pkg.save(&dir).is_ok() {
                                record(format!("update GitHub verified {os} {}", pkg.info.version));
                                hub.incoming.remove(os);
                                hub.stamps.remove(os);
                                hub.scan(&dir);
                            } else {
                                record("update GitHub cache write failed");
                            }
                        }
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
}

#[derive(Default)]
struct Hub {
    peers: HashMap<u64, Writer>,
    cache: HashMap<String, Package>,
    incoming: HashMap<String, Transfer>,
    stamps: HashMap<String, (SystemTime, u64)>,
    invalid: bool,
}
impl Hub {
    fn status(&self) {
        let version = |os: &str| self.cache.get(os).map(|p| p.info.version.to_string());
        let available = self
            .cache
            .get(&glide_core::default_platform())
            .filter(|p| p.info.version > current())
            .map(|p| p.info.version.to_string());
        *STATUS.lock().unwrap() = Some(Status {
            macos: version("macos"),
            windows: version("windows"),
            available,
            invalid: self.invalid,
            failed: false,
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
        self.incoming.retain(|_, t| {
            let active =
                self.peers.contains_key(&t.source) && t.last.elapsed() < Duration::from_secs(15);
            if !active {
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
                record(format!(
                    "update receiving {} {} conn={id}",
                    info.os, info.version
                ));
                let os = info.os.clone();
                let mut t = Transfer {
                    source: id,
                    package: Package {
                        info,
                        bytes: Vec::new(),
                    },
                    last: Instant::now(),
                    started: Instant::now(),
                    requested: 0,
                };
                t.refill(w);
                self.incoming.insert(os, t);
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
                p.save(dir)?;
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
