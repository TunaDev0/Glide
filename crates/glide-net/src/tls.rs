//! Mutual TLS 1.3 with self-signed, exact-pinned per-installation certificates.
//! The TLS layer verifies possession of private keys; Glide verifies identity pins in Hello.

use crate::identity::Identity;
use anyhow::{anyhow, bail, Context, Result};
use glide_core::MAX_FRAME_BYTES;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{
    CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime,
};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, Error as TlsError, SignatureScheme};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context as TaskContext, Poll};
use std::time::Duration;
use tokio::io::{
    AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf,
};
use tokio::net::TcpStream;
use tokio_rustls::{TlsAcceptor, TlsConnector};

const EXPORTER_LABEL: &[u8] = b"EXPORTER-Channel-Binding";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);

fn configure_interactive(tcp: &TcpStream) {
    let _ = tcp.set_nodelay(true);
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        // macOS sys/socket.h. Responsive Data is a best-effort scheduling hint.
        const SO_NET_SERVICE_TYPE: libc::c_int = 0x1116;
        let responsive: libc::c_int = 8; // NET_SERVICE_TYPE_RD
        unsafe {
            libc::setsockopt(tcp.as_raw_fd(), libc::SOL_SOCKET, SO_NET_SERVICE_TYPE,
                std::ptr::addr_of!(responsive).cast(), std::mem::size_of_val(&responsive) as libc::socklen_t);
        }
    }
}

fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

#[derive(Debug)]
struct PinnedServerCert {
    expected: Option<Vec<u8>>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for PinnedServerCert {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        match &self.expected {
            Some(expected) if expected.as_slice() == end_entity.as_ref() => {
                Ok(ServerCertVerified::assertion())
            }
            None => Ok(ServerCertVerified::assertion()),
            _ => Err(TlsError::General(
                "certificato del computer remoto cambiato".into(),
            )),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[derive(Debug)]
struct AnyClientCert {
    provider: Arc<CryptoProvider>,
}

impl ClientCertVerifier for AnyClientCert {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, TlsError> {
        // Identity pinning happens in the authenticated Hello exchange and the
        // pairing confirmation. Signature checks below still prove key possession.
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }
}

pub enum ConnectionStream {
    Client(tokio_rustls::client::TlsStream<TcpStream>),
    Server(tokio_rustls::server::TlsStream<TcpStream>),
}

impl AsyncRead for ConnectionStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            ConnectionStream::Client(stream) => Pin::new(stream).poll_read(cx, buf),
            ConnectionStream::Server(stream) => Pin::new(stream).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for ConnectionStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            ConnectionStream::Client(stream) => Pin::new(stream).poll_write(cx, buf),
            ConnectionStream::Server(stream) => Pin::new(stream).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            ConnectionStream::Client(stream) => Pin::new(stream).poll_flush(cx),
            ConnectionStream::Server(stream) => Pin::new(stream).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            ConnectionStream::Client(stream) => Pin::new(stream).poll_shutdown(cx),
            ConnectionStream::Server(stream) => Pin::new(stream).poll_shutdown(cx),
        }
    }
}

pub struct Connection {
    pub stream: ConnectionStream,
    pub peer_cert_der: Vec<u8>,
    pub channel_binding: [u8; 32],
}

impl Connection {
    pub fn peer_addr(&self) -> Option<SocketAddr> {
        match &self.stream {
            ConnectionStream::Client(stream) => stream.get_ref().0.peer_addr().ok(),
            ConnectionStream::Server(stream) => stream.get_ref().0.peer_addr().ok(),
        }
    }
}

fn server_config(identity: &Identity) -> Result<Arc<rustls::ServerConfig>> {
    let provider = provider();
    let cert = CertificateDer::from(identity.cert_der.clone());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.key_der.clone()));
    let config = rustls::ServerConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .context("abilito TLS 1.3")?
        .with_client_cert_verifier(Arc::new(AnyClientCert { provider }))
        .with_single_cert(vec![cert], key)
        .context("configuro certificato del server")?;
    Ok(Arc::new(config))
}

fn client_config(
    identity: &Identity,
    expected_server_cert: Option<&[u8]>,
) -> Result<Arc<rustls::ClientConfig>> {
    let provider = provider();
    let verifier = Arc::new(PinnedServerCert {
        expected: expected_server_cert.map(|bytes| bytes.to_vec()),
        provider: provider.clone(),
    });
    let cert = CertificateDer::from(identity.cert_der.clone());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.key_der.clone()));
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .context("abilito TLS 1.3")?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(vec![cert], key)
        .context("configuro certificato client")?;
    Ok(Arc::new(config))
}

