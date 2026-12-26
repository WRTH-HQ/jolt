use std::time::Instant;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}


async fn bench_concurrency() {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<i64>(64);
    let t0 = Instant::now();
    let mut handles = Vec::new();
    for start in [1i64, 10001, 20001, 30001] {
        let tx_c = tx.clone();
        handles.push(tokio::spawn(async move {
            for i in 0..10000i64 {
                let _ = tx_c.send(start + i).await;
            }
        }));
    }
    drop(tx);
    let mut sum: i64 = 0;
    let mut count = 0usize;
    while let Some(v) = rx.recv().await {
        sum += v;
        count += 1;
    }
    for h in handles {
        let _ = h.await;
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1e3;
    let errors = if count == 40000 && sum == 800_020_000 { 0 } else { 1 };
    println!(
        "{{\"bench\":\"concurrency\",\"ops\":40000,\"errors\":{},\"elapsed_ms\":{},\"ops_per_sec\":{}}}",
        errors,
        round2(elapsed_ms),
        round2(40000.0 * 1000.0 / elapsed_ms),
    );
}


#[tokio::main]
async fn main() {
    bench_concurrency().await;
}
