//! Single Tokio actor: owns discovery, every TLS connection,
//! the shared desk layout and the control state machine.

pub mod clipboard;
pub mod connection;
pub mod guard;
pub mod input;
pub mod net;
pub mod updates;

use crate::diagnostics::record;
use crate::settings::{Store, StoredPeer};
use crate::snapshot::*;
use glide_core::{
    direction_to, free_cell, sanitize_monitors, triangle_cells, DiscoveredPeer, HelloMode,
    LayoutDevice, LayoutEntry, Monitor, Side, WireMessage,
};
use glide_net::discovery::DiscoveryConfig;
use glide_net::identity::Identity;
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;

pub const PAIRING_TTL_MS: u64 = 120_000;
pub const MAX_RECONNECT_ATTEMPTS: u32 = 40;
pub const RECONNECT_DELAY: Duration = Duration::from_millis(2500);

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug)]
pub enum Command {
    StartSearch,
    StopSearch,
    PairWith { device_id: String },
    RespondPairing { invite_id: String, decision: String },
    CancelPairing,
    RefreshPermissions,
    CancelPermissions,
    SetLayout { device_id: String, x: f64, y: f64 },
    ResetLayout,
    Browse,
    CloseBrowse,
    StartRemote,
    PauseRemote,
    ResumeRemote,
    EndSession,
    RetryNow,
    UpdateSettings { patch: SettingsPatchInput },
    ForgetDevice { device_id: String },
    AllowControl { device_id: String },
    DismissNotice { id: String },
    DismissError,
    DownloadUpdate(String),
    InstallUpdate(String),
    Shutdown,
}

#[derive(Debug, Default)]
pub struct SettingsPatchInput {
    pub device_name: Option<String>,
    pub clipboard_sync: Option<bool>,
    pub launch_at_login: Option<bool>,
    pub gestures_enabled: Option<bool>,
    pub language: Option<String>,
}

pub struct CommandEnvelope {
    pub command: Command,
    pub reply: Option<tokio::sync::oneshot::Sender<Snapshot>>,
}

pub enum Event {
    PeerSeen(DiscoveredPeer),
    Incoming { addr: SocketAddr, established: net::Established, _slot: tokio::sync::OwnedSemaphorePermit },
    HandshakeFailed { _slot: tokio::sync::OwnedSemaphorePermit },
    DialResult { addr: SocketAddr, mode: HelloMode, result: Result<net::Established, String> },
    Message { conn_id: u64, message: WireMessage, _slot: Option<tokio::sync::OwnedSemaphorePermit> },
    Disconnected { conn_id: u64, reason: String },
    Input(crate::platform::InputEvent),
    ClipboardLocal { text: String, hash: u64 },
    Tick,
    Ui(CommandEnvelope),
}

async fn next_event(rx: &mut UnboundedReceiver<Event>, queued: &mut Option<Event>) -> Option<Event> {
    match queued.take() {
        Some(event) => Some(event),
        None => rx.recv().await,
    }
}

// Collapse only a burst already waiting for injection. Never cross a button,
// key, session change, direction reversal or a different connection.
fn drain_motion(first: &mut Event, rx: &mut UnboundedReceiver<Event>, queued: &mut Option<Event>) -> u32 {
    let Event::Message {conn_id, message: WireMessage::Move {dx,dy}, ..} = first else { return 0 };
    let mut count=0;
    for _ in 0..15 {
        let Ok(next) = rx.try_recv() else { break };
        match next {
            Event::Message {conn_id:id, message: WireMessage::Move {dx:x,dy:y}, ..}
                if id==*conn_id && i64::from(*dx)*i64::from(x)>=0 && i64::from(*dy)*i64::from(y)>=0 => {
                *dx=dx.saturating_add(x);
                *dy=dy.saturating_add(y);
                count+=1;
            }
            other => { *queued=Some(other); break; }
        }
    }
    count
}

