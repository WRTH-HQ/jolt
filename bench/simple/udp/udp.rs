use std::time::Instant;
use tokio::net::UdpSocket;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn pct(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (((sorted.len() - 1) as f64) * p).floor() as usize;
    sorted[idx]
}

fn print_latency(bench: &str, ops: usize, errors: usize, dropped: usize, elapsed_ms: f64, lats: &mut Vec<f64>) {
    lats.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let ops_sec = if elapsed_ms > 0.0 {
        (ops as f64) * 1000.0 / elapsed_ms
    } else {
        0.0
    };
    println!(
        "{{\"bench\":\"{}\",\"ops\":{},\"errors\":{},\"dropped\":{},\"elapsed_ms\":{},\"ops_per_sec\":{},\"p50_us\":{},\"p95_us\":{},\"p99_us\":{}}}",
        bench,
        ops,
        errors,
        dropped,
        round2(elapsed_ms),
        round2(ops_sec),
        round2(pct(lats, 0.50)),
        round2(pct(lats, 0.95)),
        round2(pct(lats, 0.99)),
    );
}


async fn bench_udp() {
    let srv = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let addr = srv.local_addr().unwrap();
    let total = 5000usize;
    let warmup = 50usize;
    let srv_handle = tokio::spawn(async move {
        let mut buf = [0u8; 1024];
        for _ in 0..(total + warmup) {
            let Ok((n, peer)) = srv.recv_from(&mut buf).await else {
                break;
            };
            let _ = srv.send_to(&buf[..n], peer).await;
        }
    });

    let cli = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    cli.connect(addr).await.unwrap();
    let payload = "0123456789abcdef".repeat(4);
    let mut buf = [0u8; 1024];

    for _ in 0..warmup {
        cli.send(payload.as_bytes()).await.unwrap();
        let _ = cli.recv(&mut buf).await.unwrap();
    }

    let mut errors = 0;
    let mut dropped = 0;
    let mut lats = Vec::with_capacity(total);
    let t_start = Instant::now();
    for _ in 0..total {
        let t0 = Instant::now();
        if cli.send(payload.as_bytes()).await.is_err() {
            dropped += 1;
            errors += 1;
            continue;
        }
        let r = cli.recv(&mut buf).await;
        lats.push(t0.elapsed().as_secs_f64() * 1e6);
        match r {
            Ok(n) => {
                if n != 64 {
                    errors += 1;
                }
            }
            Err(_) => {
                dropped += 1;
                errors += 1;
            }
        }
    }
    let elapsed_ms = t_start.elapsed().as_secs_f64() * 1e3;
    let _ = srv_handle.await;
    print_latency("udp", total, errors, dropped, elapsed_ms, &mut lats);
}


#[tokio::main]
async fn main() {
    bench_udp().await;
}
