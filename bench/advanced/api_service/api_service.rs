use bytes::Bytes;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use hmac::{Hmac, Mac};
use http_body_util::Full;
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::Request;
use hyper::Response;
use hyper::StatusCode;
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use serde::Serialize;
use sha2::Sha256;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::Read;
use std::io::Write;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Instant;
use tokio::net::TcpListener;
use tokio::net::TcpStream;

type HmacSha256 = Hmac<Sha256>;
const API_SECRET: &[u8] = b"jolt-bench-secret-key";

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


#[derive(Deserialize)]
struct ScoreReq {
    id: i64,
    user: String,
    values: Vec<f64>,
    #[allow(dead_code)]
    tag: String,
}

#[derive(Serialize, Deserialize)]
struct ScoreResp {
    ok: bool,
    id: i64,
    score: f64,
    cached: bool,
    sig_prefix: String,
}

fn hmac_hex(data: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(API_SECRET).unwrap();
    mac.update(data);
    let out = mac.finalize().into_bytes();
    let mut s = String::with_capacity(64);
    for b in out {
        use std::fmt::Write as _;
        let _ = write!(s, "{:02x}", b);
    }
    s
}

async fn bench_api_service() {
    let mut seed = HashMap::with_capacity(256);
    for i in 0..256 {
        seed.insert(format!("u{}", i), format!("tier-{}", i % 4));
    }
    let cache = Arc::new(Mutex::new(seed));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let srv_cache = cache.clone();
    let srv_task = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else { break };
            let c = srv_cache.clone();
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let c = c.clone();
                    async move {
                        if req.uri().path() != "/api/score" {
                            return Ok::<_, hyper::Error>(Response::builder().status(StatusCode::NOT_FOUND).body(Full::new(Bytes::from_static(b"not found"))).unwrap());
                        }
                        let sig = req.headers().get("x-sig").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                        let raw = req.into_body().collect().await.unwrap().to_bytes();
                        let expected = hmac_hex(&raw);
                        if sig != expected {
                            return Ok(Response::builder().status(StatusCode::UNAUTHORIZED).body(Full::new(Bytes::from_static(b"bad sig"))).unwrap());
                        }
                        let parsed: ScoreReq = match serde_json::from_slice(&raw) {
                            Ok(v) => v,
                            Err(_) => return Ok(Response::builder().status(StatusCode::BAD_REQUEST).body(Full::new(Bytes::from_static(b"bad json"))).unwrap()),
                        };
                        let sum: f64 = parsed.values.iter().sum();
                        let hit = {
                            let mut guard = c.lock().unwrap();
                            let h = guard.contains_key(&parsed.user);
                            guard.insert(parsed.user, parsed.id.to_string());
                            h
                        };
                        let resp_json = serde_json::to_vec(&ScoreResp {
                            ok: true,
                            id: parsed.id,
                            score: sum,
                            cached: hit,
                            sig_prefix: expected,
                        }).unwrap();
                        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
                        enc.write_all(&resp_json).unwrap();
                        let gz = enc.finish().unwrap();
                        Ok(Response::builder()
                            .status(StatusCode::OK)
                            .header("content-type", "application/json")
                            .header("content-encoding", "gzip")
                            .body(Full::new(Bytes::from(gz)))
                            .unwrap())
                    }
                });
                let _ = http1::Builder::new().keep_alive(true).serve_connection(io, svc).await;
            });
        }
    });

    let workers = 64usize;
    let per_worker = 320usize;
    let total = workers * per_worker;
    let t_start = Instant::now();
    let mut handles = Vec::with_capacity(workers);
    for w in 0..workers {
        handles.push(tokio::spawn(async move {
            let Ok(stream) = TcpStream::connect(addr).await else {
                return (per_worker, 1usize, Vec::new());
            };
            let _ = stream.set_nodelay(true);
            let io = TokioIo::new(stream);
            let Ok((mut sender, conn)) = hyper::client::conn::http1::handshake(io).await else {
                return (per_worker, 1usize, Vec::new());
            };
            tokio::spawn(async move { let _ = conn.await; });
            let mut errors = 0usize;
            let mut dropped = 0usize;
            let mut lats = Vec::with_capacity(per_worker);
            for i in 0..per_worker {
                let id = (w * per_worker + i) as i64;
                let body = format!("{{\"id\":{},\"user\":\"u{}\",\"values\":[1.5,2.5,3.5,4.5],\"tag\":\"prod\"}}", id, id % 256);
                let sig = hmac_hex(body.as_bytes());
                let req = Request::builder()
                    .method("POST")
                    .uri("/api/score")
                    .header("host", addr.to_string())
                    .header("content-type", "application/json")
                    .header("x-sig", sig)
                    .header("accept-encoding", "gzip")
                    .body(Full::new(Bytes::from(body)))
                    .unwrap();
                let t0 = Instant::now();
                if sender.ready().await.is_err() {
                    lats.push(t0.elapsed().as_secs_f64() * 1e6);
                    dropped += 1;
                    errors += per_worker - i;
                    break;
                }
                let res = sender.send_request(req).await;
                let dt_us = t0.elapsed().as_secs_f64() * 1e6;
                lats.push(dt_us);
                match res {
                    Ok(resp) if resp.status() == StatusCode::OK => {
                        let Ok(collected) = resp.into_body().collect().await else {
                            dropped += 1;
                            errors += 1;
                            continue;
                        };
                        let gz = collected.to_bytes();
                        let mut dec = GzDecoder::new(&gz[..]);
                        let mut plain = Vec::new();
                        if dec.read_to_end(&mut plain).is_err() {
                            errors += 1;
                            continue;
                        }
                        match serde_json::from_slice::<ScoreResp>(&plain) {
                            Ok(p) if p.ok && p.id == id && (p.score - 12.0).abs() < 1e-9 => {}
                            _ => errors += 1,
                        }
                    }
                    Ok(_) => errors += 1,
                    Err(_) => {
                        dropped += 1;
                        errors += 1;
                    }
                }
            }
            (errors, dropped, lats)
        }));
    }
    let mut errors = 0usize;
    let mut dropped = 0usize;
    let mut all_lats = Vec::with_capacity(total);
    for h in handles {
        let (e, d, l) = h.await.unwrap();
        errors += e;
        dropped += d;
        all_lats.extend(l);
    }
    let elapsed_ms = t_start.elapsed().as_secs_f64() * 1000.0;
    srv_task.abort();
    print_latency_json("api_service", total, errors, dropped, elapsed_ms, &mut all_lats);
}


#[tokio::main]
async fn main() {
    bench_api_service().await;
}
