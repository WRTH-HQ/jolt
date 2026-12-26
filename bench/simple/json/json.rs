use serde::Deserialize;
use serde::Serialize;
use std::time::Instant;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}


#[derive(Serialize, Deserialize)]
struct BenchUser {
    id: i64,
    user: String,
    role: String,
    active: bool,
    score: f64,
    tags: Vec<String>,
}

fn build_json_payload() -> String {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(130_000_000);
    s.push('[');
    for i in 0..1_000_000usize {
        if i > 0 {
            s.push(',');
        }
        let active = if i % 2 == 0 { "true" } else { "false" };
        let _ = write!(
            s,
            "{{\"id\":{},\"user\":\"user_{}\",\"role\":\"engineer\",\"active\":{},\"score\":98.5,\"tags\":[\"jolt\",\"http2\",\"bench\",\"perf\"]}}",
            i, i, active
        );
    }
    s.push(']');
    s
}

fn bench_json() {
    let raw = build_json_payload();
    let count = 1_000_000usize;
    let iters = 1usize;
    let mut errors = 0usize;
    let t0 = Instant::now();
    for _ in 0..iters {
        match serde_json::from_str::<Vec<BenchUser>>(&raw) {
            Ok(users) if users.len() == count => {
                let id_sum: i64 = users.iter().map(|u| u.id).sum();
                match serde_json::to_string(&users) {
                    Ok(out) if id_sum == 499_999_500_000 && out.len() >= 100_000_000 => {}
                    _ => errors += 1,
                }
            }
            _ => errors += 1,
        }
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1e3;
    let total_mb = ((raw.len() * 2 * iters) as f64) / (1024.0 * 1024.0);
    println!(
        "{{\"bench\":\"json\",\"ops\":{},\"errors\":{},\"elapsed_ms\":{},\"ops_per_sec\":{},\"roundtrips_s\":{},\"raw_bytes\":{}}}",
        count,
        errors,
        round2(elapsed_ms),
        round2(total_mb * 1000.0 / elapsed_ms),
        round2((iters as f64) * 1000.0 / elapsed_ms),
        raw.len(),
    );
}


fn main() {
    bench_json();
}
