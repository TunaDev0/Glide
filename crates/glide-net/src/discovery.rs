//! LAN autodiscovery over UDP broadcast. No configuration, no external server.
//! Every running Glide instance announces itself once per second and listens on the
//! same port. The packet only advertises identity and TCP port; it grants no access.

use anyhow::{Context, Result};
use glide_core::{DiscoveredPeer, DiscoveryPacket, DEFAULT_DISCOVERY_PORT, DISCOVERY_MAGIC, PROTOCOL_VERSION};
use socket2::{Domain, Protocol, Socket, Type};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::mpsc::UnboundedSender;

pub struct DiscoveryConfig {
    pub port: u16,
    pub allow_loopback: bool,
    pub interval: Duration,
}

impl Default for DiscoveryConfig {
    fn default() -> Self {
        Self {
            port: std::env::var("GLIDE_DISCOVERY_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(DEFAULT_DISCOVERY_PORT),
            allow_loopback: std::env::var("GLIDE_ALLOW_LOOPBACK").ok().as_deref() == Some("1"),
            interval: Duration::from_secs(1),
        }
    }
}

fn bind_udp(port: u16) -> Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
        .context("creo socket discovery")?;
    socket.set_reuse_address(true)?;
    #[cfg(unix)]
    {
        let _ = socket.set_reuse_port(true);
    }
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    socket
        .bind(&SocketAddr::from(([0, 0, 0, 0], port)).into())
        .with_context(|| format!("porta discovery UDP {port} occupata"))?;
    Ok(UdpSocket::from_std(socket.into())?)
}

pub fn broadcast_targets(port: u16, allow_loopback: bool) -> Vec<SocketAddr> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut push = |ip: Ipv4Addr| {
        if seen.insert(ip) {
            out.push(SocketAddr::V4(SocketAddrV4::new(ip, port)));
        }
    };
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for iface in interfaces {
            if iface.is_loopback() {
                continue;
            }
            if let if_addrs::IfAddr::V4(v4) = iface.addr {
                if v4.ip.is_unspecified() || v4.ip.is_link_local() && v4.broadcast.is_none() {
                    continue;
                }
                if let Some(broadcast) = v4.broadcast {
                    push(broadcast);
                }
            }
        }
    }
    // Fallback for networks where interface enumeration does not expose a broadcast address.
    push(Ipv4Addr::BROADCAST);
    if allow_loopback {
        push(Ipv4Addr::LOCALHOST);
    }
    out
}

pub fn is_allowed_source(ip: IpAddr, allow_loopback: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_private()
                || v4.is_link_local()
                || (allow_loopback && v4.is_loopback())
                || (v4.octets()[0] == 100 && (64..=127).contains(&v4.octets()[1]))
        }
        IpAddr::V6(_) => false,
    }
}

pub fn encode_packet(packet: &DiscoveryPacket) -> Vec<u8> {
    serde_json::to_vec(packet).unwrap_or_default()
}

pub fn decode_packet(bytes: &[u8]) -> Option<DiscoveryPacket> {
    let packet: DiscoveryPacket = serde_json::from_slice(bytes).ok()?;
    packet.is_valid().then_some(packet)
}

/// Starts the discovery loop. Fatal socket/bind errors are returned before spawning.
/// Transient send errors are ignored per interface; receive continues.
pub async fn spawn_discovery(
    local: DiscoveryPacket,
    config: DiscoveryConfig,
    peer_tx: UnboundedSender<DiscoveredPeer>,
) -> Result<tokio::task::JoinHandle<()>> {
    let socket = Arc::new(bind_udp(config.port)?);
    let packet_bytes = Arc::new(encode_packet(&local));
    Ok(tokio::spawn(async move {
        let mut ticker = tokio::time::interval(config.interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut buf = [0u8; 2048];
        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    let targets = broadcast_targets(config.port, config.allow_loopback);
                    for target in targets {
                        let _ = socket.send_to(&packet_bytes, target).await;
                    }
                }
                result = socket.recv_from(&mut buf) => {
                    let Ok((len, src)) = result else { continue };
                    if !is_allowed_source(src.ip(), config.allow_loopback) {
                        continue;
                    }
                    let Some(packet) = decode_packet(&buf[..len]) else { continue };
                    if packet.device_id == local.device_id {
                        continue;
                    }
                    let addr = SocketAddr::new(src.ip(), packet.tcp_port);
                    let _ = peer_tx.send(DiscoveredPeer {
                        device_id: packet.device_id,
                        name: packet.name,
                        platform: packet.platform,
                        width: packet.width,
                        height: packet.height,
                        monitors: packet.monitors,
                        addr,
                    });
                }
            }
        }
    }))
}

pub fn local_packet(
    device_id: &str,
    name: &str,
    tcp_port: u16,
    width: u32,
    height: u32,
    monitors: Vec<glide_core::Monitor>,
) -> DiscoveryPacket {
    DiscoveryPacket {
        magic: DISCOVERY_MAGIC.to_string(),
        protocol: PROTOCOL_VERSION,
        device_id: device_id.to_string(),
        name: if name.is_empty() { "Mac".to_string() } else { name.to_string() },
        tcp_port,
        platform: std::env::var("GLIDE_PLATFORM_OVERRIDE")
            .unwrap_or_else(|_| glide_core::default_platform()),
        width,
        height,
        monitors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_roundtrip_and_rejects_garbage() {
        let packet = local_packet(&"a".repeat(64), "Mac di prova", 5000, 1728, 1117, Vec::new());
        let bytes = encode_packet(&packet);
        assert_eq!(decode_packet(&bytes), Some(packet));
        assert!(decode_packet(b"not json").is_none());
        assert!(decode_packet(br#"{"magic":"other"}"#).is_none());
        // A packet from an older build without screen dimensions is still accepted.
        let legacy = br#"{"magic":"glide-discover-v1","protocol":3,"device_id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","name":"Vecchio Mac","tcp_port":5000,"platform":"macos"}"#;
        let decoded = decode_packet(legacy).expect("legacy discovery packet");
        assert_eq!((decoded.width, decoded.height), (0, 0));
        assert!(decoded.monitors.is_empty());
    }

    #[test]
    fn source_filter_only_accepts_lan() {
        assert!(is_allowed_source("192.168.1.20".parse().unwrap(), false));
        assert!(is_allowed_source("10.0.0.2".parse().unwrap(), false));
        assert!(is_allowed_source("169.254.10.2".parse().unwrap(), false));
        assert!(!is_allowed_source("8.8.8.8".parse().unwrap(), false));
        assert!(!is_allowed_source("127.0.0.1".parse().unwrap(), false));
        assert!(is_allowed_source("127.0.0.1".parse().unwrap(), true));
    }

    #[test]
    fn broadcast_targets_include_loopback_only_when_requested() {
        let without = broadcast_targets(47821, false);
        let with = broadcast_targets(47821, true);
        assert!(with.contains(&"127.0.0.1:47821".parse().unwrap()));
        assert!(!without.contains(&"127.0.0.1:47821".parse().unwrap()));
    }
}
