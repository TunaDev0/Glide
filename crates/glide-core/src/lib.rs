//! Pure domain types shared by the Glide runtime, the network layer and the UI.
//! No sockets, no native calls, no Tauri types live here.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const PROTOCOL_VERSION: u16 = 3;
pub const DISCOVERY_MAGIC: &str = "glide-discover-v1";
pub const DEFAULT_DISCOVERY_PORT: u16 = 47821;
pub const MAX_CLIPBOARD_BYTES: usize = 1_048_576;
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

/// A screen edge, used both for layout directions and for crossing events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

impl Side {
    pub fn opposite(self) -> Self {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
            Side::Up => Side::Down,
            Side::Down => Side::Up,
        }
    }

    /// Native bridge encoding: 0 left, 1 right, 2 up, 3 down.
    pub fn code(self) -> i32 {
        match self {
            Side::Left => 0,
            Side::Right => 1,
            Side::Up => 2,
            Side::Down => 3,
        }
    }

    pub fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Side::Left),
            1 => Some(Side::Right),
            2 => Some(Side::Up),
            3 => Some(Side::Down),
            _ => None,
        }
    }

    pub fn is_horizontal(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }

    pub fn bit(self) -> u32 {
        1 << self.code()
    }
}

/// A device position on the shared desk, in screen cells (x right, y down).
/// `rev` is the last-writer-wins stamp used to merge layouts across the mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutEntry {
    pub x: i32,
    pub y: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fine: Option<[i32; 2]>,
    #[serde(default)]
    pub rev: u64,
}

impl LayoutEntry {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y, fine: None, rev: 0 }
    }

    // Keep integer cells for older clients. New clients use thousandths of
    // a cell, so a sync round trip always preserves the precise position.
    pub fn from_position(x: f64, y: f64, rev: u64) -> Self {
        let units = |v: f64| (v.clamp(-100000.0, 100000.0) * 1000.0).round() as i32;
        let fine = [units(x), units(y)];
        let cell = |v: i32| (v as f64 / 1000.0).round() as i32;
        let (x, y) = (cell(fine[0]), cell(fine[1]));
        Self { x, y, rev, fine: (fine != [x * 1000, y * 1000]).then_some(fine) }
    }

    pub fn units(self) -> [i32; 2] {
        self.fine.unwrap_or_else(|| [self.x, self.y].map(|v| v.clamp(-100000, 100000) * 1000))
            .map(|v| v.clamp(-100000000, 100000000))
    }

    pub fn position(self) -> [f64; 2] {
        self.units().map(|v| v as f64 / 1000.0)
    }

    pub fn offset_from(self, origin: Self) -> (i32, i32) {
        let [x, y] = self.units();
        let [ox, oy] = origin.units();
        (x - ox, y - oy)
    }
}

/// Which edge of `local` leads to a device sitting at (dx, dy) cells from it.
/// On a perfect diagonal the right side keeps the horizontal edge and the left
/// side the vertical one, so the triangle (two below, one on top) gives every
/// computer a distinct edge for each of its two neighbours.
pub fn direction_to(dx: i32, dy: i32) -> Option<Side> {
    if dx == 0 && dy == 0 {
        return None;
    }
    let ax = dx.abs();
    let ay = dy.abs();
    let horizontal = if ax == ay { dx > 0 } else { ax > ay };
    if horizontal {
        Some(if dx > 0 { Side::Right } else { Side::Left })
    } else {
        Some(if dy > 0 { Side::Down } else { Side::Up })
    }
}

/// Default desk for a new peer: right of the lower device id, left otherwise.
pub fn default_offset_for(local_id: &str, peer_id: &str) -> (i32, i32) {
    if local_id < peer_id {
        (1, 0)
    } else {
        (-1, 0)
    }
}