#[derive(Default)]
struct MotionStats {
    frames:u32,
    merged:u32,
    last:Option<Instant>,
    max_gap_us:u128,
    max_dispatch_us:u128,
}
impl MotionStats {
    fn record(&mut self, now:Instant, merged:u32) {
        if let Some(last)=self.last {
            let gap=now.duration_since(last).as_micros();
            if gap<100_000 { self.max_gap_us=self.max_gap_us.max(gap); }
        }
        self.last=Some(now);
        self.frames+=1;
        self.merged+=merged;
        self.max_dispatch_us=self.max_dispatch_us.max(now.elapsed().as_micros());
        if self.frames>=120 {
            record(format!("pointer rx frames={} merged={} max_gap_under_100ms_us={} max_dispatch_us={}",
                self.frames,self.merged,self.max_gap_us,self.max_dispatch_us));
            *self=Self::default();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionRole {
    Controller,
    Controlled,
}

impl SessionRole {
    pub fn as_str(self) -> &'static str {
        match self {
            SessionRole::Controller => "controller",
            SessionRole::Controlled => "controlled",
        }
    }
}

#[derive(Debug)]
pub enum Stage {
    Loading,
    Searching,
    Pairing,
    Permissions { missing: Vec<PermissionKind>, resume: Resume },
    Ready,
    Remote,
    Paused,
    Reconnecting,
    Error { error: GlideError, can_retry: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resume {
    Searching,
    StartRemote,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Idle,
    Entering { deadline: Instant },
    Capturing,
    Receiving,
}

impl InputMode {
    fn can_arm_edges(self) -> bool {
        !matches!(self, Self::Capturing | Self::Receiving)
    }
}

#[test]
fn layout_refresh_must_not_release_an_active_pointer() {
    assert!(!InputMode::Capturing.can_arm_edges());
    assert!(!InputMode::Receiving.can_arm_edges());
    assert!(InputMode::Idle.can_arm_edges());
}

/// Which peer is under control (if any) and who owns the pointer.
#[derive(Debug, Clone)]
pub struct ControlState {
    pub role: SessionRole,
    pub target: Option<String>,
    pub paused: bool,
}

impl ControlState {
    fn release_input_target(&mut self) {
        // On the receiver, target identifies the controller for the entire session.
        if self.role == SessionRole::Controller {
            self.target = None;
        }
    }
}

#[test]
fn releasing_input_preserves_controller_for_next_entry() {
    for role in [SessionRole::Controlled, SessionRole::Controller] {
        let mut control = ControlState {
            role,
            target: Some("peer".into()),
            paused: false,
        };
        control.release_input_target();
        assert_eq!(control.target.as_deref(), (role == SessionRole::Controlled).then_some("peer"));
    }
}

pub struct PeerEntry {
    pub name: String,
    pub platform: String,
    pub width: u32,
    pub height: u32,
    pub monitors: Vec<Monitor>,
    pub addr: SocketAddr,
    pub last_seen: Instant,
    pub last_seen_ms: u64,
}

pub struct ActiveConn {
    pub id: u64,
    pub addr: SocketAddr,
    pub hello: net::HelloInfo,
    pub mode: HelloMode,
    pub writer: UnboundedSender<WireMessage>,
    pub reader_task: JoinHandle<()>,
    pub writer_task: JoinHandle<()>,
    pub last_rx: Instant,
    pub probe: Option<(u64, Instant)>,
}

pub struct SessionState {
    pub session_id: String,
    pub role: SessionRole,
    pub peer: DeviceSummary,
    pub connected_at: u64,
    pub stream_started_at: Option<u64>,
    pub paused_at: Option<u64>,
}

pub struct PairingState {
    pub invite_id: String,
    pub code: String,
    pub host: bool,
    pub peer: DeviceSummary,
    pub created_at: u64,
    pub expires_at: u64,
    pub local_confirmed: bool,
    pub peer_confirmed: bool,
}

pub struct ReconnectState {
    pub attempt: u32,
    pub max_attempts: u32,
    pub next_at: Instant,
}

pub struct Runtime {
    updates: updates::Worker,
    installer: updates::AutoInstaller,
    pub app: AppHandle,
    pub dir: PathBuf,
    pub identity: Identity,
    pub store: Store,
    pub model: String,
    pub shared_name: Arc<RwLock<String>>,
    pub events: UnboundedSender<Event>,
    pub clipboard: clipboard::Shared,
    pub cache: Arc<RwLock<Snapshot>>,
    pub revision: u64,
    pub stage: Stage,
    pub pending: Vec<String>,
    pub notice: Option<Notice>,
    pub notice_at: Option<Instant>,
    pub discovered: HashMap<String, PeerEntry>,
    pub pairing: Option<PairingState>,
    pub pairing_starts: Vec<u64>,
    pub conns: HashMap<String, ActiveConn>,
    pub sessions: HashMap<String, SessionState>,
    pub peer_permissions: HashMap<String, PermissionsView>,
    pub peer_screens: HashMap<String, (u32, u32)>,
    pub peer_monitors: HashMap<String, Vec<Monitor>>,
    pub peer_clipboard_enabled: HashMap<String, bool>,
    pub screen: crate::platform::ScreenInfo,
    pub monitors: Vec<Monitor>,
    pub permissions: PermissionsView,
    pub input: InputMode,
    pub control: Option<ControlState>,
    pub reconnects: HashMap<String, ReconnectState>,
    pub auto_connect: bool,
    pub dialing: HashSet<String>,
    pub last_dial_attempt: HashMap<String, Instant>,
    pub manual_dial: Option<String>,
    pub scanning: bool,
    pub last_ping: Instant,
    pub last_permission_check: Instant,
    pub last_sent_hash: u64,
    pub last_received_hash: u64,
    pub discovery: Option<JoinHandle<()>>,
    pub tcp_port: u16,
    pub next_conn_id: u64,
    pub shutdown: bool,
    /// Development-only automation (GLIDE_E2E_AUTO=1).
    #[cfg(debug_assertions)]
    pub e2e_auto: bool,
    pub trace: bool,
    pub last_trace: &'static str,
}

impl Runtime {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        app: AppHandle,
        dir: PathBuf,
        identity: Identity,
        store: Store,
        model: String,
        shared_name: Arc<RwLock<String>>,
        events: UnboundedSender<Event>,
        clipboard: clipboard::Shared,
        cache: Arc<RwLock<Snapshot>>,
        tcp_port: u16,
    ) -> Self {
        let permissions = permissions_view();
        let screen = crate::platform::screen_info();
        let monitors = sanitize_monitors(
            &crate::platform::monitors(),
            screen.width.max(1) as u32,
            screen.height.max(1) as u32,
        );
        crate::platform::set_gestures_enabled(store.settings.gestures_enabled);
        let mut runtime = Self {
            app,
            dir,
            identity,
            updates: updates::Worker::start(),
            installer: updates::AutoInstaller::default(),
            store,
            model,
            shared_name,
            events,
            clipboard,
            cache,
            revision: 0,
            stage: Stage::Searching,
            pending: Vec::new(),
            notice: None,
            notice_at: None,
            discovered: HashMap::new(),
            pairing: None,
            pairing_starts: Vec::new(),
            conns: HashMap::new(),
            sessions: HashMap::new(),
            peer_permissions: HashMap::new(),
            peer_screens: HashMap::new(),
            peer_monitors: HashMap::new(),
            peer_clipboard_enabled: HashMap::new(),
            screen,
            monitors,
            permissions,
            input: InputMode::Idle,
            control: None,
            reconnects: HashMap::new(),
            auto_connect: true,
            dialing: HashSet::new(),
            last_dial_attempt: HashMap::new(),
            manual_dial: None,
            scanning: true,
            last_ping: Instant::now(),
            last_permission_check: Instant::now(),
            last_sent_hash: 0,
            last_received_hash: 0,
            discovery: None,
            tcp_port,
            next_conn_id: 1,
            shutdown: false,
            #[cfg(debug_assertions)]
            e2e_auto: std::env::var("GLIDE_E2E_AUTO").ok().as_deref() == Some("1"),
            trace: std::env::var("GLIDE_TRACE").ok().as_deref() == Some("1"),
            last_trace: "",
        };
        runtime.ensure_layout();
        runtime.reconcile_default_layout();
        runtime.arm_edges();
        runtime
    }

    pub async fn run(mut self, mut rx: UnboundedReceiver<Event>) {
        self.start_discovery().await;
        self.publish();
        let mut ticker = tokio::time::interval(Duration::from_millis(500));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut cursor_tick = tokio::time::interval(Duration::from_millis(8));
        cursor_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_correction = None::<Instant>;
        #[cfg(target_os = "macos")]
        let mut guard_job: Option<JoinHandle<i32>> = None;
        let mut queued = None;
        let mut motion = MotionStats::default();
        loop {
            let changed = tokio::select! {
                maybe = next_event(&mut rx, &mut queued) => match maybe {
                    Some(mut event) => {
                        let merged = drain_motion(&mut event, &mut rx, &mut queued);
                        let sample = matches!(event, Event::Message {message: WireMessage::Move {..}, ..});
                        let start = Instant::now();
                        let changed = self.handle(event).await;
                        if sample { motion.record(start, merged); }
                        changed
                    },
                    None => break,
                },
                _ = ticker.tick() => {
                    let blocked = if self.input != InputMode::Idle { Some("input") }
                        else if self.pairing.is_some() { Some("pairing") }
                        else if self.control.as_ref().is_some_and(|c| !c.paused) { Some("remote control") }
                        else if !self.pending.is_empty() { Some("pending command") }
                        else if !matches!(self.stage, Stage::Ready | Stage::Paused | Stage::Searching | Stage::Reconnecting) { Some("setup") }
                        else { None };
                    if self.installer.tick(blocked).await {
                        self.shutdown_cleanup();
                        #[cfg(target_os = "macos")]
                        self.app.request_restart();
                        #[cfg(windows)]
                        self.app.exit(0);
                        return;
                    }
                    self.handle_tick().await
                },
                _ = cursor_tick.tick(), if self.input == InputMode::Capturing => {
                    #[cfg(windows)]
                    let outcome = crate::platform::hold_cursor();
                    #[cfg(target_os = "macos")]
                    let outcome = {
                        // Never let a synchronous WindowServer call block input forwarding.
                        if guard_job.as_ref().is_some_and(|job| !job.is_finished()) { continue; }
                        let previous = match guard_job.take() {
                            Some(job) => job.await.unwrap_or(-1),
                            None => 0,
                        };
                        guard_job = Some(tokio::task::spawn_blocking(crate::platform::hold_cursor));
                        previous
                    };
                    if outcome != 0 && last_correction.is_none_or(|t| t.elapsed() >= Duration::from_secs(5)) {
                        record(match outcome {
                            1 => "local cursor drift corrected",
                            -1 => "local cursor position unavailable",
                            _ => "local cursor warp failed",
                        });
                        last_correction = Some(Instant::now());
                    }
                    false
                },
            };
            if changed {
                self.publish();
            }
            if self.shutdown {
                break;
            }
        }
        self.shutdown_cleanup();
    }

    async fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::PeerSeen(peer) => self.handle_peer_seen(peer),
            Event::Incoming { addr, established, _slot } => self.handle_incoming(addr, established).await,
            Event::HandshakeFailed { .. } => { record("handshake failed"); false },
            Event::DialResult { addr, mode, result } => self.handle_dial_result(addr, mode, result).await,
            Event::Message { conn_id, message, _slot } => self.handle_message(conn_id, message).await,
            Event::Disconnected { conn_id, reason } => self.handle_disconnect(conn_id, reason).await,
            Event::Input(input) => self.handle_input(input),
            Event::ClipboardLocal { text, hash } => self.handle_clipboard_local(text, hash),
            Event::Tick => self.handle_tick().await,
            Event::Ui(envelope) => self.handle_command(envelope).await,
        }
    }

    pub fn phase_label(&self) -> &'static str {
        match &self.stage {
            Stage::Loading => "loading",
            Stage::Searching => "searching",
            Stage::Pairing => "pairing",
            Stage::Permissions { .. } => "permissions",
            Stage::Ready => "ready",
            Stage::Remote => match self.control.as_ref().map(|c| c.role) {
                Some(SessionRole::Controlled) => "remote(controlled)",
                _ => "remote(controller)",
            },
            Stage::Paused => "paused",
            Stage::Reconnecting => "reconnecting",
            Stage::Error { .. } => "error",
        }
    }

    pub fn publish(&mut self) {
        let label = self.phase_label();
        if label != self.last_trace {
            record(format!("phase={label} connections={} permissions={} missing={:?}",self.conns.len(),self.permissions.all_granted(),self.permissions.missing()));
            if self.trace {

                eprintln!(
                    "glide[{}]: {} (conns={}, layout={:?})",
                    &self.identity.device_id[..6.min(self.identity.device_id.len())],
                    label,
                    self.conns.len(),
                    self.store
                        .layout
                        .iter()
                        .map(|(id, e)| (&id[..6.min(id.len())], e.x, e.y))
                        .collect::<Vec<_>>()
                );
            }
        }
        self.last_trace = label;
        self.revision += 1;
        let snapshot = self.snapshot();
        if let Ok(mut cache) = self.cache.write() {
            *cache = snapshot.clone();
        }
        let _ = self.app.emit(SNAPSHOT_EVENT, snapshot);
    }

