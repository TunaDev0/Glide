//! Glide network layer: identity, pinned mutual TLS, framing and LAN discovery.

pub mod discovery;
pub mod identity;
pub mod tls;

pub use discovery::{is_allowed_source, spawn_discovery, DiscoveryConfig};
pub use identity::{default_data_dir, Identity};
pub use tls::{accept, connect, recv_frame, send_frame, Connection, ConnectionStream};
