use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc;
use tokio::sync::Mutex as AsyncMutex;

async fn bench_stress_pipeline() {
    let n_producers = 16u64;
    let per_producer = 10_000u64;
    let total_msgs = (n_producers * per_producer) as usize;
    let expected_sum: u64 = 38638828736;

    let (tx1, rx1) = mpsc::channel::<u64>(64);
    let (tx2, rx2) = mpsc::channel::<u64>(64);
    let (tx3, mut rx3) = mpsc::channel::<u64>(32);
    let rx1 = Arc::new(AsyncMutex::new(rx1));
    let rx2 = Arc::new(AsyncMutex::new(rx2));

    let t0 = Instant::now();
    let mut prods = Vec::new();
    for p in 0..n_producers {
        let tx = tx1.clone();
        prods.push(tokio::spawn(async move {
            let start = p * per_producer + 1;
            for i in 0..per_producer {
                let _ = tx.send(start + i).await;
            }
        }));
    }
    drop(tx1);

    let mut workers = Vec::new();
    for _ in 0..8 {
        let r = rx1.clone();
        let tx = tx2.clone();
        workers.push(tokio::spawn(async move {
            loop {
                let v = {
                    let mut g = r.lock().await;
                    g.recv().await
                };
                match v {
                    Some(x) => { let _ = tx.send((x * 3 + 7) ^ (x >> 2)).await; }
                    None => break,
                }
            }
        }));
    }
    drop(tx2);

    let mut aggs = Vec::new();
    for _ in 0..4 {
        let r = rx2.clone();
        let tx = tx3.clone();
        aggs.push(tokio::spawn(async move {
            let mut acc = 0u64;
            let mut cnt = 0usize;
            loop {
                let v = {
                    let mut g = r.lock().await;
                    g.recv().await
                };
                match v {
                    Some(x) => {
                        acc += x;
                        cnt += 1;
                        if cnt == 10 {
                            let _ = tx.send(acc).await;
                            acc = 0;
                            cnt = 0;
                        }
                    }
                    None => break,
                }
            }
            if cnt > 0 {
                let _ = tx.send(acc).await;
            }
        }));
    }
    drop(tx3);

    let mut total_sum = 0u64;
    let mut batches = 0usize;
    while let Some(b) = rx3.recv().await {
        total_sum += b;
        batches += 1;
    }
    for h in prods { let _ = h.await; }
    for h in workers { let _ = h.await; }
    for h in aggs { let _ = h.await; }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let errors = if total_sum == expected_sum && batches >= 16000 { 0 } else { 1 };
    println!(
        "{{\"bench\":\"stress_pipeline\",\"ops\":{},\"errors\":{},\"elapsed_ms\":{:.2},\"ops_per_sec\":{:.2},\"batches\":{},\"sum\":{}}}",
        total_msgs, errors, elapsed_ms, total_msgs as f64 * 1000.0 / elapsed_ms, batches, total_sum
    );
}


#[tokio::main]
async fn main() {
    bench_stress_pipeline().await;
}
