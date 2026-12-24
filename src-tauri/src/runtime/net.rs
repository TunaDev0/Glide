//! TLS connection setup and per-connection reader/writer tasks.
//! Every connection is mutually authenticated; the application Hello binds the
//! TLS certificate to the advertised device id and, in session mode, to the pin.

use super::Event;
use glide_core::{
    is_device_id, sanitize_monitors, sha256_hex, HelloMode, Monitor, WireMessage, PROTOCOL_VERSION,
};
use glide_net::{Connection, ConnectionStream};
use glide_net::identity::Identity;
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::{AsyncRead, ReadHalf, WriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;

const MAX_PENDING_HANDSHAKES: usize = 32;
const MAX_PENDING_NETWORK_MESSAGES: usize = 64;
static NETWORK_MESSAGE_SLOTS: std::sync::LazyLock<Arc<tokio::sync::Semaphore>> =
    std::sync::LazyLock::new(|| Arc::new(tokio::sync::Semaphore::new(MAX_PENDING_NETWORK_MESSAGES)));
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct LocalHello {
    pub mode: HelloMode,
    pub device_id: String,
    pub name: Arc<RwLock<String>>,
    pub model: String,
    pub platform: String,
    pub width: u32,
    pub height: u32,
    pub monitors: Vec<Monitor>,
    pub cert_der: Vec<u8>,
    pub tcp_port: u16,
}

impl LocalHello {
    fn message(&self, mode: HelloMode) -> WireMessage {
        let name = self
            .name
            .read()
            .map(|value| value.clone())
            .unwrap_or_else(|_| "Mac".to_string());
        WireMessage::Hello {
            version: PROTOCOL_VERSION,
            mode,
            device_id: self.device_id.clone(),
            name,
            cert_der: self.cert_der.clone(),
            tcp_port: self.tcp_port,
            model: self.model.clone(),
            platform: self.platform.clone(),
            width: self.width,
            height: self.height,
            monitors: self.monitors.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HelloInfo {
    pub mode: HelloMode,
    pub device_id: String,
    pub name: String,
    pub model: String,
    pub platform: String,
    pub width: u32,
    pub height: u32,
    pub monitors: Vec<Monitor>,
    pub cert_der: Vec<u8>,
    pub tcp_port: u16,
    pub channel_binding: [u8; 32],
}

impl HelloInfo {
    pub fn summary(&self) -> crate::snapshot::DeviceSummary {
        crate::snapshot::DeviceSummary {
            device_id: self.device_id.clone(),
            name: self.name.clone(),
            model: if self.model.is_empty() {
                "Mac".to_string()
            } else {
                self.model.clone()
            },
            platform: self.platform.clone(),
        }
    }
}

pub struct Established {
    pub reader: ReadHalf<ConnectionStream>,
    pub writer: WriteHalf<ConnectionStream>,
    pub hello: HelloInfo,
    pub peer_cert_der: Vec<u8>,
    pub channel_binding: [u8; 32],
}

fn parse_hello(
    message: WireMessage,
    tls_cert: &[u8],
    channel_binding: [u8; 32],
    expected_mode: Option<HelloMode>,
) -> Result<HelloInfo, String> {
    let WireMessage::Hello {
        version,
        mode,
        device_id,
        name,
        cert_der,
        tcp_port,
        model,
        platform,
        width,
        height,
        monitors,
    } = message
    else {
        return Err("messaggio iniziale inatteso".to_string());
    };
    if version != PROTOCOL_VERSION {
        return Err(format!(
            "versione del protocollo non compatibile ({version})"
        ));
    }
    if let Some(expected) = expected_mode {
        if mode != expected {
            return Err("modalità di connessione inattesa".to_string());
        }
    }
    if !is_device_id(&device_id) || sha256_hex(&cert_der) != device_id {
        return Err("identità del computer remoto non valida".to_string());
    }
    if cert_der != tls_cert {
        return Err("il certificato dichiarato non corrisponde al TLS".to_string());
    }
    if name.trim().is_empty() || name.len() > 64 {
        return Err("nome del computer remoto non valido".to_string());
    }
    if tcp_port == 0 {
        return Err("porta di ascolto del computer remoto non valida".to_string());
    }
    Ok(HelloInfo {
        mode,
        device_id,
        name: name.trim().to_string(),
        model: model.chars().take(40).collect(),
        platform: if platform.is_empty() {
            "macos".to_string()
        } else {
            platform
        },
        width: width.min(100_000),
        height: height.min(100_000),
        monitors: sanitize_monitors(&monitors, width.min(100_000), height.min(100_000)),
        cert_der,
        tcp_port,
        channel_binding,
    })
}

async fn read_hello<R: AsyncRead + Unpin>(
    reader: &mut R,
    tls_cert: &[u8],
    channel_binding: [u8; 32],
    expected_mode: Option<HelloMode>,
) -> Result<HelloInfo, String> {
    let received = match tokio::time::timeout(
        HANDSHAKE_TIMEOUT,
        glide_net::recv_frame::<_, WireMessage>(reader),
    )
    .await
    {
        Ok(Ok(Some(message))) => message,
        Ok(Ok(None)) => return Err("connessione chiusa durante l'handshake".to_string()),
        Ok(Err(err)) => return Err(format!("handshake non riuscito: {err}")),
        Err(_) => return Err("timeout durante l'handshake".to_string()),
    };
    parse_hello(received, tls_cert, channel_binding, expected_mode)
}

pub async fn dial(
    addr: SocketAddr,
    identity: &Identity,
    local: &LocalHello,
    expected_server_cert: Option<Vec<u8>>,
) -> Result<Established, String> {
    let connection = glide_net::connect(addr, identity, expected_server_cert.as_deref())
        .await
        .map_err(|err| format!("impossibile connettersi a {addr}: {err}"))?;
    let Connection {
        stream,
        peer_cert_der,
        channel_binding,
    } = connection;
    let (mut reader, mut writer) = tokio::io::split(stream);
    glide_net::send_frame(&mut writer, &local.message(local.mode))
        .await
        .map_err(|err| format!("invio handshake: {err}"))?;
    let hello = read_hello(&mut reader, &peer_cert_der, channel_binding, Some(local.mode)).await?;
    if hello.device_id == local.device_id {
        return Err("connessione a se stesso rifiutata".to_string());
    }
    Ok(Established {
        reader,
        writer,
        hello,
        peer_cert_der,
        channel_binding,
    })
}

async fn accept_one(
    tcp: TcpStream,
    identity: &Identity,
    local: &LocalHello,
) -> Result<Established, String> {
    let connection = glide_net::accept(tcp, identity)
        .await
        .map_err(|err| format!("TLS in ingresso: {err}"))?;
    let Connection {
        stream,
        peer_cert_der,
        channel_binding,
    } = connection;
    let (mut reader, mut writer) = tokio::io::split(stream);
    let hello = read_hello(&mut reader, &peer_cert_der, channel_binding, None).await?;
    glide_net::send_frame(&mut writer, &local.message(hello.mode))
        .await
        .map_err(|err| format!("risposta handshake: {err}"))?;
    Ok(Established {
        reader,
        writer,
        hello,
        peer_cert_der,
        channel_binding,
    })
}

pub fn spawn_accept_loop(
    listener: TcpListener,
    identity: Identity,
    local: LocalHello,
    events: UnboundedSender<Event>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let slots = Arc::new(tokio::sync::Semaphore::new(MAX_PENDING_HANDSHAKES));
        loop {
            match listener.accept().await {
                Ok((tcp, addr)) => {
                    let allow_loopback =
                        std::env::var("GLIDE_ALLOW_LOOPBACK").ok().as_deref() == Some("1");
                    if !glide_net::is_allowed_source(addr.ip(), allow_loopback) {
                        continue;
                    }
                    let Ok(slot) = slots.clone().try_acquire_owned() else {
                        continue;
                    };
                    let identity = identity.clone();
                    let local = local.clone();
                    let events = events.clone();
                    tokio::spawn(async move {
                        match accept_one(tcp, &identity, &local).await {
                            Ok(established) => {
                                let _ = events.send(Event::Incoming { addr, established, _slot: slot });
                            }
                            Err(_) => {
                                let _ = events.send(Event::HandshakeFailed { _slot: slot });
                            }
                        }
                    });
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
            }
        }
    })
}

pub fn spawn_dial(
    addr: SocketAddr,
    identity: Identity,
    local: LocalHello,
    expected_server_cert: Option<Vec<u8>>,
    events: UnboundedSender<Event>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let result = dial(addr, &identity, &local, expected_server_cert).await;
        let _ = events.send(Event::DialResult {
            addr,
            mode: local.mode,
            result: result.map_err(|err| err.to_string()),
        });
    })
}

pub fn spawn_reader(
    conn_id: u64,
    mut reader: ReadHalf<ConnectionStream>,
    events: UnboundedSender<Event>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            match glide_net::recv_frame::<_, WireMessage>(&mut reader).await {
                Ok(Some(message)) => {
                    let Ok(slot) = NETWORK_MESSAGE_SLOTS.clone().acquire_owned().await else {
                        return;
                    };
                    if events.send(Event::Message { conn_id, message, _slot: Some(slot) }).is_err() {
                        return;
                    }
                }
                Ok(None) => {
                    let _ = events.send(Event::Disconnected {
                        conn_id,
                        reason: "connessione chiusa".to_string(),
                    });
                    return;
                }
                Err(err) => {
                    let _ = events.send(Event::Disconnected {
                        conn_id,
                        reason: err.to_string(),
                    });
                    return;
                }
            }
        }
    })
}

