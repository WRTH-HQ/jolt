use futures_util::{SinkExt, StreamExt};
use std::time::Instant;
use tokio::net::TcpListener;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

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


async fn bench_ws() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv_handle = tokio::spawn(async move {
        if let Ok((stream, _)) = listener.accept().await {
            let mut ws = accept_async(stream).await.unwrap();
            while let Some(Ok(msg)) = ws.next().await {
                if msg.is_text() || msg.is_binary() {
                    if ws.send(msg).await.is_err() {
                        break;
                    }
                } else if msg.is_close() {
                    break;
                }
            }
        }
    });

    let (mut ws, _) = connect_async(format!("ws://{}/ws", addr)).await.unwrap();
    let payload = "0123456789abcdef".repeat(16);

    for _ in 0..50 {
        ws.send(Message::Text(payload.clone())).await.unwrap();
        let _ = ws.next().await;
    }

    let total = 2000;
    let mut errors = 0;
    let mut dropped = 0;
    let mut lats = Vec::with_capacity(total);
    let t_start = Instant::now();
    for i in 0..total {
        let t0 = Instant::now();
        if ws.send(Message::Text(payload.clone())).await.is_err() {
            dropped += 1;
            errors += total - i;
            break;
        }
        let reply = ws.next().await;
        lats.push(t0.elapsed().as_secs_f64() * 1e6);
        match reply {
            Some(Ok(Message::Text(t))) => {
                if t.len() != 256 {
                    errors += 1;
                }
            }
            _ => {
                dropped += 1;
                errors += total - i;
                break;
            }
        }
    }
    let elapsed_ms = t_start.elapsed().as_secs_f64() * 1e3;
    let _ = ws.close(None).await;
    let _ = srv_handle.await;
    print_latency("ws", total, errors, dropped, elapsed_ms, &mut lats);
}


#[tokio::main]
async fn main() {
    bench_ws().await;
}