    pub fn snapshot(&self) -> Snapshot {
        let phase = match &self.stage {
            Stage::Loading => Phase::Loading,
            Stage::Searching => Phase::Searching {
                devices: self.discovered_devices(),
                scanning: self.scanning,
            },
            Stage::Pairing => match &self.pairing {
                Some(pairing) => Phase::Pairing {
                    invite: PairingInvite {
                        invite_id: pairing.invite_id.clone(),
                        code: pairing.code.clone(),
                        role: if pairing.host { "host".to_string() } else { "guest".to_string() },
                        peer: pairing.peer.clone(),
                        created_at: pairing.created_at,
                        expires_at: pairing.expires_at,
                        local_decision: if pairing.local_confirmed {
                            "confirmed".to_string()
                        } else {
                            "pending".to_string()
                        },
                        peer_confirmed: pairing.peer_confirmed,
                    },
                },
                None => Phase::Loading,
            },
            Stage::Permissions { missing, resume } => Phase::Permissions {
                missing: missing.iter().map(|kind| kind.key().to_string()).collect(),
                resume: match resume {
                    Resume::Searching => "searching".to_string(),
                    Resume::StartRemote => "startRemote".to_string(),
                    Resume::Ready => "ready".to_string(),
                },
            },
            Stage::Ready => Phase::Ready,
            Stage::Remote => Phase::Remote {
                session: self.session_info(),
            },
            Stage::Paused => Phase::Paused {
                session: self.session_info(),
            },
            Stage::Reconnecting => Phase::Reconnecting {
                peers: self.paired_devices(),
            },
            Stage::Error { error, can_retry } => Phase::Error {
                error: error.clone(),
                can_retry: *can_retry,
            },
        };
        Snapshot {
            schema_version: 2,
            revision: self.revision,
            phase,
            self_info: SelfInfo {
                device_id: self.identity.device_id.clone(),
                name: self.device_name(),
                model: self.model.clone(),
                platform: local_platform(),
                screen_width: self.screen.width.max(1) as u32,
                screen_height: self.screen.height.max(1) as u32,
                monitors: monitor_views(&self.monitors),
                permissions: self.permissions,
            },
            settings: SettingsView {
                device_name: self.device_name(),
                clipboard_sync: self.store.settings.clipboard_sync,
                launch_at_login: self.store.settings.launch_at_login,
                gestures_enabled: self.store.settings.gestures_enabled,
                language: self.store.settings.language.clone(),
            },
            devices: self.paired_devices(),
            layout: self.layout_view(),
            pending: self.pending.clone(),
            notice: self.notice.clone(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            updated_at: now_ms(),
        }
    }

    pub fn device_name(&self) -> String {
        self.store.settings.device_name.clone()
    }

    pub fn should_dial(&self, peer_id: &str) -> bool {
        self.identity.device_id.as_str() < peer_id
    }

    pub fn is_controller(&self) -> bool {
        self.control
            .as_ref()
            .map(|c| c.role == SessionRole::Controller)
            .unwrap_or(false)
    }

    pub fn is_controlled(&self) -> bool {
        self.control
            .as_ref()
            .map(|c| c.role == SessionRole::Controlled)
            .unwrap_or(false)
    }

    pub fn session_conn_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .conns
            .iter()
            .filter(|(_, conn)| conn.mode == HelloMode::Session)
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort();
        ids
    }

    fn discovered_devices(&self) -> Vec<DiscoveredDevice> {
        let mut devices: Vec<DiscoveredDevice> = self
            .discovered
            .iter()
            .map(|(id, entry)| DiscoveredDevice {
                device_id: id.clone(),
                name: entry.name.clone(),
                model: "Computer".to_string(),
                platform: entry.platform.clone(),
                paired: self.store.has_peer(id),
                last_seen_at: entry.last_seen_ms,
                screen_width: entry.width,
                screen_height: entry.height,
                monitors: monitor_views(&entry.monitors),
            })
            .collect();
        devices.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        devices
    }

    fn paired_devices(&self) -> Vec<PairedDeviceView> {
        self.store
            .peers
            .iter()
            .map(|peer| {
                let (screen_width, screen_height) = self.peer_screen_dims(&peer.device_id);
                PairedDeviceView {
                    device_id: peer.device_id.clone(),
                    name: peer.name.clone(),
                    model: if peer.model.is_empty() { "Computer".to_string() } else { peer.model.clone() },
                    platform: peer.platform.clone(),
                    paired_at: peer.paired_at,
                    last_seen_at: Some(
                        self.discovered
                            .get(&peer.device_id)
                            .map(|entry| entry.last_seen_ms)
                            .unwrap_or(peer.last_seen_at.unwrap_or(peer.paired_at)),
                    ),
                    reachable: self.conns.contains_key(&peer.device_id)
                        || self.discovered.contains_key(&peer.device_id),
                    connected: self
                        .conns
                        .get(&peer.device_id)
                        .map(|conn| conn.mode == HelloMode::Session)
                        .unwrap_or(false),
                    permissions: self.peer_permissions.get(&peer.device_id).copied(),
                    reconnect: self.reconnect_info(&peer.device_id),
                    screen_width,
                    screen_height,
                    monitors: monitor_views(&self.peer_monitor_list(&peer.device_id)),
                    allow_control: peer.allow_control,
                }
            })
            .collect()
    }

    fn layout_view(&self) -> Vec<LayoutDeviceView> {
        let mut out = Vec::new();
        let self_pos = self.position_of(&self.identity.device_id);
        out.push(LayoutDeviceView {
            device_id: self.identity.device_id.clone(),
            name: self.device_name(),
            platform: local_platform(),
            x: self_pos.position()[0],
            y: self_pos.position()[1],
            is_self: true,
            connected: true,
            screen_width: self.screen.width.max(1) as u32,
            screen_height: self.screen.height.max(1) as u32,
            monitors: monitor_views(&self.monitors),
        });
        for peer in &self.store.peers {
            let pos = self.position_of(&peer.device_id);
            let (screen_width, screen_height) = self.peer_screen_dims(&peer.device_id);
            out.push(LayoutDeviceView {
                device_id: peer.device_id.clone(),
                name: peer.name.clone(),
                platform: peer.platform.clone(),
                x: pos.position()[0],
                y: pos.position()[1],
                is_self: false,
                connected: self.conns.contains_key(&peer.device_id),
                screen_width,
                screen_height,
                monitors: monitor_views(&self.peer_monitor_list(&peer.device_id)),
            });
        }
        out
    }

    /// Last known logical screen size for a peer, from the live session,
    /// discovery or the persisted record. Zero when unknown.
    pub fn peer_screen_dims(&self, peer_id: &str) -> (u32, u32) {
        if let Some(&(width, height)) = self.peer_screens.get(peer_id) {
            if width > 0 && height > 0 {
                return (width, height);
            }
        }
        if let Some(entry) = self.discovered.get(peer_id) {
            if entry.width > 0 && entry.height > 0 {
                return (entry.width, entry.height);
            }
        }
        self.store
            .peer(peer_id)
            .map(|peer| (peer.screen_width, peer.screen_height))
            .unwrap_or((0, 0))
    }

    /// Every known display of a peer: live session first, then discovery, then
    /// the persisted record. Peers older than 1.2 fall back to one primary screen.
    pub fn peer_monitor_list(&self, peer_id: &str) -> Vec<Monitor> {
        if let Some(list) = self.peer_monitors.get(peer_id) {
            if !list.is_empty() {
                return list.clone();
            }
        }
        if let Some(entry) = self.discovered.get(peer_id) {
            if !entry.monitors.is_empty() {
                return entry.monitors.clone();
            }
        }
        if let Some(stored) = self.store.peer(peer_id) {
            if !stored.monitors.is_empty() {
                return stored.monitors.clone();
            }
        }
        let (width, height) = self.peer_screen_dims(peer_id);
        sanitize_monitors(&[], width, height)
    }

