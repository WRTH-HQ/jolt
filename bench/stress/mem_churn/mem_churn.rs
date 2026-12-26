use std::collections::HashMap;
use std::time::Instant;

#[allow(dead_code)]
struct ChurnRecord {
    id: i64,
    label: String,
    tag: String,
    payload: Vec<u8>,
    score: f64,
}

fn bench_stress_mem_churn() {
    let waves = 50usize;
    let per_wave = 10_000usize;
    let total = waves * per_wave;
    let mut checksum: i64 = 0;
    let raw_pay = b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    let t0 = Instant::now();
    for w in 0..waves {
        let mut records: Vec<Box<ChurnRecord>> = Vec::with_capacity(per_wave);
        let mut lookup: HashMap<String, i64> = HashMap::with_capacity(2000);
        for i in 0..per_wave {
            let id = (w * per_wave + i) as i64;
            let label = format!("rec-{}", id);
            let tag = format!("wave-{}", w);
            let payload = raw_pay.to_vec();
            if i < 2000 {
                lookup.insert(label.clone(), id);
            }
            records.push(Box::new(ChurnRecord {
                id,
                label,
                tag,
                payload,
                score: (id % 1000) as f64 * 1.25,
            }));
        }
        for q in 0..4000 {
            let k = format!("rec-{}", w * per_wave + (q % 2000));
            if let Some(&v) = lookup.get(&k) {
                checksum = (checksum + v) % 1_000_000_007;
            }
        }
        checksum = (checksum + records.len() as i64) % 1_000_000_007;
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let errors = if checksum == 200399657 { 0 } else { 1 };
    println!(
        "{{\"bench\":\"stress_mem_churn\",\"ops\":{},\"errors\":{},\"elapsed_ms\":{:.2},\"ops_per_sec\":{:.2},\"checksum\":{}}}",
        total, errors, elapsed_ms, total as f64 * 1000.0 / elapsed_ms, checksum
    );
}


fn main() {
    bench_stress_mem_churn();
}
