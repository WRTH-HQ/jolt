use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use std::io::Read;
use std::io::Write;
use std::time::Instant;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}


fn build_gzip_payload() -> Vec<u8> {
    let row = "{\"id\":123456,\"user\":\"alice_wonder\",\"role\":\"engineer\",\"active\":true,\"score\":98.5,\"tags\":[\"http2\",\"ws\",\"jolt\",\"bench\"]},\n";
    let mut s = String::from("[");
    while s.len() < 65400 {
        s.push_str(row);
    }
    s.push_str("{\"end\":true}]");
    s.into_bytes()
}

fn bench_gzip() {
    let raw = build_gzip_payload();
    let iters = 100usize;
    let mut errors = 0usize;
    let mut last_comp_len = 0usize;
    let t_start = Instant::now();
    for _ in 0..iters {
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&raw).unwrap();
        let comp = enc.finish().unwrap();
        last_comp_len = comp.len();
        let mut dec = GzDecoder::new(&comp[..]);
        let mut out = Vec::with_capacity(raw.len());
        if dec.read_to_end(&mut out).is_err() || out.len() != raw.len() {
            errors += 1;
        }
    }
    let elapsed_ms = t_start.elapsed().as_secs_f64() * 1e3;
    let total_mb = ((raw.len() * 2 * iters) as f64) / (1024.0 * 1024.0);
    println!(
        "{{\"bench\":\"gzip\",\"ops\":{},\"errors\":{},\"elapsed_ms\":{},\"ops_per_sec\":{},\"raw_bytes\":{},\"compressed_bytes\":{}}}",
        iters,
        errors,
        round2(elapsed_ms),
        round2(total_mb * 1000.0 / elapsed_ms),
        raw.len(),
        last_comp_len,
    );
}


fn main() {
    bench_gzip();
}