    /// Stores a peer's displays from Hello, PermissionsInfo or discovery. Older
    /// peers that only send a size keep working through the legacy fallback.
    pub fn remember_peer_monitors(&mut self, peer_id: &str, monitors: &[Monitor], width: u32, height: u32) {
        let list = sanitize_monitors(monitors, width, height);
        if list.is_empty() {
            return;
        }
        let primary = list
            .iter()
            .find(|monitor| monitor.primary)
            .copied()
            .unwrap_or(list[0]);
        self.peer_monitors.insert(peer_id.to_string(), list.clone());
        self.peer_screens
            .insert(peer_id.to_string(), (primary.width, primary.height));
        if let Some(stored) = self.store.peer_mut(peer_id) {
            if stored.monitors != list
                || stored.screen_width != primary.width
                || stored.screen_height != primary.height
            {
                stored.monitors = list;
                stored.screen_width = primary.width;
                stored.screen_height = primary.height;
                let _ = self.store.save(&self.dir);
            }
        }
    }

    pub fn session_info(&self) -> SessionInfo {
        let control = self.control.clone();
        let target = control.as_ref().and_then(|c| c.target.clone());
        let fallback = DeviceSummary {
            device_id: String::new(),
            name: "Computer".to_string(),
            model: "Computer".to_string(),
            platform: "macos".to_string(),
        };
        let peer = target
            .as_ref()
            .and_then(|id| self.sessions.get(id).map(|s| s.peer.clone()))
            .or_else(|| {
                self.store.peers.first().map(|peer| DeviceSummary {
                    device_id: peer.device_id.clone(),
                    name: peer.name.clone(),
                    model: peer.model.clone(),
                    platform: peer.platform.clone(),
                })
            })
            .unwrap_or(fallback);
        let session = target.as_ref().and_then(|id| self.sessions.get(id));
        SessionInfo {
            session_id: session
                .map(|s| s.session_id.clone())
                .unwrap_or_else(|| session_id(&self.identity.device_id, &peer.device_id)),
            role: control
                .as_ref()
                .map(|c| c.role.as_str().to_string())
                .unwrap_or_else(|| "controller".to_string()),
            peer,
            inside_peer: target.is_some(),
            connected_at: session.map(|s| s.connected_at).unwrap_or_else(now_ms),
            stream_started_at: session.and_then(|s| s.stream_started_at),
            paused_at: session.and_then(|s| s.paused_at),
            quality: "good".to_string(),
            input_active: matches!(self.input, InputMode::Capturing | InputMode::Receiving),
            reconnect: target.as_ref().and_then(|id| self.reconnect_info(id)),
        }
    }

    fn reconnect_info(&self, peer_id: &str) -> Option<ReconnectInfo> {
        self.reconnects.get(peer_id).map(|state| ReconnectInfo {
            attempt: state.attempt,
            max_attempts: state.max_attempts,
            retry_at: now_ms()
                + state.next_at.saturating_duration_since(Instant::now()).as_millis() as u64,
        })
    }

    /// Untranslated notice: `message` is shown as-is.
    pub fn set_notice(&mut self, tone: &str, message: impl Into<String>) {
        self.notice = Some(Notice {
            id: format!("n{}", self.revision + 1),
            tone: tone.to_string(),
            message: message.into(),
            timeout_ms: Some(7000),
            key: None,
            params: Vec::new(),
        });
        self.notice_at = Some(Instant::now());
    }

    /// Localized notice: the UI translates `key` with `params`; `message`
    /// stays as the Italian fallback for older builds.
    pub fn set_notice_key(
        &mut self,
        tone: &str,
        key: &str,
        params: Vec<String>,
        message: impl Into<String>,
    ) {
        self.notice = Some(Notice {
            id: format!("n{}", self.revision + 1),
            tone: tone.to_string(),
            message: message.into(),
            timeout_ms: Some(7000),
            key: Some(key.to_string()),
            params,
        });
        self.notice_at = Some(Instant::now());
    }

    pub fn clear_notice(&mut self) {
        self.notice = None;
        self.notice_at = None;
    }

    pub fn set_error(&mut self, code: &str, message: impl Into<String>, can_retry: bool) {
        self.control = None;
        self.stage = Stage::Error {
            error: GlideError {
                code: code.to_string(),
                message: message.into(),
            },
            can_retry,
        };
        self.stop_input();
        self.arm_edges();
    }

    pub fn go_searching(&mut self) {
        self.sessions.clear();
        self.control = None;
        self.reconnects.clear();
        self.stop_input();
        self.sync_stage();
    }

    /// Recomputes the stage from live connections and the control state.
    /// Never overrides pairing, permissions or error screens.
    pub fn sync_stage(&mut self) {
        if matches!(self.stage, Stage::Permissions { .. } | Stage::Error { .. }) {
            return;
        }
        if matches!(self.stage, Stage::Pairing) && self.pairing.is_some() {
            return;
        }
        if let Some(control) = &self.control {
            self.stage = if control.paused { Stage::Paused } else { Stage::Remote };
        } else if self.conns.values().any(|conn| conn.mode == HelloMode::Session) {
            self.stage = Stage::Ready;
        } else if !self.store.peers.is_empty() && self.auto_connect && !self.reconnects.is_empty() {
            self.stage = Stage::Reconnecting;
        } else {
            self.stage = Stage::Searching;
        }
        self.arm_edges();
    }

    pub fn go_ready(&mut self) {
        self.control = None;
        self.stop_input();
        self.sync_stage();
    }

    pub fn arm_edges(&self) {
        // Both native bridges reset to local mode when arming edges. Refresh
        // the mask on release instead of interrupting an active handoff.
        if !self.input.can_arm_edges() {
            return;
        }
        let mask = if matches!(self.stage, Stage::Remote) && self.is_controller() {
            self.exit_mask()
        } else {
            0
        };
        crate::platform::arm_edges(mask);
    }

    fn exit_mask(&self) -> u32 {
        let mut mask = 0;
        for id in self.session_conn_ids() {
            if let Some(side) = self.direction_to_peer(&id) {
                mask |= side.bit();
            }
        }
        mask
    }

    pub fn direction_to_peer(&self, peer_id: &str) -> Option<Side> {
        let (dx, dy) = self.relative_offset(peer_id);
        direction_to(dx, dy)
    }

    pub fn relative_offset(&self, peer_id: &str) -> (i32, i32) {
        let own = self.position_of(&self.identity.device_id);
        let peer = self.position_of(peer_id);
        peer.offset_from(own)
    }

    pub fn position_of(&self, device_id: &str) -> LayoutEntry {
        self.store
            .layout
            .get(device_id)
            .copied()
            .unwrap_or_else(|| {
                if device_id == self.identity.device_id {
                    LayoutEntry::new(0, 0)
                } else {
                    LayoutEntry::new(1, 0)
                }
            })
    }

    pub fn ensure_layout(&mut self) {
        let self_id = self.identity.device_id.clone();
        if !self.store.layout.contains_key(&self_id) {
            self.store.layout.insert(self_id.clone(), LayoutEntry::new(0, 0));
            let _ = self.store.save(&self.dir);
        }
    }

    pub fn set_layout(&mut self, device_id: String, x: f64, y: f64) {
        if device_id != self.identity.device_id && !self.store.has_peer(&device_id) {
            return;
        }
        if !x.is_finite() || !y.is_finite() { return; }
        let entry = LayoutEntry::from_position(x, y, now_ms());
        self.store.layout.insert(device_id.clone(), entry);
        let _ = self.store.save(&self.dir);
        self.broadcast(WireMessage::LayoutUpdate {
            device_id,
            x: entry.x,
            y: entry.y,
            fine: entry.fine,
            rev: entry.rev,
        });
        self.arm_edges();
    }

    /// Restores the default triangle: Windows PC on top, the two Macs on the
    /// bottom row. Overrides any manual position, on every connected computer.
    pub fn reset_layout(&mut self) {
        let self_id = self.identity.device_id.clone();
        let mut devices: Vec<(String, String)> = vec![(self_id, local_platform())];
        for peer in &self.store.peers {
            devices.push((peer.device_id.clone(), peer.platform.clone()));
        }
        let rev = now_ms();
        for (id, (x, y)) in triangle_cells(&devices) {
            self.store.layout.insert(id.clone(), LayoutEntry { x, y, fine: None, rev });
            self.broadcast(WireMessage::LayoutUpdate {
                device_id: id,
                x,
                y,
                fine: None,
                rev,
            });
        }
        let _ = self.store.save(&self.dir);
        self.arm_edges();
        self.set_notice_key(
            "info",
            "notice.layoutReset",
            Vec::new(),
            "Disposizione ripristinata.",
        );
    }

