use std::collections::HashMap;
use std::time::Instant;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}


fn bench_map() {
    let keys: Vec<String> = (0..10000).map(|i| format!("key-{}", i)).collect();
    let mut errors = 0usize;
    let t0 = Instant::now();
    for _ in 0..2 {
        let mut m: HashMap<String, i64> = HashMap::new();
        for (i, k) in keys.iter().enumerate() {
            m.insert(k.clone(), (i as i64) * 3 + 1);
        }
        let mut sum: i64 = 0;
        for _ in 0..4 {
            for k in &keys {
                if let Some(v) = m.get(k) {
                    sum += *v;
                }
            }
        }
        if sum != 599_980_000 {
            errors += 1;
        }
        for i in (9750..=9999).rev() {
            if m.remove(&keys[i]).is_none() {
                errors += 1;
            }
        }
        for i in (0..5000).step_by(20) {
            if m.remove(&keys[i]).is_none() {
                errors += 1;
            }
        }
        if m.len() != 9500 {
            errors += 1;
        }
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1e3;
    println!(
        "{{\"bench\":\"map\",\"ops\":101000,\"errors\":{},\"elapsed_ms\":{},\"ops_per_sec\":{}}}",
        errors,
        round2(elapsed_ms),
        round2(101000.0 * 1000.0 / elapsed_ms),
    );
}


fn main() {
    bench_map();
}
