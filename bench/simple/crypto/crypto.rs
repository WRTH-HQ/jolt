use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::time::Instant;
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}


fn bench_crypto() {
    let buf4k = "0123456789abcdef".repeat(256).into_bytes();
    let msg256 = "hmac-benchmark-message-012345678".repeat(8).into_bytes();
    let key = b"super-secret-benchmark-key-32byt";
    let mut errors = 0usize;

    let t0 = Instant::now();
    for _ in 0..5000 {
        let h = Sha256::digest(&buf4k);
        if h.len() != 32 {
            errors += 1;
        }
    }
    let t1 = Instant::now();
    for _ in 0..5000 {
        let mut mac = HmacSha256::new_from_slice(key).unwrap();
        mac.update(&msg256);
        let res = mac.finalize().into_bytes();
        if res.len() != 32 {
            errors += 1;
        }
    }
    let t2 = Instant::now();
    for _ in 0..10000 {
        let u = Uuid::new_v4().to_string();
        if u.len() != 36 {
            errors += 1;
        }
    }
    let t3 = Instant::now();

    let sha_ms = (t1 - t0).as_secs_f64() * 1e3;
    let hmac_ms = (t2 - t1).as_secs_f64() * 1e3;
    let uuid_ms = (t3 - t2).as_secs_f64() * 1e3;
    let total_ms = (t3 - t0).as_secs_f64() * 1e3;
    println!(
        "{{\"bench\":\"crypto\",\"ops\":20000,\"errors\":{},\"elapsed_ms\":{},\"sha256_mb_s\":{},\"hmac_ops_s\":{},\"uuid_ops_s\":{}}}",
        errors,
        round2(total_ms),
        round2(((5000.0 * 4096.0) / (1024.0 * 1024.0)) * (1000.0 / sha_ms)),
        round2(5000.0 * 1000.0 / hmac_ms),
        round2(10000.0 * 1000.0 / uuid_ms),
    );
}


fn main() {
    bench_crypto();
}