    pub fn layout_entries(&self) -> Vec<LayoutDevice> {
        self.store
            .layout
            .iter()
            .map(|(id, entry)| LayoutDevice {
                device_id: id.clone(),
                x: entry.x,
                y: entry.y,
                fine: entry.fine,
                rev: entry.rev,
            })
            .collect()
    }

    pub fn merge_layout(&mut self, device_id: &str, x: i32, y: i32, fine: Option<[i32; 2]>, rev: u64) -> bool {
        let [px, py] = LayoutEntry { x, y, fine, rev }.position();
        let entry = LayoutEntry::from_position(px, py, rev);
        if device_id == self.identity.device_id && rev == 0 {
            // Our own default cell is chosen only here, never by a peer.
            return false;
        }
        if device_id != self.identity.device_id && !self.store.has_peer(device_id) {
            return false;
        }
        if let Some(current) = self.store.layout.get(device_id).copied() {
            if rev < current.rev {
                return false;
            }
            if rev == current.rev && rev > 0 {
                return false;
            }
            if rev == 0 && current.rev > 0 {
                // A peer's default never overwrites an explicit drag.
                return false;
            }
            if current == entry {
                return false;
            }
        }
        self.store.layout.insert(device_id.to_string(), entry);
        let _ = self.store.save(&self.dir);
        true
    }

    /// Recomputes the default desk (triangle, Windows on top) for every known
    /// device the user has not positioned explicitly. Cells moved by hand
    /// (`rev > 0`) are never touched, and other defaults flow around them.
    pub fn reconcile_default_layout(&mut self) {
        let self_id = self.identity.device_id.clone();
        let mut devices: Vec<(String, String)> = vec![(self_id.clone(), local_platform())];
        for peer in &self.store.peers {
            devices.push((peer.device_id.clone(), peer.platform.clone()));
        }
        let mut occupied: Vec<(i32, i32)> = self
            .store
            .layout
            .iter()
            .filter(|(id, entry)| {
                entry.rev > 0 && entry.fine.is_none() && (*id == &self_id || self.store.has_peer(id))
            })
            .map(|(_, entry)| (entry.x, entry.y))
            .collect();
        let mut updates: Vec<(String, i32, i32)> = Vec::new();
        for (id, cell) in triangle_cells(&devices) {
            let explicit = self
                .store
                .layout
                .get(&id)
                .map(|entry| entry.rev > 0)
                .unwrap_or(false);
            if explicit {
                continue;
            }
            let mut target = cell;
            if occupied.contains(&target) {
                target = free_cell(&occupied);
            }
            occupied.push(target);
            let current = self.store.layout.get(&id).copied();
            if current.map(|e| (e.x, e.y) != target).unwrap_or(true) {
                self.store
                    .layout
                    .insert(id.clone(), LayoutEntry::new(target.0, target.1));
                updates.push((id, target.0, target.1));
            }
        }
        if updates.is_empty() {
            return;
        }
        let _ = self.store.save(&self.dir);
        for (id, x, y) in updates {
            self.broadcast(WireMessage::LayoutUpdate {
                device_id: id,
                x,
                y,
                fine: None,
                rev: 0,
            });
        }
        self.arm_edges();
    }

    pub fn stop_input(&mut self) {
        crate::platform::force_release();
        crate::platform::show_cursor();
        self.input = InputMode::Idle;
    }

    pub fn send_to(&self, peer_id: &str, message: WireMessage) {
        if let Some(conn) = self.conns.get(peer_id) {
            let _ = conn.writer.send(message);
        }
    }

    pub fn broadcast(&self, message: WireMessage) {
        let clipboard = matches!(message, WireMessage::Clipboard { .. });
        for id in self.session_conn_ids() {
            if clipboard && self.peer_clipboard_enabled.get(&id) != Some(&true) {
                continue;
            }
            self.send_to(&id, message.clone());
        }
    }

    pub fn local_hello(&self, mode: HelloMode) -> net::LocalHello {
        net::LocalHello {
            mode,
            device_id: self.identity.device_id.clone(),
            name: self.shared_name.clone(),
            model: self.model.clone(),
            platform: local_platform(),
            width: self.screen.width.max(1) as u32,
            height: self.screen.height.max(1) as u32,
            monitors: self.monitors.clone(),
            cert_der: self.identity.cert_der.clone(),
            tcp_port: self.tcp_port,
        }
    }

    pub fn send_permissions_to(&self, peer_id: &str) {
        self.send_to(
            peer_id,
            WireMessage::PermissionsInfo {
                updates_v1: true,
                accessibility: self.permissions.accessibility,
                input_monitoring: self.permissions.input_monitoring,
                post_events: self.permissions.post_events,
                width: self.screen.width.max(1) as u32,
                height: self.screen.height.max(1) as u32,
                monitors: self.monitors.clone(),
            },
        );
    }

    async fn start_discovery(&mut self) {
        if let Some(handle) = self.discovery.take() {
            handle.abort();
        }
        let packet = glide_net::discovery::local_packet(
            &self.identity.device_id,
            &self.device_name(),
            self.tcp_port,
            self.screen.width.max(1) as u32,
            self.screen.height.max(1) as u32,
            self.monitors.clone(),
        );
        let (peer_tx, mut peer_rx) = tokio::sync::mpsc::unbounded_channel();
        match glide_net::spawn_discovery(packet, DiscoveryConfig::default(), peer_tx).await {
            Ok(handle) => {
                self.discovery = Some(handle);
                let events = self.events.clone();
                tokio::spawn(async move {
                    while let Some(peer) = peer_rx.recv().await {
                        let _ = events.send(Event::PeerSeen(peer));
                    }
                });
            }
            Err(err) => {
                let text = format!("Scoperta di rete non disponibile: {err}");
                self.set_notice_key("error", "notice.discoveryError", vec![err.to_string()], text);
            }
        }
    }

    async fn restart_discovery(&mut self) {
        self.start_discovery().await;
    }

    fn handle_peer_seen(&mut self, peer: DiscoveredPeer) -> bool {
        if peer.device_id == self.identity.device_id {
            return false;
        }
        let is_paired = self.store.has_peer(&peer.device_id);
        let monitors = sanitize_monitors(&peer.monitors, peer.width, peer.height);
        let previous = self.discovered.insert(
            peer.device_id.clone(),
            PeerEntry {
                name: peer.name.clone(),
                platform: peer.platform.clone(),
                width: peer.width,
                height: peer.height,
                monitors: monitors.clone(),
                addr: peer.addr,
                last_seen: Instant::now(),
                last_seen_ms: now_ms(),
            },
        );
        if is_paired {
            let mut screen_changed = false;
            if let Some(stored) = self.store.peer_mut(&peer.device_id) {
                stored.last_seen_at = Some(now_ms());
                if !monitors.is_empty() && stored.monitors != monitors {
                    let primary = monitors
                        .iter()
                        .find(|monitor| monitor.primary)
                        .copied()
                        .unwrap_or(monitors[0]);
                    stored.monitors = monitors.clone();
                    stored.screen_width = primary.width;
                    stored.screen_height = primary.height;
                    screen_changed = true;
                }
            }
            if screen_changed {
                let _ = self.store.save(&self.dir);
            }
            let throttled = self
                .last_dial_attempt
                .get(&peer.device_id)
                .map(|instant| instant.elapsed() < Duration::from_secs(5))
                .unwrap_or(false);
            if self.auto_connect
                && !self.conns.contains_key(&peer.device_id)
                && !self.dialing.contains(&peer.device_id)
                && self.should_dial(&peer.device_id)
                && !throttled
            {
                self.dial_session(peer.addr, peer.device_id.clone());
            }
        }
        match previous {
            Some(old) => old.addr != peer.addr || old.name != peer.name,
            None => true,
        }
    }

    pub fn dial_pair(&mut self, addr: SocketAddr, device_id: String) {
        if self.dialing.contains(&device_id) || self.conns.contains_key(&device_id) {
            return;
        }
        self.dialing.insert(device_id.clone());
        self.last_dial_attempt.insert(device_id, Instant::now());
        self.pending.push("pairing".to_string());
        let local = self.local_hello(HelloMode::Pair);
        net::spawn_dial(addr, self.identity.clone(), local, None, self.events.clone());
    }