pub fn spawn_writer(
    conn_id: u64,
    mut writer: WriteHalf<ConnectionStream>,
    mut rx: UnboundedReceiver<WireMessage>,
    events: UnboundedSender<Event>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut frame = Vec::with_capacity(256);
        let mut pending: Option<WireMessage> = None;
        let mut moves = 0u32;
        let mut merged = 0u32;
        let mut max_write_us = 0u128;
        loop {
            let mut message = match pending.take() {
                Some(message) => message,
                None => match rx.recv().await {
                    Some(message) => message,
                    None => return,
                },
            };
            // Coalesce back-to-back motion: if the link or the peer slows down,
            // deltas merge instead of building a growing latency tail. Every other
            // message type keeps its exact order and payload.
            if let WireMessage::Move { dx, dy } = &mut message {
                moves += 1;
                // Bound each drain even for a continuously busy HID device.
                for _ in 0..32 {
                    let Ok(next) = rx.try_recv() else { break };
                    match next {
                        WireMessage::Move { dx: nx, dy: ny } => {
                            merged += 1;
                            *dx = dx.saturating_add(nx);
                            *dy = dy.saturating_add(ny);
                        }
                        other => {
                            pending = Some(other);
                            break;
                        }
                    }
                }
            }
            let started = std::time::Instant::now();
            let result = glide_net::tls::send_buffered(&mut writer, &message, &mut frame).await;
            if matches!(message, WireMessage::Move {..}) {
                max_write_us = max_write_us.max(started.elapsed().as_micros());
                if moves == 120 {
                    crate::diagnostics::record(format!(
                        "pointer tx conn={conn_id} frames={moves} merged={merged} max_write_us={max_write_us}"
                    ));
                    moves = 0;
                    merged = 0;
                    max_write_us = 0;
                }
            }
            if let Err(err) = result {
                let _ = events.send(Event::Disconnected {
                    conn_id,
                    reason: format!("invio non riuscito: {err}"),
                });
                return;
            }
        }
    })
}
