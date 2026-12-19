use std::{
    fs,
    io::Write,
    path::Path,
    sync::{
        mpsc::{sync_channel, SyncSender},
        OnceLock,
    },
};

static LOG: OnceLock<SyncSender<String>> = OnceLock::new();
const LIMIT: u64 = 1024 * 1024;

pub fn start(dir: &Path) {
    let dir = dir.join("logs");
    let (tx, rx) = sync_channel::<String>(256);
    if LOG.set(tx).is_err() {
        return;
    }
    std::thread::spawn(move || {
        for line in rx {
            let _ = append(&dir, &line);
        }
    });
    record(format!(
        "start os={} version={}",
        std::env::consts::OS,
        env!("CARGO_PKG_VERSION")
    ));
}

pub fn record(message: impl AsRef<str>) {
    if let Some(tx) = LOG.get() {
        let _ = tx.try_send(format!("{} {}", crate::runtime::now_ms(), message.as_ref()));
    }
}

fn append(dir: &Path, line: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join("glide.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() >= LIMIT) {
        let old = dir.join("previous.log");
        let _ = fs::remove_file(&old);
        fs::rename(&path, old)?;
    }
    writeln!(
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?,
        "{line}"
    )
}

#[test]
fn rotates() {
    let dir = std::env::temp_dir().join(format!("glide-log-{}", rand::random::<u64>()));
    append(&dir, &"a".repeat(LIMIT as usize)).unwrap();
    append(&dir, "next").unwrap();
    assert_eq!(fs::read_to_string(dir.join("glide.log")).unwrap(), "next\n");
    assert!(dir.join("previous.log").exists());
    fs::remove_dir_all(dir).unwrap();
}