    pub fn dial_session(&mut self, addr: SocketAddr, device_id: String) {
        if self.dialing.contains(&device_id) || self.conns.contains_key(&device_id) {
            return;
        }
        let Some(peer) = self.store.peer(&device_id) else {
            return;
        };
        self.dialing.insert(device_id.clone());
        self.last_dial_attempt.insert(device_id, Instant::now());
        self.pending.push("connection".to_string());
        let expected = Some(peer.cert_der.clone());
        let local = self.local_hello(HelloMode::Session);
        net::spawn_dial(
            addr,
            self.identity.clone(),
            local,
            expected,
            self.events.clone(),
        );
    }

    async fn handle_command(&mut self, envelope: CommandEnvelope) -> bool {
        let CommandEnvelope { command, reply } = envelope;
        match command {
            Command::StartSearch => {
                self.scanning = true;
            }
            Command::StopSearch => {
                self.scanning = false;
            }
            Command::PairWith { device_id } => self.command_pair_with(device_id).await,
            Command::RespondPairing { invite_id, decision } => {
                self.command_respond_pairing(invite_id, decision)
            }
            Command::CancelPairing => {
                self.pairing = None;
                self.close_pairing_connection();
                self.sync_stage();
                self.set_notice_key("info", "notice.pairingCancelled", Vec::new(), "Associazione annullata.");
            }
            Command::RefreshPermissions => {
                self.refresh_permissions(true);
            }
            Command::CancelPermissions => {
                if let Stage::Permissions { resume, .. } = &self.stage {
                    match resume {
                        Resume::Searching => self.go_searching(),
                        Resume::Ready | Resume::StartRemote => self.go_ready(),
                    }
                }
            }
            Command::SetLayout { device_id, x, y } => self.set_layout(device_id, x, y),
            Command::ResetLayout => self.reset_layout(),
            Command::Browse => {
                // Keeps every connection and the active session alive: this is
                // just the discovery screen on top of an existing desk.
                self.stage = Stage::Searching;
                self.arm_edges();
            }
            Command::CloseBrowse => {
                self.stage = Stage::Loading;
                self.sync_stage();
            }
            Command::StartRemote => self.start_remote(),
            Command::PauseRemote => self.pause_remote(true),
            Command::ResumeRemote => self.resume_remote(true),
            Command::EndSession => self.end_session(),
            Command::RetryNow => self.retry_now(),
            Command::UpdateSettings { patch } => self.update_settings(patch).await,
            Command::ForgetDevice { device_id } => self.forget_device(&device_id),
            Command::AllowControl { device_id } => self.allow_control(&device_id),
            Command::DismissNotice { id } => {
                if self.notice.as_ref().map(|n| n.id == id).unwrap_or(false) {
                    self.clear_notice();
                }
            }
            Command::DismissError => {
                if matches!(self.stage, Stage::Error { .. }) {
                    self.go_ready();
                }
            }
            Command::DownloadUpdate(version) => self.updates.download(version),
            Command::InstallUpdate(version) => self.installer.request(version),
            Command::Shutdown => {
                self.shutdown = true;
            }
        }
        if let Some(reply) = reply {
            let _ = reply.send(self.snapshot());
        }
        true
    }

    async fn command_pair_with(&mut self, device_id: String) {
        if self.conns.contains_key(&device_id) {
            return;
        }
        if self.store.has_peer(&device_id) {
            let Some(entry) = self.discovered.get(&device_id) else {
                self.set_notice_key("warning", "notice.deviceUnreachable", Vec::new(), "Il dispositivo non è raggiungibile in questo momento.");
                return;
            };
            let addr = entry.addr;
            self.auto_connect = true;
            self.manual_dial = Some(device_id.clone());
            self.dial_session(addr, device_id);
            return;
        }
        if self.pairing.is_some() {
            self.set_notice_key("info", "notice.pairingInProgress", Vec::new(), "Completa prima l'associazione in corso.");
            return;
        }
        let Some(entry) = self.discovered.get(&device_id) else {
            self.set_notice_key("warning", "notice.deviceGone", Vec::new(), "Il dispositivo non è più nelle vicinanze.");
            return;
        };
        let addr = entry.addr;
        self.clear_notice();
        self.dial_pair(addr, device_id);
    }

    fn command_respond_pairing(&mut self, invite_id: String, decision: String) {
        let Some(pairing) = &mut self.pairing else { return };
        if pairing.invite_id != invite_id {
            return;
        }
        if now_ms() >= pairing.expires_at {
            return;
        }
        if decision == "reject" {
            let peer_id = pairing.peer.device_id.clone();
            self.send_to(&peer_id, WireMessage::PairReject);
            self.pairing = None;
            self.close_pairing_connection();
            self.sync_stage();
            self.set_notice_key("info", "notice.pairingRejectedByYou", Vec::new(), "Hai rifiutato l'associazione.");
            return;
        }
        if decision != "confirm" {
            return;
        }
        pairing.local_confirmed = true;
        let peer_id = pairing.peer.device_id.clone();
        self.send_to(&peer_id, WireMessage::PairConfirm);
        if self
            .pairing
            .as_ref()
            .map(|pairing| pairing.peer_confirmed)
            .unwrap_or(false)
        {
            self.finalize_pairing();
        }
    }

    fn allow_control(&mut self, device_id: &str) {
        let Some(peer) = self.store.peer_mut(device_id) else {
            return;
        };
        if peer.allow_control {
            return;
        }
        peer.allow_control = true;
        let name = peer.name.clone();
        if let Err(error) = self.store.save(&self.dir) {
            self.store.peer_mut(device_id).unwrap().allow_control = false;
            record(format!("could not save control permission: {error:#}"));
            self.set_notice_key(
                "warning",
                "notice.controlSaveFailed",
                Vec::new(),
                "Impossibile salvare il permesso di controllo.",
            );
            return;
        }
        self.set_notice_key(
            "success",
            "notice.controlAllowed",
            vec![name.clone()],
            format!("Controllo consentito da {name}."),
        );
    }

    pub fn forget_device(&mut self, device_id: &str) {
        if !self.store.has_peer(device_id) {
            return;
        }
        let mut updated = self.store.clone();
        updated.peers.retain(|peer| peer.device_id != device_id);
        updated.layout.remove(device_id);
        if let Err(error) = updated.save(&self.dir) {
            record(format!("could not forget device: {error:#}"));
            self.set_notice_key(
                "warning",
                "notice.forgetSaveFailed",
                Vec::new(),
                "Impossibile rimuovere il dispositivo.",
            );
            return;
        }
        self.store = updated;
        self.close_connection(device_id);
        self.sessions.remove(device_id);
        self.reconnects.remove(device_id);
        self.peer_permissions.remove(device_id);
        self.peer_screens.remove(device_id);
        self.peer_monitors.remove(device_id);
        if self.control.as_ref().and_then(|c| c.target.as_deref()) == Some(device_id) {
            self.control = None;
        }
        self.go_ready();
        self.set_notice_key("info", "notice.deviceForgotten", Vec::new(), "Dispositivo dimenticato.");
    }

    pub fn close_connection(&mut self, device_id: &str) {
        self.peer_clipboard_enabled.remove(device_id);
        if let Some(conn) = self.conns.remove(device_id) {
            conn.reader_task.abort();
            conn.writer_task.abort();
        }
        self.dialing.remove(device_id);
    }

    fn close_pairing_connection(&mut self) {
        let pairing_ids: Vec<String> = self
            .conns
            .iter()
            .filter(|(_, conn)| conn.mode == HelloMode::Pair)
            .map(|(id, _)| id.clone())
            .collect();
        for id in pairing_ids {
            self.close_connection(&id);
        }
        self.pending.retain(|item| item != "pairing");
    }

    pub fn close_all(&mut self) {
        let ids: Vec<String> = self.conns.keys().cloned().collect();
        for id in ids {
            self.close_connection(&id);
        }
        self.pending.retain(|item| item != "connection" && item != "pairing");
    }

    /// Leaves the permissions screen once all three permissions are granted.
    pub fn complete_permissions(&mut self) {
        let Stage::Permissions { resume, .. } = &self.stage else {
            return;
        };
        let resume = *resume;
        match resume {
            Resume::Searching => self.go_searching(),
            Resume::Ready | Resume::StartRemote => {
                if self.conns.values().any(|conn| conn.mode == HelloMode::Session) {
                    self.go_ready();
                    if resume == Resume::StartRemote {
                        self.start_remote();
                    }
                } else {
                    self.go_searching();
                }
            }
        }
    }

