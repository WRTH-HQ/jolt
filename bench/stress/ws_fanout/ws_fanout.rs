use futures_util::{SinkExt, StreamExt};
use std::cmp::Ordering;
use std::time::Instant;
use tokio::net::TcpListener;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

fn pct(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f64 * p).floor() as usize]
}

fn print_latency_json(bench: &str, ops: usize, errors: usize, dropped: usize, elapsed_ms: f64, lats_us: &mut [f64]) {
    lats_us.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let ops_sec = if elapsed_ms > 0.0 { ops as f64 * 1000.0 / elapsed_ms } else { 0.0 };
    println!(
        "{{\"bench\":\"{}\",\"ops\":{},\"errors\":{},\"dropped\":{},\"elapsed_ms\":{:.2},\"ops_per_sec\":{:.2},\"p50_us\":{:.2},\"p95_us\":{:.2},\"p99_us\":{:.2},\"p999_us\":{:.2}}}",
        bench, ops, errors, dropped, elapsed_ms, ops_sec,
        pct(lats_us, 0.5), pct(lats_us, 0.95), pct(lats_us, 0.99), pct(lats_us, 0.999)
    );
}


async fn bench_stress_ws_fanout() {
    let clients = 100usize;
    let msgs_per_client = 80usize;
    let total = clients * msgs_per_client;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let srv_task = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else { break };
            let _ = stream.set_nodelay(true);
            tokio::spawn(async move {
                let Ok(mut ws) = accept_async(stream).await else { return };
                while let Some(Ok(msg)) = ws.next().await {
                    if msg.is_close() { break; }
                    if ws.send(msg).await.is_err() { break; }
                }
            });
        }
    });

    let url = format!("ws://{}/ws", addr);
    let mut sockets = Vec::with_capacity(clients);
    let mut connect_errors = 0usize;
    let mut connect_dropped = 0usize;
    for _ in 0..clients {
        match connect_async(&url).await {
            Ok((ws, _)) => sockets.push(Some(ws)),
            Err(_) => {
                connect_dropped += 1;
                connect_errors += msgs_per_client;
                sockets.push(None);
            }
        }
    }

    let t_start = Instant::now();
    let mut handles = Vec::with_capacity(clients);
    for (cid, ws_opt) in sockets.into_iter().enumerate() {
        handles.push(tokio::spawn(async move {
            let Some(mut ws) = ws_opt else {
                return (0usize, 0usize, Vec::new());
            };
            let payload = format!("fanout-client-{}-payload-0123456789abcdef", cid);
            let mut errors = 0usize;
            let mut dropped = 0usize;
            let mut lats = Vec::with_capacity(msgs_per_client);
            for i in 0..msgs_per_client {
                let t0 = Instant::now();
                if ws.send(Message::Text(payload.clone())).await.is_err() {
                    dropped += 1;
                    errors += msgs_per_client - i;
                    break;
                }
                let reply = ws.next().await;
                lats.push(t0.elapsed().as_secs_f64() * 1e6);
                match reply {
                    Some(Ok(Message::Text(t))) => {
                        if t != payload { errors += 1; }
                    }
                    _ => {
                        dropped += 1;
                        errors += msgs_per_client - i;
                        break;
                    }
                }
            }
            let _ = ws.close(None).await;
            (errors, dropped, lats)
        }));
    }
    let mut errors = connect_errors;
    let mut dropped = connect_dropped;
    let mut all_lats = Vec::with_capacity(total);
    for h in handles {
        let (e, d, l) = h.await.unwrap();
        errors += e;
        dropped += d;
        all_lats.extend(l);
    }
    let elapsed_ms = t_start.elapsed().as_secs_f64() * 1000.0;
    srv_task.abort();
    print_latency_json("stress_ws_fanout", total, errors, dropped, elapsed_ms, &mut all_lats);
}


#[tokio::main]
async fn main() {
    bench_stress_ws_fanout().await;
}