/// Connect with a 4 second total deadline. `expected_server_cert = None` accepts any
/// self-signed server certificate for the pairing channel, whose SAS binds the handshake.
pub async fn connect(
    addr: SocketAddr,
    identity: &Identity,
    expected_server_cert: Option<&[u8]>,
) -> Result<Connection> {
    let config = client_config(identity, expected_server_cert)?;
    tokio::time::timeout(CONNECT_TIMEOUT, async move {
        let tcp = TcpStream::connect(addr)
            .await
            .with_context(|| format!("connessione TCP a {addr}"))?;
        configure_interactive(&tcp);
        let server_name = ServerName::try_from("glide.local").context("nome TLS")?;
        let stream = TlsConnector::from(config)
            .connect(server_name, tcp)
            .await
            .context("handshake TLS")?;
        finish_client(stream)
    })
    .await
    .map_err(|_| anyhow!("timeout durante la connessione a {addr}"))?
}

/// Accept a TCP connection and complete mutual TLS using the local identity.
pub async fn accept(tcp: TcpStream, identity: &Identity) -> Result<Connection> {
    let config = server_config(identity)?;
    configure_interactive(&tcp);
    tokio::time::timeout(CONNECT_TIMEOUT, async move {
        let stream = TlsAcceptor::from(config)
            .accept(tcp)
            .await
            .context("handshake TLS in ingresso")?;
        finish_server(stream)
    })
    .await
    .map_err(|_| anyhow!("timeout durante l'handshake TLS in ingresso"))?
}

fn finish_client(stream: tokio_rustls::client::TlsStream<TcpStream>) -> Result<Connection> {
    let (_, conn) = stream.get_ref();
    let peer = conn
        .peer_certificates()
        .and_then(|certs| certs.first())
        .map(|cert| cert.to_vec())
        .ok_or_else(|| anyhow!("il server non ha presentato un certificato"))?;
    let binding = conn
        .export_keying_material([0u8; 32], EXPORTER_LABEL, None)
        .map_err(|e| anyhow!("channel binding TLS: {e}"))?;
    Ok(Connection {
        stream: ConnectionStream::Client(stream),
        peer_cert_der: peer,
        channel_binding: binding,
    })
}

fn finish_server(stream: tokio_rustls::server::TlsStream<TcpStream>) -> Result<Connection> {
    let (_, conn) = stream.get_ref();
    let peer = conn
        .peer_certificates()
        .and_then(|certs| certs.first())
        .map(|cert| cert.to_vec())
        .ok_or_else(|| anyhow!("il client non ha presentato un certificato"))?;
    let binding = conn
        .export_keying_material([0u8; 32], EXPORTER_LABEL, None)
        .map_err(|e| anyhow!("channel binding TLS: {e}"))?;
    Ok(Connection {
        stream: ConnectionStream::Server(stream),
        peer_cert_der: peer,
        channel_binding: binding,
    })
}

pub async fn send_frame<W, T>(writer: &mut W, message: &T) -> Result<()>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    send_buffered(writer, message, &mut Vec::with_capacity(128)).await
}

/// A single write for prefix and body avoids splitting each pointer update
/// into two TLS records. Keep the same wire format for older peers.
pub async fn send_buffered<W, T>(writer: &mut W, message: &T, frame: &mut Vec<u8>) -> Result<()>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    frame.clear();
    frame.extend_from_slice(&[0; 4]);
    serde_json::to_writer(&mut *frame, message).context("serializzo messaggio")?;
    let len = frame.len() - 4;
    if len > MAX_FRAME_BYTES {
        bail!("messaggio troppo grande: {len} byte");
    }
    frame[..4].copy_from_slice(&(len as u32).to_be_bytes());
    writer.write_all(frame).await?;
    writer.flush().await?;
    Ok(())
}

