use std::fs::File;
use std::io::Write;
use std::time::Instant;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}


fn bench_io() {
    let payload = "0123456789abcdef".repeat(16384).into_bytes();
    let path = "/tmp/jolt-bench-io-rust.bin";
    let iters = 100usize;
    let mut errors = 0usize;
    let t0 = Instant::now();
    for _ in 0..iters {
        let ok_w = File::create(path)
            .and_then(|mut f| f.write_all(&payload))
            .is_ok();
        if !ok_w {
            errors += 1;
            continue;
        }
        let mut dst: Vec<u8> = Vec::new();
        let ok_r = File::open(path)
            .and_then(|mut f| std::io::copy(&mut f, &mut dst))
            .is_ok();
        if !ok_r || dst.len() != payload.len() || dst[0] != payload[0] || dst[dst.len() - 1] != payload[payload.len() - 1] {
            errors += 1;
        }
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1e3;
    let _ = std::fs::remove_file(path);
    let total_mb = ((payload.len() * 2 * iters) as f64) / (1024.0 * 1024.0);
    println!(
        "{{\"bench\":\"io\",\"ops\":{},\"errors\":{},\"elapsed_ms\":{},\"ops_per_sec\":{}}}",
        iters,
        errors,
        round2(elapsed_ms),
        round2(total_mb * 1000.0 / elapsed_ms),
    );
}


fn main() {
    bench_io();
}