/// Finds a free cell next to an existing device, preferring a triangle:
/// right first, then above, below, left, and finally further out.
pub fn free_cell(occupied: &[(i32, i32)]) -> (i32, i32) {
    let candidates = [
        (1, 0),
        (0, -1),
        (0, 1),
        (-1, 0),
        (2, 0),
        (0, -2),
        (0, 2),
        (-2, 0),
        (1, -1),
        (-1, -1),
        (2, -1),
        (1, 1),
    ];
    for candidate in candidates {
        if !occupied.contains(&candidate) {
            return candidate;
        }
    }
    let used: std::collections::HashSet<_> = occupied.iter().copied().collect();
    for radius in 1.. {
        for i in -radius..=radius {
            for cell in [(i, -radius), (i, radius), (-radius, i), (radius, i)] {
                if !used.contains(&cell) { return cell; }
            }
        }
    }
    unreachable!()
}

/// The default desk for the devices that know each other: a triangle with the
/// Windows PC on top (when present), the two Macs on the bottom row, and any
/// further device on the first free cell around them.
pub fn triangle_cells(devices: &[(String, String)]) -> Vec<(String, (i32, i32))> {
    let mut sorted: Vec<(String, String)> = devices.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut occupied: Vec<(i32, i32)> = Vec::new();
    let mut out: Vec<(String, (i32, i32))> = Vec::new();
    if let Some(index) = sorted.iter().position(|(_, platform)| platform == "windows") {
        let (id, _) = sorted.remove(index);
        occupied.push((0, -1));
        out.push((id, (0, -1)));
    }
    let mut base = [(0, 0), (1, 0)].into_iter();
    for (id, _) in sorted {
        let cell = match base.next() {
            Some(cell) if !occupied.contains(&cell) => cell,
            _ => free_cell(&occupied),
        };
        occupied.push(cell);
        out.push((id, cell));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// One physical display, in the computer's own logical desktop coordinates
/// (points on macOS, pixels on Windows). Secondary monitors may have negative
/// coordinates; the primary one usually sits at (0, 0). Additive on the wire:
/// peers older than 1.2 simply send no monitor list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Monitor {
    /// Native display id: stable for the lifetime of the session.
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub pixel_width: u32,
    #[serde(default)]
    pub pixel_height: u32,
    #[serde(default)]
    pub primary: bool,
}

impl Monitor {
    pub fn primary(width: u32, height: u32) -> Self {
        Self {
            id: 0,
            x: 0,
            y: 0,
            width,
            height,
            pixel_width: width,
            pixel_height: height,
            primary: true,
        }
    }

    fn is_usable(&self) -> bool {
        self.width > 0 && self.height > 0 && self.width <= 100_000 && self.height <= 100_000
    }
}

/// At most this many displays per computer travel on the wire and in snapshots.
pub const MAX_MONITORS: usize = 16;

/// Normalizes an advertised monitor list and falls back to the legacy single
/// `width`/`height` pair when the peer sent none. Always returns at least one
/// usable monitor when any size is known, with exactly one primary.
pub fn sanitize_monitors(monitors: &[Monitor], width: u32, height: u32) -> Vec<Monitor> {
    let mut out: Vec<Monitor> = monitors
        .iter()
        .copied()
        .filter(|monitor| monitor.is_usable())
        .take(MAX_MONITORS)
        .map(|mut monitor| {
            monitor.x = monitor.x.clamp(-100_000, 100_000);
            monitor.y = monitor.y.clamp(-100_000, 100_000);
            monitor
        })
        .collect();
    if out.is_empty() && width > 0 && height > 0 && width <= 100_000 && height <= 100_000 {
        out.push(Monitor::primary(width, height));
    }
    if !out.iter().any(|monitor| monitor.primary) {
        if let Some(first) = out.first_mut() {
            first.primary = true;
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryPacket {
    pub magic: String,
    pub protocol: u16,
    pub device_id: String,
    pub name: String,
    pub tcp_port: u16,
    #[serde(default = "default_platform")]
    pub platform: String,
    /// Logical screen size; optional so older builds stay compatible.
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    /// Every attached display; empty on peers older than 1.2.
    #[serde(default)]
    pub monitors: Vec<Monitor>,
}

impl DiscoveryPacket {
    pub fn is_valid(&self) -> bool {
        self.magic == DISCOVERY_MAGIC
            && self.protocol == PROTOCOL_VERSION
            && is_device_id(&self.device_id)
            && !self.name.is_empty()
            && self.name.len() <= 64
            && self.tcp_port != 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPeer {
    pub device_id: String,
    pub name: String,
    pub platform: String,
    pub width: u32,
    pub height: u32,
    pub monitors: Vec<Monitor>,
    pub addr: std::net::SocketAddr,
}

pub fn is_device_id(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// First 12 hex characters: enough to distinguish a peer in logs and UI, never used as a secret.
pub fn short_id(device_id: &str) -> &str {
    &device_id[..device_id.len().min(12)]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerRecord {
    pub device_id: String,
    pub name: String,
    pub cert_der: Vec<u8>,
    /// Where the peer sits relative to this computer: Left or Right.
    pub side_of_peer: Side,
}

impl PeerRecord {
    pub fn validate(&self) -> bool {
        is_device_id(&self.device_id)
            && !self.cert_der.is_empty()
            && !self.name.is_empty()
            && self.name.len() <= 64
    }
}

/// Six decimal digits derived from the TLS channel binding and both device ids.
/// Both ends compute the same value for the same TLS connection.
pub fn pairing_code(
    exporter: &[u8; 32],
    first_device_id: &str,
    second_device_id: &str,
) -> String {
    let (a, b) = if first_device_id <= second_device_id {
        (first_device_id, second_device_id)
    } else {
        (second_device_id, first_device_id)
    };
    let mut hasher = Sha256::new();
    hasher.update(b"glide-pairing-code-v1");
    hasher.update(exporter);
    hasher.update(a.as_bytes());
    hasher.update(b.as_bytes());
    let digest = hasher.finalize();
    let value = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
    format!("{value:06}")
}

/// Position ratio in 0..=65535 for a coordinate inside a dimension of `dim` logical units.
pub fn ratio_from_pos(pos: i32, dim: u32) -> u16 {
    if dim <= 1 {
        return 0;
    }
    let max_pos = (dim - 1) as i64;
    let clamped = (pos as i64).clamp(0, max_pos);
    ((clamped * 65_535 + max_pos / 2) / max_pos) as u16
}

/// Inverse of `ratio_from_pos`, rounded to the nearest integer.
pub fn pos_from_ratio(ratio: u16, dim: u32) -> i32 {
    if dim <= 1 {
        return 0;
    }
    let max_pos = (dim - 1) as i64;
    ((ratio as i64 * max_pos + 32_767) / 65_535) as i32
}

/// Where the remote cursor appears on the receiver when the sender exits through its `sender_edge`.
pub fn entry_position(sender_edge: Side, ratio: u16, width: u32, height: u32) -> (i32, i32) {
    let inset_x = 4i32.min((width.saturating_sub(1)) as i32);
    let inset_y = 4i32.min((height.saturating_sub(1)) as i32);
    match sender_edge {
        Side::Right => (inset_x, pos_from_ratio(ratio, height)),
        Side::Left => ((width.saturating_sub(1)) as i32 - inset_x, pos_from_ratio(ratio, height)),
        Side::Down => (pos_from_ratio(ratio, width), inset_y),
        Side::Up => (pos_from_ratio(ratio, width), (height.saturating_sub(1)) as i32 - inset_y),
    }
}

/// The edge of the receiver that returns control to the sender.
pub fn return_edge(sender_edge: Side) -> Side {
    match sender_edge {
        Side::Right => Side::Left,
        Side::Left => Side::Right,
        Side::Up => Side::Down,
        Side::Down => Side::Up,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HelloMode {
    Pair,
    Session,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyAction {
    Down,
    Up,
    Repeat,
}

/// Every message exchanged on the application TLS stream. The length prefix lives in glide-net.
pub fn default_platform() -> String {
    if cfg!(windows) {
        "windows".to_string()
    } else {
        "macos".to_string()
    }
}

/// A device position shared across the mesh, with its merge stamp.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutDevice {
    pub device_id: String,
    pub x: i32,
    pub y: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fine: Option<[i32; 2]>,
    #[serde(default)]
    pub rev: u64,
}

/// Every message exchanged on the application TLS stream. The length prefix lives in glide-net.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WireMessage {
    Hello {
        version: u16,
        mode: HelloMode,
        device_id: String,
        name: String,
        cert_der: Vec<u8>,
        tcp_port: u16,
        #[serde(default)]
        model: String,
        /// "macos" or "windows"; used for icons and permission requirements.
        #[serde(default = "default_platform")]
        platform: String,
        /// Logical screen size in points; 0 when an older peer does not send it.
        #[serde(default)]
        width: u32,
        #[serde(default)]
        height: u32,
        /// Every attached display; empty on peers older than 1.2.
        #[serde(default)]
        monitors: Vec<Monitor>,
    },
    PairConfirm,
    PairReject,
    PairSaved,
    Ready,
    UpdateOffer { header: String },
    UpdatePull { hash: String, offset: u64 },
    UpdateData { hash: String, offset: u64, data: String },
    PermissionsInfo {
        #[serde(default)]
        updates_v1: bool,
        accessibility: bool,
        input_monitoring: bool,
        post_events: bool,
        #[serde(default)]
        width: u32,
        #[serde(default)]
        height: u32,
        /// Every attached display; empty on peers older than 1.2.
        #[serde(default)]
        monitors: Vec<Monitor>,
    },
    LayoutSync {
        entries: Vec<LayoutDevice>,
    },
    LayoutUpdate {
        device_id: String,
        x: i32,
        y: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fine: Option<[i32; 2]>,
        rev: u64,
    },
    ClipboardPref {
        enabled: bool,
    },
    SessionStart,
    SessionStarted,
    SessionDeny {
        reason: String,
        /// Stable reason key for localization; older peers only send `reason`.
        #[serde(default)]
        code: String,
    },
    SessionPause,
    SessionResume,
    SessionEnd,
    EnterRequest {
        edge: Side,
        ratio: u16,
    },
    EnterGrant,
    EnterDeny {
        reason: String,
        /// Stable reason key for localization; older peers only send `reason`.
        #[serde(default)]
        code: String,
    },
    Move {
        dx: i32,
        dy: i32,
    },
    Button {
        button: u8,
        down: bool,
    },
    Scroll {
        dx: i32,
        dy: i32,
        /// 1 for trackpad/pixel scrolling, 0 for wheel notches.
        #[serde(default)]
        continuous: bool,
        /// CGScrollPhase bits (1 began, 2 changed, 4 ended, 8 cancelled).
        #[serde(default)]
        phase: i64,
        /// Momentum phase bits, so inertia keeps running on the peer.
        #[serde(default)]
        momentum: i64,
    },
    Key {
        keycode: u16,
        action: KeyAction,
        flags: u64,
        is_modifier: bool,
    },
    /// Pinch to zoom, replayed as a real macOS gesture on the peer.
    GestureZoom {
        magnification: f64,
        phase: i64,
    },
    GestureRotate {
        rotation: f64,
        phase: i64,
    },
    /// System swipe (Mission Control, Spaces, App Exposé, Launchpad).
    GestureDock {
        motion: i64,
        progress: f64,
        phase: i64,
        exit: f64,
    },
    GestureSmartZoom,
    /// Two-finger horizontal swipe: back/forward in browsers and Finder.
    GestureSwipe {
        delta_x: f64,
    },
    Leave {
        ratio: u16,
    },
    Abort,
    Clipboard {
        text: String,
    },
    Ping {
        nonce: u64,
    },
    Pong {
        nonce: u64,
    },
}

impl WireMessage {
    pub fn is_high_priority(&self) -> bool {
        matches!(
            self,
            WireMessage::Ping { .. }
                | WireMessage::Pong { .. }
                | WireMessage::Leave { .. }
                | WireMessage::Abort
                | WireMessage::EnterRequest { .. }
                | WireMessage::EnterGrant
                | WireMessage::EnterDeny { .. }
                | WireMessage::Ready
                | WireMessage::Hello { .. }
                | WireMessage::PairConfirm
                | WireMessage::PairReject
                | WireMessage::PairSaved
                | WireMessage::SessionStart
                | WireMessage::SessionStarted
                | WireMessage::SessionDeny { .. }
                | WireMessage::SessionPause
                | WireMessage::SessionResume
                | WireMessage::SessionEnd
                | WireMessage::PermissionsInfo { .. }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_opposite() {
        assert_eq!(Side::Left.opposite(), Side::Right);
        assert_eq!(Side::Right.opposite(), Side::Left);
    }

    #[test]
    fn pairing_code_is_order_independent_and_stable() {
        let exporter = [7u8; 32];
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let one = pairing_code(&exporter, &a, &b);
        let two = pairing_code(&exporter, &b, &a);
        assert_eq!(one, two);
        assert_eq!(one.len(), 6);
        assert!(one.chars().all(|c| c.is_ascii_digit()));
        let different = pairing_code(&[8u8; 32], &a, &b);
        assert_ne!(one, different);
    }

    #[test]
    fn known_pairing_code() {
        let exporter = [0u8; 32];
        let a = "0".repeat(64);
        let b = "1".repeat(64);
        // Snapshot guards against accidental protocol changes.
        assert_eq!(pairing_code(&exporter, &a, &b), "202437");
    }

    #[test]
    fn ratio_round_trip_center_and_edges() {
        assert_eq!(ratio_from_pos(0, 1600), 0);
        assert_eq!(ratio_from_pos(1599, 1600), 65535);
        assert_eq!(pos_from_ratio(0, 1080), 0);
        assert_eq!(pos_from_ratio(65535, 1080), 1079);
        let ratio = ratio_from_pos(800, 1600);
        assert_eq!(pos_from_ratio(ratio, 1080), 540);
        assert!((pos_from_ratio(ratio_from_pos(1599, 1600), 1080) - 1079).abs() <= 1);
    }

    #[test]
    fn entry_on_left_when_sender_is_left() {
        assert_eq!(entry_position(Side::Right, 32768, 1920, 1080).0, 4);
        assert_eq!(entry_position(Side::Left, 32768, 1920, 1080).0, 1915);
        assert_eq!(return_edge(Side::Right), Side::Left);
        assert_eq!(return_edge(Side::Left), Side::Right);
    }

    #[test]
    fn default_layout_is_complementary() {
        let a = "1".repeat(64);
        let b = "2".repeat(64);
        assert_eq!(default_offset_for(&a, &b), (1, 0));
        assert_eq!(default_offset_for(&b, &a), (-1, 0));
        assert_eq!(Side::Up.opposite(), Side::Down);
        assert_eq!(Side::Down.opposite(), Side::Up);
    }

    #[test]
    fn wire_message_roundtrip() {
        let msg = WireMessage::Move { dx: -12, dy: 34 };
        let json = serde_json::to_string(&msg).unwrap();
        assert_eq!(serde_json::from_str::<WireMessage>(&json).unwrap(), msg);
    }

    #[test]
    fn gesture_and_scroll_roundtrip() {
        let dock = WireMessage::GestureDock {
            motion: 1,
            progress: -0.42,
            phase: 2,
            exit: 0.0,
        };
        let json = serde_json::to_string(&dock).unwrap();
        assert_eq!(serde_json::from_str::<WireMessage>(&json).unwrap(), dock);

        let scroll = WireMessage::Scroll {
            dx: 3,
            dy: -18,
            continuous: true,
            phase: 2,
            momentum: 0,
        };
        let json = serde_json::to_string(&scroll).unwrap();
        assert_eq!(serde_json::from_str::<WireMessage>(&json).unwrap(), scroll);

        // Messages from older builds (without the new scroll fields) still parse.
        let legacy: WireMessage =
            serde_json::from_str(r#"{"type":"scroll","dx":1,"dy":-2}"#).unwrap();
        assert_eq!(
            legacy,
            WireMessage::Scroll {
                dx: 1,
                dy: -2,
                continuous: false,
                phase: 0,
                momentum: 0,
            }
        );
    }

    #[test]
    fn directions_cover_all_four_edges() {
        assert_eq!(direction_to(1, 0), Some(Side::Right));
        assert_eq!(direction_to(-2, 0), Some(Side::Left));
        assert_eq!(direction_to(0, -1), Some(Side::Up));
        assert_eq!(direction_to(0, 3), Some(Side::Down));
        assert_eq!(direction_to(0, 0), None);
        assert_eq!(direction_to(2, -1), Some(Side::Right));
        assert_eq!(direction_to(1, -2), Some(Side::Up));
        // Diagonals: right keeps horizontal, left keeps vertical.
        assert_eq!(direction_to(1, 1), Some(Side::Right));
        assert_eq!(direction_to(-1, -1), Some(Side::Up));
    }

    #[test]
    fn triangle_gives_each_pc_both_edges() {
        // Windows on top, two Macs on the bottom row.
        let cells = triangle_cells(&[
            ("a".into(), "macos".into()),
            ("b".into(), "macos".into()),
            ("c".into(), "windows".into()),
        ]);
        let at = |id: &str| cells.iter().find(|(d, _)| d == id).unwrap().1;
        assert_eq!(at("c"), (0, -1));
        assert_eq!(at("a"), (0, 0));
        assert_eq!(at("b"), (1, 0));
        for (from, _) in &cells {
            let mut sides: Vec<Side> = cells
                .iter()
                .filter(|(to, _)| to != from)
                .map(|(to, _)| {
                    let (dx, dy) = (at(to).0 - at(from).0, at(to).1 - at(from).1);
                    direction_to(dx, dy).unwrap()
                })
                .collect();
            sides.sort_by_key(|s| s.code());
            sides.dedup();
            assert_eq!(sides.len(), 2, "edges collide for {from}");
        }
        // Without Windows: first Mac bottom-left, second bottom-right, third on top.
        let macs = triangle_cells(&[
            ("a".into(), "macos".into()),
            ("b".into(), "macos".into()),
            ("c".into(), "macos".into()),
        ]);
        let get = |id: &str| macs.iter().find(|(d, _)| d == id).unwrap().1;
        assert_eq!(get("a"), (0, 0));
        assert_eq!(get("b"), (1, 0));
        assert_eq!(get("c"), (0, -1));
    }

    #[test]
    fn default_desk_is_a_triangle() {
        // Second device goes right, third one above.
        assert_eq!(free_cell(&[]), (1, 0));
        assert_eq!(free_cell(&[(1, 0)]), (0, -1));
        assert_eq!(free_cell(&[(1, 0), (0, -1)]), (0, 1));
        assert_eq!(free_cell(&[(1, 0), (0, -1), (0, 1)]), (-1, 0));
    }

    #[test]
    fn vertical_entry_and_return_edges() {
        assert_eq!(entry_position(Side::Up, 32_768, 1920, 1080).1, 1075);
        assert_eq!(entry_position(Side::Down, 32_768, 1920, 1080).1, 4);
        assert_eq!(return_edge(Side::Up), Side::Down);
        assert_eq!(return_edge(Side::Down), Side::Up);
        assert_eq!(return_edge(Side::Left), Side::Right);
    }

    #[test]
    fn discovery_packet_validation() {
        let p = DiscoveryPacket {
            magic: DISCOVERY_MAGIC.into(),
            protocol: PROTOCOL_VERSION,
            device_id: "a".repeat(64),
            name: "Mac di Tuna".into(),
            tcp_port: 51234,
            platform: "macos".into(),
            width: 1728,
            height: 1117,
            monitors: Vec::new(),
        };
        assert!(p.is_valid());
        assert!(!DiscoveryPacket { tcp_port: 0, ..p.clone() }.is_valid());
        assert!(!DiscoveryPacket { name: "x".repeat(65), ..p }.is_valid());
    }

    #[test]
    fn legacy_messages_still_parse_without_new_fields() {
        // Discovery packet from an older build: no screen size.
        let legacy_packet: DiscoveryPacket = serde_json::from_str(&format!(
            r#"{{"magic":"{}","protocol":{},"device_id":"{}","name":"Old Mac","tcp_port":5000,"platform":"macos"}}"#,
            DISCOVERY_MAGIC,
            PROTOCOL_VERSION,
            "a".repeat(64)
        ))
        .unwrap();
        assert!(legacy_packet.is_valid());
        assert_eq!((legacy_packet.width, legacy_packet.height), (0, 0));

        // Hello without width/height and denials without a localization code.
        let hello: WireMessage = serde_json::from_str(&format!(
            r#"{{"type":"hello","version":{},"mode":"Session","device_id":"{}","name":"Old Mac","cert_der":[1,2,3],"tcp_port":5000,"model":"Mac14,2","platform":"macos"}}"#,
            PROTOCOL_VERSION,
            "b".repeat(64)
        ))
        .unwrap();
        match hello {
            WireMessage::Hello { width, height, platform, .. } => {
                assert_eq!((width, height), (0, 0));
                assert_eq!(platform, "macos");
            }
            other => panic!("unexpected message: {other:?}"),
        }
        let deny: WireMessage = serde_json::from_str(
            r#"{"type":"session_deny","reason":"Un altro computer sta già controllando."}"#,
        )
        .unwrap();
        assert_eq!(
            deny,
            WireMessage::SessionDeny {
                reason: "Un altro computer sta già controllando.".into(),
                code: String::new(),
            }
        );
        let enter_deny: WireMessage = serde_json::from_str(
            r#"{"type":"enter_deny","reason":"Autorizzazioni mancanti."}"#,
        )
        .unwrap();
        assert_eq!(
            enter_deny,
            WireMessage::EnterDeny {
                reason: "Autorizzazioni mancanti.".into(),
                code: String::new(),
            }
        );
    }

    #[test]
    fn new_fields_roundtrip_and_stay_additive() {
        let msg = WireMessage::Hello {
            version: PROTOCOL_VERSION,
            mode: HelloMode::Session,
            device_id: "c".repeat(64),
            name: "Nuovo Mac".into(),
            cert_der: vec![7],
            tcp_port: 6000,
            model: "Mac14,2".into(),
            platform: "macos".into(),
            width: 1512,
            height: 982,
            monitors: vec![Monitor {
                id: 7,
                x: -1920,
                y: 0,
                width: 1920,
                height: 1080,
                pixel_width: 1920,
                pixel_height: 1080,
                primary: false,
            }],
        };
        let json = serde_json::to_string(&msg).unwrap();
        assert!(json.contains(r#""width":1512"#));
        assert!(json.contains(r#""monitors""#));
        assert_eq!(serde_json::from_str::<WireMessage>(&json).unwrap(), msg);
    }

    #[test]
    fn monitor_list_is_sanitized_with_legacy_fallback() {
        // Legacy peer: no list, only the primary size.
        let fallback = sanitize_monitors(&[], 1728, 1117);
        assert_eq!(fallback.len(), 1);
        assert!(fallback[0].primary);
        assert_eq!((fallback[0].width, fallback[0].height), (1728, 1117));
        assert_eq!((fallback[0].x, fallback[0].y), (0, 0));
        assert!(sanitize_monitors(&[], 0, 0).is_empty());

        // Two displays keep their relative placement, negative origins included.
        let two = sanitize_monitors(
            &[
                Monitor {
                    id: 1,
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                    pixel_width: 1920,
                    pixel_height: 1080,
                    primary: true,
                },
                Monitor {
                    id: 2,
                    x: 1920,
                    y: -200,
                    width: 2560,
                    height: 1440,
                    pixel_width: 2560,
                    pixel_height: 1440,
                    primary: false,
                },
            ],
            1920,
            1080,
        );
        assert_eq!(two.len(), 2);
        assert_eq!(two[1].x, 1920);
        assert_eq!(two[1].y, -200);
        assert_eq!(two.iter().filter(|m| m.primary).count(), 1);

        // Garbage sizes are dropped, and a missing primary flag is repaired.
        let repaired = sanitize_monitors(
            &[
                Monitor {
                    id: 9,
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 1080,
                    pixel_width: 0,
                    pixel_height: 0,
                    primary: false,
                },
                Monitor {
                    id: 3,
                    x: 0,
                    y: 0,
                    width: 1440,
                    height: 900,
                    pixel_width: 2880,
                    pixel_height: 1800,
                    primary: false,
                },
            ],
            0,
            0,
        );
        assert_eq!(repaired.len(), 1);
        assert!(repaired[0].primary);
        assert_eq!(repaired[0].id, 3);
    }

    #[test]
    fn legacy_hello_and_permissions_have_no_monitors() {
        let permissions: WireMessage = serde_json::from_str(
            r#"{"type":"permissions_info","updates_v1":true,"accessibility":true,"input_monitoring":true,"post_events":true,"width":1920,"height":1080}"#,
        )
        .unwrap();
        match permissions {
            WireMessage::PermissionsInfo { monitors, width, height, .. } => {
                assert!(monitors.is_empty());
                assert_eq!(sanitize_monitors(&monitors, width, height).len(), 1);
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }
}

#[cfg(test)]
mod fine_layout_tests {
    use super::*;

    #[test]
    fn old_layout_and_precise_layout_round_trip() {
        let old: LayoutEntry = serde_json::from_str(r#"{"x":1,"y":-1,"rev":10}"#).unwrap();
        assert_eq!(old.position(), [1.0, -1.0]);
        let entry = LayoutEntry::from_position(0.625, -0.375, 11);
        assert_eq!(entry.position(), [0.625, -0.375]);
        let saved = serde_json::to_string(&entry).unwrap();
        assert_eq!(serde_json::from_str::<LayoutEntry>(&saved).unwrap(), entry);
        let wire = WireMessage::LayoutUpdate {
            device_id: "peer".into(), x: entry.x, y: entry.y, fine: entry.fine, rev: entry.rev,
        };
        let json = serde_json::to_value(&wire).unwrap();
        assert_eq!(json["x"], 1);
        assert_eq!(json["y"], 0);
        assert_eq!(serde_json::from_value::<WireMessage>(json).unwrap(), wire);
        let legacy = r#"{"type":"layout_update","device_id":"peer","x":1,"y":0,"rev":12}"#;
        assert!(matches!(serde_json::from_str::<WireMessage>(legacy).unwrap(),
            WireMessage::LayoutUpdate { fine: None, .. }));
    }

    #[test]
    fn fractions_choose_edge_even_inside_same_legacy_cell() {
        let a = LayoutEntry::from_position(-0.3, 0.4, 1);
        let b = LayoutEntry::from_position(0.1, 0.25, 1);
        let (dx, dy) = b.offset_from(a);
        assert_eq!(direction_to(dx, dy), Some(Side::Right));
        assert_eq!(LayoutEntry::from_position(9.0, -20.0, 1).position(), [9.0, -20.0]);
    }
}