    pub fn refresh_permissions(&mut self, from_user: bool) {
        let permissions = permissions_view();
        let changed = permissions != self.permissions;
        self.permissions = permissions;
        if changed {
            for id in self.session_conn_ids() {
                self.send_permissions_to(&id);
            }
        }
        if let Stage::Permissions { resume, .. } = &self.stage {
            if permissions.all_granted() {
                self.complete_permissions();
            } else {
                let missing = permissions.missing();
                let resume = *resume;
                self.stage = Stage::Permissions { missing, resume };
            }
        } else if from_user {
            if permissions.all_granted() {
                self.set_notice_key("success", "notice.permissionsGranted", Vec::new(), "Autorizzazioni concesse.");
            } else {
                self.set_notice_key(
                    "warning",
                    "notice.permissionsStillMissing",
                    Vec::new(),
                    "Mancano ancora delle autorizzazioni: aprili nelle Impostazioni di Sistema.",
                );
            }
        }
    }

    pub fn start_remote(&mut self) {
        if self.is_controlled() {
            self.set_notice_key(
                "info",
                "notice.controlledByOther",
                Vec::new(),
                "Questo computer è controllato dall'altro: muovi il mouse per riprendere il controllo.",
            );
            return;
        }
        if self.session_conn_ids().is_empty() {
            self.set_notice_key("warning", "notice.noActiveConnection", Vec::new(), "Nessuna connessione attiva.");
            return;
        }
        if !matches!(self.stage, Stage::Ready) {
            return;
        }
        if !self.permissions.all_granted() {
            self.stage = Stage::Permissions {
                missing: self.permissions.missing(),
                resume: Resume::StartRemote,
            };
            return;
        }
        self.pending.push("session".to_string());
        // The controller state is owned locally from the start: even if a peer
        // is slow to answer, this computer is already in remote-control mode
        // and can cross into any neighbour as soon as it is armed.
        self.control = Some(ControlState {
            role: SessionRole::Controller,
            target: None,
            paused: false,
        });
        self.stage = Stage::Remote;
        self.arm_edges();
        self.broadcast(WireMessage::SessionStart);
    }

    pub fn pause_remote(&mut self, local: bool) {
        if !matches!(self.stage, Stage::Remote) {
            return;
        }
        self.stop_input();
        self.stage = Stage::Paused;
        if let Some(control) = &mut self.control {
            control.paused = true;
            if let Some(target) = &control.target {
                if let Some(session) = self.sessions.get_mut(target) {
                    session.paused_at = Some(now_ms());
                }
            }
        }
        if local {
            self.broadcast(WireMessage::SessionPause);
        }
        self.arm_edges();
    }

    pub fn resume_remote(&mut self, local: bool) {
        if !matches!(self.stage, Stage::Paused) {
            return;
        }
        self.stage = Stage::Remote;
        if let Some(control) = &mut self.control {
            control.paused = false;
            if let Some(target) = &control.target {
                if let Some(session) = self.sessions.get_mut(target) {
                    session.paused_at = None;
                }
            }
        }
        if local {
            self.broadcast(WireMessage::SessionResume);
        }
        self.arm_edges();
    }

    pub fn end_session(&mut self) {
        if matches!(self.stage, Stage::Remote | Stage::Paused) {
            self.stop_input();
            self.broadcast(WireMessage::SessionEnd);
            self.pending.retain(|item| item != "session");
            self.go_ready();
        } else if matches!(self.stage, Stage::Ready | Stage::Reconnecting | Stage::Error { .. }) {
            self.close_all();
            self.auto_connect = false;
            self.go_searching();
            self.set_notice_key("info", "notice.disconnected", Vec::new(), "Disconnesso.");
        }
    }

    fn retry_now(&mut self) {
        if matches!(self.stage, Stage::Error { .. }) {
            self.auto_connect = true;
            let peers: Vec<String> = self.store.peers.iter().map(|p| p.device_id.clone()).collect();
            for peer_id in peers {
                self.reconnects.insert(
                    peer_id,
                    ReconnectState {
                        attempt: 0,
                        max_attempts: MAX_RECONNECT_ATTEMPTS,
                        next_at: Instant::now(),
                    },
                );
            }
            self.go_ready();
            return;
        }
        for reconnect in self.reconnects.values_mut() {
            reconnect.attempt = 0;
            reconnect.next_at = Instant::now();
        }
    }

    async fn update_settings(&mut self, patch: SettingsPatchInput) {
        if let Some(name) = patch.device_name {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                self.set_notice_key("error", "notice.nameRequired", Vec::new(), "Inserisci un nome per il dispositivo.");
                return;
            }
            if trimmed.chars().count() > 40 {
                self.set_notice_key("error", "notice.nameTooLong", Vec::new(), "Il nome può contenere al massimo 40 caratteri.");
                return;
            }
            if trimmed != self.store.settings.device_name {
                self.store.settings.device_name = trimmed.to_string();
                if let Ok(mut shared) = self.shared_name.write() {
                    *shared = trimmed.to_string();
                }
                let _ = self.store.save(&self.dir);
                self.restart_discovery().await;
            }
        }
        if let Some(clipboard_sync) = patch.clipboard_sync {
            self.store.settings.clipboard_sync = clipboard_sync;
            let _ = self.store.save(&self.dir);
            self.broadcast(WireMessage::ClipboardPref {
                enabled: clipboard_sync,
            });
        }
        if let Some(launch_at_login) = patch.launch_at_login {
            self.store.settings.launch_at_login = launch_at_login;
            let _ = self.store.save(&self.dir);
        }
        if let Some(gestures_enabled) = patch.gestures_enabled {
            self.store.settings.gestures_enabled = gestures_enabled;
            let _ = self.store.save(&self.dir);
            crate::platform::set_gestures_enabled(gestures_enabled);
        }
        if let Some(language) = patch.language {
            let normalized = crate::settings::normalize_language(&language);
            if normalized != self.store.settings.language {
                self.store.settings.language = normalized.clone();
                let _ = self.store.save(&self.dir);
                crate::refresh_tray_language(&self.app, &normalized);
            }
        }
    }

    pub fn handle_clipboard_local(&mut self, text: String, hash: u64) -> bool {
        if !self.store.settings.clipboard_sync || self.conns.is_empty() {
            return false;
        }
        if !matches!(self.stage, Stage::Ready | Stage::Remote) {
            return false;
        }
        if hash == self.last_sent_hash || hash == self.last_received_hash {
            return false;
        }
        self.last_sent_hash = hash;
        self.broadcast(WireMessage::Clipboard { text });
        false
    }

    #[cfg(debug_assertions)]
    async fn e2e_step(&mut self) {
        if self.pairing.is_none() {
            let candidate = self
                .discovered
                .keys()
                .find(|id| !self.store.has_peer(id) && !self.dialing.contains(*id))
                .cloned();
            if let Some(id) = candidate {
                self.command_pair_with(id).await;
            }
        }
        match &self.stage {
            Stage::Pairing => {
                let pending = self
                    .pairing
                    .as_ref()
                    .filter(|pairing| !pairing.local_confirmed)
                    .map(|pairing| pairing.invite_id.clone());
                if let Some(invite_id) = pending {
                    self.command_respond_pairing(invite_id, "confirm".to_string());
                }
            }
            Stage::Ready if !self.pending.iter().any(|item| item == "session") => {
                let ids: Vec<String> = self.store.peers.iter().filter(|peer| !peer.allow_control).map(|peer| peer.device_id.clone()).collect();
                for id in ids {
                    self.allow_control(&id);
                }
                self.start_remote();
            }
            _ => {}
        }
    }

    async fn handle_tick(&mut self) -> bool {
        #[cfg(debug_assertions)]
        if self.e2e_auto {
            self.e2e_step().await;
        }
        let mut changed = false;
        let now = Instant::now();

        // Per-connection liveness.
        let stale: Vec<String> = self
            .conns
            .iter()
            .filter(|(_, conn)| now.duration_since(conn.last_rx) > Duration::from_secs(12))
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale {
            let conn_id = self.conns.get(&id).map(|conn| conn.id).unwrap_or(0);
            if self.handle_disconnect(conn_id, "timeout di rete".to_string()).await {
                changed = true;
            }
        }
        if !self.conns.is_empty() && now.duration_since(self.last_ping) > Duration::from_secs(3) {
            self.last_ping = now;
            let nonce = now_ms();
            for conn in self.conns.values_mut() {
                conn.probe = Some((nonce, now));
                let _ = conn.writer.send(WireMessage::Ping { nonce });
            }
        }

        let permission_interval = if matches!(self.stage, Stage::Permissions { .. }) {
            Duration::from_secs(1)
        } else if matches!(self.stage, Stage::Remote | Stage::Paused) {
            Duration::from_secs(12)
        } else {
            Duration::from_secs(5)
        };
        if now.duration_since(self.last_permission_check) > permission_interval {
            self.last_permission_check = now;
            let permissions = permissions_view();
            if permissions != self.permissions {
                self.permissions = permissions;
                changed = true;
                for id in self.session_conn_ids() {
                    self.send_permissions_to(&id);
                }
                if let Stage::Permissions { resume, .. } = &self.stage {
                    if permissions.all_granted() {
                        self.complete_permissions();
                    } else {
                        let resume = *resume;
                        self.stage = Stage::Permissions {
                            missing: permissions.missing(),
                            resume,
                        };
                    }
                }
            }
        }

        if let Some(pairing) = &self.pairing {
            if now_ms() >= pairing.expires_at {
                self.pairing = None;
                self.close_pairing_connection();
                self.go_ready();
                self.set_notice_key(
                    "warning",
                    "notice.pairingExpired",
                    Vec::new(),
                    "Il codice di associazione è scaduto. Avvia una nuova associazione.",
                );
                changed = true;
            }
        }

        if let InputMode::Entering { deadline } = self.input {
            if now >= deadline {
                record("enter timeout; abort sent");
                // A late grant would otherwise leave the receiver stuck in Receiving.
                if let Some(target) = self.control.as_ref().and_then(|c| c.target.as_deref()) {
                    self.send_to(target, WireMessage::Abort);
                }
                self.stop_input();
                if let Some(control) = &mut self.control {
                    control.release_input_target();
                }
                self.arm_edges();
                self.set_notice_key(
                    "warning",
                    "notice.peerNotResponding",
                    Vec::new(),
                    "L'altro computer non ha risposto in tempo. Riprova.",
                );
                changed = true;
            }
        }

        if let Some(notice) = &self.notice {
            if let (Some(timeout), Some(created)) = (notice.timeout_ms, self.notice_at) {
                if now.duration_since(created) > Duration::from_millis(timeout) {
                    self.clear_notice();
                    changed = true;
                }
            }
        }

        let stale_peers: Vec<String> = self
            .discovered
            .iter()
            .filter(|(_, entry)| now.duration_since(entry.last_seen) > Duration::from_secs(8))
            .map(|(id, _)| id.clone())
            .collect();
        if !stale_peers.is_empty() {
            for id in stale_peers {
                self.discovered.remove(&id);
            }
            changed = true;
        }

        // Automatic reconnects, one state per paired peer.
        let due: Vec<String> = self
            .reconnects
            .iter()
            .filter(|(_, state)| now >= state.next_at)
            .map(|(id, _)| id.clone())
            .collect();
        for peer_id in due {
            let (attempt, max) = self
                .reconnects
                .get(&peer_id)
                .map(|state| (state.attempt + 1, state.max_attempts))
                .unwrap_or((1, MAX_RECONNECT_ATTEMPTS));
            if attempt > max {
                self.reconnects.remove(&peer_id);
                if self.conns.is_empty() && self.reconnects.is_empty() {
                    self.set_error(
                        "CONNECTION_FAILED",
                        "Non è stato possibile ristabilire il collegamento con l'altro computer.",
                        true,
                    );
                }
                changed = true;
                continue;
            }
            if let Some(state) = self.reconnects.get_mut(&peer_id) {
                state.attempt = attempt;
                state.next_at = now + RECONNECT_DELAY;
            }
            if !self.conns.contains_key(&peer_id)
                && !self.dialing.contains(&peer_id)
                && self.should_dial(&peer_id)
            {
                let addr = self.discovered.get(&peer_id).map(|entry| entry.addr);
                if let Some(addr) = addr {
                    self.dial_session(addr, peer_id.clone());
                }
            }
            changed = true;
        }

        changed
    }

    fn shutdown_cleanup(&mut self) {
        self.stop_input();
        self.close_all();
        if let Some(discovery) = self.discovery.take() {
            discovery.abort();
        }
        crate::platform::shutdown();
    }
}