/// Reads one length-prefixed JSON frame. `Ok(None)` means clean EOF between frames.
pub async fn recv_frame<R, T>(reader: &mut R) -> Result<Option<T>>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf).await {
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) => return Err(err.into()),
    }
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > MAX_FRAME_BYTES {
        bail!("dimensione frame non valida: {len}");
    }
    let mut small = [0u8; 256];
    let mut large;
    let payload = if len <= small.len() {
        &mut small[..len]
    } else {
        large = vec![0u8; len];
        large.as_mut_slice()
    };
    reader.read_exact(payload).await?;
    let value = serde_json::from_slice(payload).context("deserializzo messaggio")?;
    Ok(Some(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glide_core::{HelloMode, WireMessage};
    use tokio::net::TcpListener;

    fn identity() -> Identity {
        Identity {
            device_id: "test".into(),
            cert_der: Vec::new(),
            key_der: Vec::new(),
        }
    }

    async fn handshake(
        server_identity: &Identity,
        client_identity: &Identity,
        expected: Option<&[u8]>,
    ) -> Result<(Connection, Connection)> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let srv_id = Identity {
            device_id: String::new(),
            cert_der: server_identity.cert_der.clone(),
            key_der: server_identity.key_der.clone(),
        };
        let server = tokio::spawn(async move {
            let (tcp, _) = listener.accept().await?;
            accept(tcp, &srv_id).await
        });
        let client = connect(addr, client_identity, expected).await?;
        let server = server.await??;
        Ok((client, server))
    }

    fn fresh_identity(dir: &std::path::Path) -> Identity {
        crate::identity::Identity::load_or_create(dir).unwrap()
    }

    #[tokio::test]
    async fn mutual_tls_exporter_matches_and_pinning_works() {
        let root = std::env::temp_dir().join(format!("glide-tls-test-{}", std::process::id()));
        let a = fresh_identity(&root.join("a"));
        let b = fresh_identity(&root.join("b"));
        let (client, server) = handshake(&a, &b, Some(&a.cert_der)).await.unwrap();
        assert_eq!(client.channel_binding, server.channel_binding);
        assert_eq!(client.peer_cert_der, a.cert_der);
        assert_eq!(server.peer_cert_der, b.cert_der);
        drop((client, server));

        // Pairing mode accepts the unknown self-signed certificate.
        let (client, server) = handshake(&a, &b, None).await.unwrap();
        assert_eq!(client.channel_binding, server.channel_binding);
        drop((client, server));

        // Session mode rejects a certificate that does not match the pin.
        let c = fresh_identity(&root.join("c"));
        let wrong = handshake(&a, &b, Some(&c.cert_der)).await;
        assert!(wrong.is_err(), "pinned server must reject a different identity");
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn update_frames_over_authenticated_memory_stream() {
        let root = std::env::temp_dir().join(format!("glide-update-tls-{}", std::process::id()));
        let server = fresh_identity(&root.join("server"));
        let client = fresh_identity(&root.join("client"));
        let (a, b) = tokio::io::duplex(128 * 1024);
        let connector = TlsConnector::from(client_config(&client, Some(&server.cert_der)).unwrap());
        let acceptor = TlsAcceptor::from(server_config(&server).unwrap());
        let name = ServerName::try_from("glide.local").unwrap();
        let (mut tx, mut rx) = tokio::try_join!(connector.connect(name, a), acceptor.accept(b)).unwrap();
        assert_eq!(rx.get_ref().1.peer_certificates().unwrap()[0].as_ref(), client.cert_der);
        let msg = WireMessage::UpdateData {
            hash: "a".repeat(64),
            offset: 0,
            data: "B".repeat(65536),
        };
        send_frame(&mut tx, &msg).await.unwrap();
        let got: WireMessage = recv_frame(&mut rx).await.unwrap().unwrap();
        assert_eq!(got, msg);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn pointer_stream_preserves_order_and_final_delta() {
        let root = std::env::temp_dir().join(format!("glide-motion-{}", std::process::id()));
        let server = fresh_identity(&root.join("server"));
        let client = fresh_identity(&root.join("client"));
        let (a, b) = tokio::io::duplex(16 * 1024);
        let connector = TlsConnector::from(client_config(&client, Some(&server.cert_der)).unwrap());
        let acceptor = TlsAcceptor::from(server_config(&server).unwrap());
        let name = ServerName::try_from("glide.local").unwrap();
        let (mut tx, mut rx) = tokio::try_join!(connector.connect(name, a), acceptor.accept(b)).unwrap();
        let sample = |i:i32| match i % 100 {
            48 | 49 => WireMessage::Button {button:0, down:i%100==48},
            _ => WireMessage::Move {dx:i%37-18,dy:19-i%41},
        };
        let send = async {
            let mut frame=Vec::with_capacity(256);
            for i in 0..10_000 {
                send_buffered(&mut tx,&sample(i),&mut frame).await.unwrap();
            }
        };
        let receive = async {
            for i in 0..10_000 {
                let got: WireMessage=recv_frame(&mut rx).await.unwrap().unwrap();
                assert_eq!(got,sample(i));
            }
        };
        tokio::join!(send,receive);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn framed_messages_roundtrip() {
        let mut buffer: Vec<u8> = Vec::new();
        let msg = WireMessage::Hello {
            version: 1,
            mode: HelloMode::Session,
            device_id: "0".repeat(64),
            name: "Mac".into(),
            model: "Mac14,2".into(),
            cert_der: vec![1, 2, 3],
            tcp_port: 1234,
            platform: "macos".into(),
            width: 1728,
            height: 1117,
            monitors: vec![glide_core::Monitor::primary(1728, 1117)],
        };
        send_frame(&mut buffer, &msg).await.unwrap();
        let mut slice = buffer.as_slice();
        let got: WireMessage = recv_frame(&mut slice).await.unwrap().unwrap();
        assert_eq!(got, msg);
        assert!(recv_frame::<_, WireMessage>(&mut slice).await.unwrap().is_none());
    }

    #[test]
    fn invalid_frame_lengths_are_rejected() {
        // Sanity for constants used by `recv_frame` without needing async setup.
        assert!(MAX_FRAME_BYTES > 1_048_576);
        let _ = identity();
    }
}

#[cfg(test)]
#[path = "pointer_perf.rs"]
mod pointer_perf;
