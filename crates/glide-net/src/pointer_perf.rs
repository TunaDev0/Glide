//! Run with cargo test --release -p glide-net pointer_perf -- --ignored --nocapture
use super::*;
use glide_core::WireMessage;
use std::time::Instant;

fn stats(mut us: Vec<u128>) -> String {
    us.sort_unstable();
    let p = |n: usize| us[(us.len() * n).div_ceil(100) - 1];
    format!("p50={} p95={} p99={} max={}", p(50), p(95), p(99), p(100))
}

async fn pace<W, R>(mut writer: W, mut reader: R, kind: &str)
where
    W: AsyncWrite + Send + Unpin + 'static,
    R: AsyncRead + Unpin,
{
    for hz in [60u64, 125, 250, 500, 1000] {
        let n = hz * 3;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let sender = tokio::spawn(async move {
            let mut buf = Vec::with_capacity(256);
            while let Some(i) = rx.recv().await {
                let m = WireMessage::Move { dx: i, dy: -1 };
                send_buffered(&mut writer, &m, &mut buf).await.unwrap();
            }
            writer
        });
        let source = std::thread::spawn(move || {
            let mut times = Vec::with_capacity(n as usize);
            let epoch = Instant::now();
            for i in 0..n {
                let deadline = epoch + Duration::from_nanos(i * 1_000_000_000 / hz);
                std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
                times.push(Instant::now());
                tx.send(i as i32).unwrap();
            }
            times
        });
        let mut got = Vec::with_capacity(n as usize);
        for i in 0..n {
            let msg: WireMessage = recv_frame(&mut reader).await.unwrap().unwrap();
            got.push(Instant::now());
            assert_eq!(
                msg,
                WireMessage::Move {
                    dx: i as i32,
                    dy: -1
                }
            );
        }
        let sent = source.join().unwrap();
        writer = sender.await.unwrap();
        let delays = got
            .iter()
            .zip(&sent)
            .map(|(a, b)| a.duration_since(*b).as_micros())
            .collect();
        let gaps = got
            .windows(2)
            .map(|w| w[1].duration_since(w[0]).as_micros())
            .collect();
        let late = got
            .windows(2)
            .zip(sent.windows(2))
            .filter(|(g, s)| g[1] - g[0] > s[1] - s[0] + Duration::from_millis(4))
            .count();
        println!(
            "{kind} hz={hz} n={n} latency_us {} gap_us {} extra_gap_over_4ms={late}",
            stats(delays),
            stats(gaps)
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "paced performance measurement"]
async fn pointer_perf() {
    let dir = std::env::temp_dir().join(format!(
        "glide-perf-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let server = Identity::load_or_create(&dir.join("server")).unwrap();
    let client = Identity::load_or_create(&dir.join("client")).unwrap();
    let (a, b) = tokio::io::duplex(128 * 1024);
    let connector = TlsConnector::from(client_config(&client, Some(&server.cert_der)).unwrap());
    let acceptor = TlsAcceptor::from(server_config(&server).unwrap());
    let name = ServerName::try_from("glide.local").unwrap();
    let (tx, rx) = tokio::try_join!(connector.connect(name, a), acceptor.accept(b)).unwrap();
    pace(tx, rx, "memory").await;
    match tokio::net::TcpListener::bind("127.0.0.1:0").await {
        Ok(listener) => {
            let addr = listener.local_addr().unwrap();
            let serve = async {
                let (socket, _) = listener.accept().await?;
                accept(socket, &server).await
            };
            let (tx, rx) =
                tokio::try_join!(connect(addr, &client, Some(&server.cert_der)), serve).unwrap();
            pace(tx.stream, rx.stream, "tcp").await;
        }
        Err(e) => println!("TCP unavailable: {e}"),
    }
    std::fs::remove_dir_all(dir).unwrap();
}