pub fn permissions_view() -> PermissionsView {
    // Development-only escape hatch for automated loopback tests.
    if std::env::var("GLIDE_E2E_ASSUME_PERMISSIONS").ok().as_deref() == Some("1") {
        return PermissionsView {
            accessibility: true,
            input_monitoring: true,
            post_events: true,
        };
    }
    let permissions = crate::platform::permissions();
    PermissionsView {
        accessibility: permissions.accessibility,
        input_monitoring: permissions.input_monitoring,
        post_events: permissions.post_events,
    }
}

pub fn session_id(local_id: &str, peer_id: &str) -> String {
    let (first, second) = if local_id <= peer_id {
        (local_id, peer_id)
    } else {
        (peer_id, local_id)
    };
    format!(
        "{}-{}-{}",
        &first[..8.min(first.len())],
        &second[..8.min(second.len())],
        now_ms()
    )
}

pub fn initial_snapshot(
    identity: &Identity,
    store: &Store,
    model: &str,
    permissions: PermissionsView,
) -> Snapshot {
    let screen = crate::platform::screen_info();
    let monitors = sanitize_monitors(
        &crate::platform::monitors(),
        screen.width.max(1) as u32,
        screen.height.max(1) as u32,
    );
    Snapshot {
        schema_version: 2,
        revision: 0,
        phase: Phase::Loading,
        self_info: SelfInfo {
            device_id: identity.device_id.clone(),
            name: store.settings.device_name.clone(),
            model: model.to_string(),
            platform: local_platform(),
            screen_width: screen.width.max(1) as u32,
            screen_height: screen.height.max(1) as u32,
            monitors: monitor_views(&monitors),
            permissions,
        },
        settings: SettingsView {
            device_name: store.settings.device_name.clone(),
            clipboard_sync: store.settings.clipboard_sync,
            launch_at_login: store.settings.launch_at_login,
            gestures_enabled: store.settings.gestures_enabled,
            language: store.settings.language.clone(),
        },
        devices: Vec::new(),
        layout: Vec::new(),
        pending: Vec::new(),
        notice: None,
        version: env!("CARGO_PKG_VERSION").to_string(),
        updated_at: now_ms(),
    }
}

#[allow(dead_code)]
fn _keep_types_used(_: StoredPeer) {}

#[cfg(test)]
mod pointer_tests {
    use super::*;
    fn movement(conn_id:u64,dx:i32,dy:i32)->Event {
        Event::Message{conn_id,message:WireMessage::Move{dx,dy},_slot:None}
    }

    #[tokio::test]
    async fn burst_preserves_click_reversal_and_connection_order() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut queued = None;
        let mut first = movement(1,2,-3);
        tx.send(movement(1,5,-4)).unwrap();
        tx.send(Event::Message{conn_id:1,message:WireMessage::Button{button:0,down:true},_slot:None}).unwrap();
        tx.send(movement(1,2,0)).unwrap();
        tx.send(movement(1,-2,0)).unwrap();
        tx.send(movement(2,-2,0)).unwrap();
        drop(tx);
        assert_eq!(drain_motion(&mut first,&mut rx,&mut queued),1);
        assert!(matches!(first,Event::Message{message:WireMessage::Move{dx:7,dy:-7},..}));
        assert!(matches!(next_event(&mut rx,&mut queued).await,Some(Event::Message{message:WireMessage::Button{down:true,..},..})));
        for (id,x) in [(1,2),(1,-2),(2,-2)] {
            let mut item=next_event(&mut rx,&mut queued).await.unwrap();
            assert_eq!(drain_motion(&mut item,&mut rx,&mut queued),0);
            assert!(matches!(item,Event::Message{conn_id,message:WireMessage::Move{dx,..},..} if conn_id==id && dx==x));
        }
        assert!(next_event(&mut rx,&mut queued).await.is_none());
    }

    #[test]
    fn continuous_motion_does_not_starve_other_work() {
        let (tx,mut rx)=tokio::sync::mpsc::unbounded_channel();
        for _ in 0..31 { tx.send(movement(1,1,1)).unwrap(); }
        let mut first=movement(1,1,1);
        assert_eq!(drain_motion(&mut first,&mut rx,&mut None),15);
        assert_eq!(rx.len(),16);
        assert!(matches!(first,Event::Message{message:WireMessage::Move{dx:16,dy:16},..}));
    }
}
