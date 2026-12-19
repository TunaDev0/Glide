//! Clipboard polling and writes. All NSPasteboard access happens on the macOS
//! main thread because AppKit/WebKit also use the general pasteboard there.

use super::Event;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::AppHandle;
use tokio::sync::mpsc::UnboundedSender;

const POLL_INTERVAL: Duration = Duration::from_millis(250);
pub const MAX_CLIPBOARD_BYTES: usize = 256 * 1024;

#[derive(Default)]
pub struct ClipboardShared {
    last_count: i64,
    last_hash: u64,
}

pub type Shared = Arc<Mutex<ClipboardShared>>;

pub fn hash_text(text: &str) -> u64 {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(text.as_bytes());
    u64::from_be_bytes([
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
    ])
}

pub fn spawn(app: AppHandle, events: UnboundedSender<Event>) -> Shared {
    let initial = crate::platform::clipboard_change_count();
    let shared: Shared = Arc::new(Mutex::new(ClipboardShared {
        last_count: initial,
        last_hash: 0,
    }));
    let poll_shared = shared.clone();
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(POLL_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let shared = poll_shared.clone();
            let events = events.clone();
            let _ = app.run_on_main_thread(move || {
                let count = crate::platform::clipboard_change_count();
                {
                    let Ok(state) = shared.lock() else { return };
                    if count == state.last_count {
                        return;
                    }
                }
                let Some(text) = crate::platform::clipboard_read_text() else {
                    if let Ok(mut state) = shared.lock() {
                        state.last_count = count;
                    }
                    return;
                };
                if text.is_empty() || text.len() > MAX_CLIPBOARD_BYTES {
                    if let Ok(mut state) = shared.lock() {
                        state.last_count = count;
                    }
                    return;
                }
                let hash = hash_text(&text);
                {
                    let Ok(mut state) = shared.lock() else { return };
                    state.last_count = count;
                    if state.last_hash == hash {
                        return;
                    }
                    state.last_hash = hash;
                }
                let _ = events.send(Event::ClipboardLocal { text, hash });
            });
        }
    });
    shared
}

/// Writes a remote clipboard on the main thread and records its token so the
/// poller does not echo it back to the peer.
pub fn write_remote(app: &AppHandle, shared: &Shared, text: String) {
    let app = app.clone();
    let shared = shared.clone();
    let _ = app.run_on_main_thread(move || {
        if !crate::platform::clipboard_write_text(&text) {
            return;
        }
        let count = crate::platform::clipboard_change_count();
        let hash = hash_text(&text);
        if let Ok(mut state) = shared.lock() {
            state.last_count = count;
            state.last_hash = hash;
        }
    });
}
