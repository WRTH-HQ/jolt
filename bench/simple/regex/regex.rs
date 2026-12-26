use regex::Regex;
use std::time::Instant;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}


fn bench_regex() {
    let methods = ["GET", "POST", "PUT"];
    let statuses = ["200", "404", "500"];
    let mut corpus = String::with_capacity(48000);
    for i in 0..400 {
        corpus.push_str(&format!(
            "2026-12-21T10:00:01Z INFO req_id=ab12cd{} method={} path=/api/v1/users/{} status={} latency=12.4ms ip=192.168.1.{}\n",
            i,
            methods[i % 3],
            1000 + i,
            statuses[i % 3],
            i % 250
        ));
    }
    let re = Regex::new(r"method=(GET|POST|PUT)\s+path=/api/v1/users/([0-9]+)\s+status=(200|404|500)").unwrap();
    let iters = 50usize;
    let mut errors = 0usize;
    let t0 = Instant::now();
    for _ in 0..iters {
        let matches: Vec<&str> = re.find_iter(&corpus).map(|m| m.as_str()).collect();
        if matches.len() != 400 {
            errors += 1;
        }
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1e3;
    println!(
        "{{\"bench\":\"regex\",\"ops\":20000,\"errors\":{},\"elapsed_ms\":{},\"ops_per_sec\":{}}}",
        errors,
        round2(elapsed_ms),
        round2(20000.0 * 1000.0 / elapsed_ms),
    );
}


fn main() {
    bench_regex();
}
