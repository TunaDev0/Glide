//! Serializable UI contract. One full snapshot per revision, mirrored in
//! `src/lib/types.ts`. Includes the shared desk layout.

use serde::Serialize;

pub const SNAPSHOT_EVENT: &str = "glide://snapshot";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PermissionsView {
    pub accessibility: bool,
    pub input_monitoring: bool,
    pub post_events: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionKind {
    Accessibility,
    InputMonitoring,
    PostEvents,
}

impl PermissionKind {
    pub fn key(self) -> &'static str {
        match self {
            PermissionKind::Accessibility => "accessibility",
            PermissionKind::InputMonitoring => "inputMonitoring",
            PermissionKind::PostEvents => "postEvents",
        }
    }
}

impl PermissionsView {
    pub fn all_granted(self) -> bool {
        self.accessibility && self.input_monitoring && self.post_events
    }

    pub fn missing(self) -> Vec<PermissionKind> {
        let mut out = Vec::new();
        if !self.accessibility {
            out.push(PermissionKind::Accessibility);
        }
        if !self.input_monitoring {
            out.push(PermissionKind::InputMonitoring);
        }
        if !self.post_events {
            out.push(PermissionKind::PostEvents);
        }
        out
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSummary {
    pub device_id: String,
    pub name: String,
    pub model: String,
    #[serde(default = "default_platform_view")]
    pub platform: String,
}

fn default_platform_view() -> String {
    "macos".to_string()
}

impl DeviceSummary {
    pub fn is_windows(&self) -> bool {
        self.platform == "windows"
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorView {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub primary: bool,
}

impl From<glide_core::Monitor> for MonitorView {
    fn from(monitor: glide_core::Monitor) -> Self {
        Self {
            id: monitor.id,
            x: monitor.x,
            y: monitor.y,
            width: monitor.width,
            height: monitor.height,
            pixel_width: monitor.pixel_width,
            pixel_height: monitor.pixel_height,
            primary: monitor.primary,
        }
    }
}

/// Every display of a computer, in its own logical desktop coordinates.
pub fn monitor_views(monitors: &[glide_core::Monitor]) -> Vec<MonitorView> {
    monitors.iter().copied().map(MonitorView::from).collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfInfo {
    pub device_id: String,
    pub name: String,
    pub model: String,
    pub platform: String,
    pub screen_width: u32,
    pub screen_height: u32,
    pub monitors: Vec<MonitorView>,
    pub permissions: PermissionsView,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredDevice {
    pub device_id: String,
    pub name: String,
    pub model: String,
    pub platform: String,
    pub paired: bool,
    pub last_seen_at: u64,
    /// Logical screen size; 0 when not advertised by an older peer.
    pub screen_width: u32,
    pub screen_height: u32,
    /// Every display; empty on peers older than 1.2.
    pub monitors: Vec<MonitorView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedDeviceView {
    pub device_id: String,
    pub name: String,
    pub model: String,
    pub platform: String,
    pub paired_at: u64,
    pub last_seen_at: Option<u64>,
    pub reachable: bool,
    pub connected: bool,
    pub permissions: Option<PermissionsView>,
    pub reconnect: Option<ReconnectInfo>,
    pub screen_width: u32,
    pub screen_height: u32,
    pub monitors: Vec<MonitorView>,
    pub allow_control: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub device_name: String,
    pub clipboard_sync: bool,
    pub launch_at_login: bool,
    pub gestures_enabled: bool,
    /// "system", "it" or "en".
    pub language: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingInvite {
    pub invite_id: String,
    pub code: String,
    pub role: String,
    pub peer: DeviceSummary,
    pub created_at: u64,
    pub expires_at: u64,
    pub local_decision: String,
    pub peer_confirmed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconnectInfo {
    pub attempt: u32,
    pub max_attempts: u32,
    pub retry_at: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub session_id: String,
    pub role: String,
    pub peer: DeviceSummary,
    /// True while the pointer is physically inside this peer's screen.
    pub inside_peer: bool,
    pub connected_at: u64,
    pub stream_started_at: Option<u64>,
    pub paused_at: Option<u64>,
    pub quality: String,
    pub input_active: bool,
    pub reconnect: Option<ReconnectInfo>,
}

/// A tile on the desk: this computer or one of the paired peers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutDeviceView {
    pub device_id: String,
    pub name: String,
    pub platform: String,
    pub x: f64,
    pub y: f64,
    pub is_self: bool,
    pub connected: bool,
    pub screen_width: u32,
    pub screen_height: u32,
    pub monitors: Vec<MonitorView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub id: String,
    pub tone: String,
    /// Italian fallback text, also shown by older frontends.
    pub message: String,
    pub timeout_ms: Option<u64>,
    /// Localization key; `None` for untranslated dynamic messages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Values interpolated into `{0}`, `{1}`, ... in the localized message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlideError {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Phase {
    Loading,
    Searching {
        devices: Vec<DiscoveredDevice>,
        scanning: bool,
    },
    Pairing {
        invite: PairingInvite,
    },
    Permissions {
        missing: Vec<String>,
        resume: String,
    },
    Ready,
    Remote {
        session: SessionInfo,
    },
    Paused {
        session: SessionInfo,
    },
    Reconnecting {
        peers: Vec<PairedDeviceView>,
    },
    Error {
        error: GlideError,
        can_retry: bool,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub schema_version: u32,
    pub revision: u64,
    pub phase: Phase,
    #[serde(rename = "self")]
    pub self_info: SelfInfo,
    pub settings: SettingsView,
    /// Paired peers (0..=2), each with live connection state.
    pub devices: Vec<PairedDeviceView>,
    /// Every tile on the desk, this computer included.
    pub layout: Vec<LayoutDeviceView>,
    pub pending: Vec<String>,
    pub notice: Option<Notice>,
    pub version: String,
    pub updated_at: u64,
}

pub fn machine_model() -> String {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("sysctl")
            .args(["-n", "hw.model"])
            .output();
        if let Ok(out) = output {
            let model = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !model.is_empty() {
                return model;
            }
        }
        "Mac".to_string()
    }
    #[cfg(windows)]
    {
        std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC Windows".to_string())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        "Computer".to_string()
    }
}

pub fn local_platform() -> String {
    if let Ok(value) = std::env::var("GLIDE_PLATFORM_OVERRIDE") {
        return value;
    }
    glide_core::default_platform()
}

pub fn default_device_name() -> String {
    #[cfg(target_os = "macos")]
    let hostname = std::process::Command::new("scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .and_then(|out| {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            (!text.is_empty()).then_some(text)
        })
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_else(|| "Mac".to_string());
    #[cfg(windows)]
    let hostname = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC Windows".to_string());
    #[cfg(not(any(target_os = "macos", windows)))]
    let hostname = "Computer".to_string();
    if hostname.chars().count() > 40 {
        hostname.chars().take(40).collect()
    } else {
        hostname
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn notice_serialization_stays_backward_compatible() {
        let keyed = Notice {
            id: "n1".into(),
            tone: "info".into(),
            message: "Disposizione a triangolo ripristinata.".into(),
            timeout_ms: Some(7000),
            key: Some("notice.layoutReset".into()),
            params: Vec::new(),
        };
        let value = serde_json::to_value(&keyed).unwrap();
        assert_eq!(value["message"], "Disposizione a triangolo ripristinata.");
        assert_eq!(value["key"], "notice.layoutReset");
        assert!(value.get("params").is_none());

        let legacy = Notice {
            id: "n2".into(),
            tone: "warning".into(),
            message: "Testo non tradotto.".into(),
            timeout_ms: Some(7000),
            key: None,
            params: Vec::new(),
        };
        assert_eq!(
            serde_json::to_value(&legacy).unwrap(),
            json!({
                "id": "n2",
                "tone": "warning",
                "message": "Testo non tradotto.",
                "timeoutMs": 7000
            })
        );
    }
}
