//! Persistent runtime state: user settings, paired peers and the
//! shared desk layout. All positions are in screen cells with a merge stamp.

use anyhow::{Context, Result};
use glide_core::{LayoutEntry, Side};
use glide_net::identity::write_private_file;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub device_name: String,
    pub clipboard_sync: bool,
    pub launch_at_login: bool,
    /// Forward trackpad gestures (scroll, pinch, system swipes) to the peer.
    #[serde(default = "default_true")]
    pub gestures_enabled: bool,
    /// UI language preference: "system", "it" or "en".
    #[serde(default = "default_language")]
    pub language: String,
}

fn default_true() -> bool {
    true
}

fn default_language() -> String {
    "system".to_string()
}

pub fn normalize_language(value: &str) -> String {
    match value {
        "it" | "en" | "system" => value.to_string(),
        other if other.to_ascii_lowercase().starts_with("it") => "it".to_string(),
        other if other.to_ascii_lowercase().starts_with("en") => "en".to_string(),
        _ => "system".to_string(),
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            device_name: crate::snapshot::default_device_name(),
            clipboard_sync: false,
            launch_at_login: false,
            gestures_enabled: true,
            language: default_language(),
        }
    }
}

fn default_peer_platform() -> String {
    "macos".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredPeer {
    pub device_id: String,
    pub name: String,
    #[serde(default)]
    pub model: String,
    pub cert_der: Vec<u8>,
    #[serde(default = "default_peer_platform")]
    pub platform: String,
    /// Legacy two-Mac arrangement, only read when migrating to the layout map.
    #[serde(default)]
    pub side_of_peer: Option<Side>,
    pub paired_at: u64,
    #[serde(default)]
    pub last_seen_at: Option<u64>,
    /// Last known logical screen size; 0 until a peer reports it.
    #[serde(default)]
    pub screen_width: u32,
    #[serde(default)]
    pub screen_height: u32,
    /// Last known displays; empty until a 1.2+ peer reports them.
    #[serde(default)]
    pub monitors: Vec<glide_core::Monitor>,
    /// Existing pairings stay allowed. New pairings start denied until the
    /// local user accepts remote control from that computer.
    #[serde(default = "default_allow_control")]
    pub allow_control: bool,
}

fn default_allow_control() -> bool {
    true
}

impl StoredPeer {
    pub fn valid(&self) -> bool {
        glide_core::is_device_id(&self.device_id)
            && !self.cert_der.is_empty()
            && glide_core::sha256_hex(&self.cert_der) == self.device_id
            && !self.name.is_empty()
            && self.name.len() <= 64
    }

    pub fn is_windows(&self) -> bool {
        self.platform == "windows"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Store {
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub peers: Vec<StoredPeer>,
    /// Positions by device id, including this computer's own entry.
    #[serde(default)]
    pub layout: HashMap<String, LayoutEntry>,
    /// True once this computer chose its default cell on the desk.
    #[serde(default)]
    pub self_default_assigned: bool,
    /// Legacy single-peer field, migrated into `peers` on load.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    peer: Option<StoredPeer>,
}

impl Store {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("state.json");
        match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Store>(&bytes) {
                Ok(mut store) => {
                    if store.settings.device_name.trim().is_empty() {
                        store.settings.device_name = crate::snapshot::default_device_name();
                    }
                    store.settings.language = normalize_language(&store.settings.language);
                    if let Some(legacy) = store.peer.take() {
                        if !store.peers.iter().any(|p| p.device_id == legacy.device_id) {
                            store.peers.push(legacy);
                        }
                    }
                    let mut known = std::collections::HashSet::new();
                    store.peers.retain(|peer| peer.valid() && known.insert(peer.device_id.clone()));
                    store
                }
                Err(_) => Store::default(),
            },
            Err(_) => Store::default(),
        }
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self).context("serializzo le impostazioni")?;
        write_private_file(&dir.join("state.json"), &bytes)
    }

    pub fn peer(&self, device_id: &str) -> Option<&StoredPeer> {
        self.peers.iter().find(|peer| peer.device_id == device_id)
    }

    pub fn peer_mut(&mut self, device_id: &str) -> Option<&mut StoredPeer> {
        self.peers.iter_mut().find(|peer| peer.device_id == device_id)
    }

    pub fn has_peer(&self, device_id: &str) -> bool {
        self.peer(device_id).is_some()
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_state_file_loads_with_defaults() {
        // state.json written by Glide 0.3.0 / 1.0.0: no language, no screen sizes.
        let legacy = r#"{
            "settings": {"device_name": "Mac di Tuna", "clipboard_sync": true, "launch_at_login": false, "gestures_enabled": true},
            "peers": [{
                "device_id": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "name": "Studio",
                "model": "MacBookPro18,3",
                "cert_der": [1, 2, 3],
                "platform": "macos",
                "side_of_peer": "right",
                "paired_at": 1700000000000,
                "last_seen_at": 1700000001000
            }],
            "layout": {"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa": {"x": 0, "y": 0, "rev": 0}},
            "self_default_assigned": true
        }"#;
        let store: Store = serde_json::from_str(legacy).expect("legacy store");
        assert_eq!(store.settings.language, "system");
        assert!(store.settings.gestures_enabled);
        assert_eq!(store.peers.len(), 1);
        let peer = &store.peers[0];
        assert_eq!((peer.screen_width, peer.screen_height), (0, 0));
        assert!(peer.monitors.is_empty());
        assert_eq!(peer.platform, "macos");
        let reloaded: Store = serde_json::from_str(&serde_json::to_string(&store).unwrap()).unwrap();
        assert_eq!(reloaded.settings.language, "system");
    }

    #[test]
    fn keeps_all_paired_devices_after_restart() {
        let dir = std::env::temp_dir().join(format!("glide-many-{}", rand::random::<u64>()));
        let mut store = Store::default();
        for index in 1..=24 {
            let cert = vec![index as u8, 2, 3];
            let id = glide_core::sha256_hex(&cert);
            store.peers.push(serde_json::from_value(serde_json::json!({
                "device_id": id, "name": format!("PC {index}"), "cert_der": cert, "paired_at": 1
            })).unwrap());
            store.layout.insert(id, LayoutEntry::from_position(index as f64, 0.375, 4));
        }
        store.save(&dir).unwrap();
        let reloaded = Store::load(&dir);
        assert_eq!(reloaded.peers.len(), 24);
        assert_eq!(reloaded.layout, store.layout);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn drops_peers_whose_id_does_not_match_the_certificate() {
        let dir = std::env::temp_dir().join(format!("glide-pin-{}", rand::random::<u64>()));
        let mut store = Store::default();
        store.peers.push(serde_json::from_value(serde_json::json!({
            "device_id": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "name": "Studio",
            "cert_der": [1, 2, 3],
            "paired_at": 1
        })).unwrap());
        store.save(&dir).unwrap();
        let reloaded = Store::load(&dir);
        assert!(reloaded.peers.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn language_preference_is_normalized() {
        assert_eq!(normalize_language("it"), "it");
        assert_eq!(normalize_language("en"), "en");
        assert_eq!(normalize_language("it-IT"), "it");
        assert_eq!(normalize_language("fr"), "system");
    }
}
