//! One API, two native bridges: macOS (CGEvents) and Windows (SendInput).
//! The runtime only sees this re-export, never the platform crate itself.

#[cfg(target_os = "macos")]
pub use glide_mac::*;

#[cfg(windows)]
pub use glide_win::*;
