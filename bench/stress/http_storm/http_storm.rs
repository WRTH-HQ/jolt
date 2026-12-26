use bytes::Bytes;
use http_body_util::Full;
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::Request;
use hyper::Response;
use hyper::StatusCode;
use hyper_util::rt::TokioIo;
use std::cmp::Ordering;
use std::time::Instant;
use tokio::net::TcpListener;
use tokio::net::TcpStream;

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


async fn bench_stress_http_storm() {
    let p64 = Bytes::from(vec![b'a'; 64]);
    let p1k = Bytes::from(vec![b'b'; 1024]);
    let p4k = Bytes::from(vec![b'c'; 4096]);
    let p16k = Bytes::from(vec![b'd'; 16384]);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let srv_task = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else { break };
            let (p64, p1k, p4k, p16k) = (p64.clone(), p1k.clone(), p4k.clone(), p16k.clone());
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let q = req.uri().query().unwrap_or("");
                    let body = if q.contains("size=16384") { p16k.clone() }
                        else if q.contains("size=4096") { p4k.clone() }
                        else if q.contains("size=1024") { p1k.clone() }
                        else { p64.clone() };
                    async move {
                        Ok::<_, hyper::Error>(Response::builder().status(StatusCode::OK).body(Full::new(body)).unwrap())
                    }
                });
                let _ = http1::Builder::new().keep_alive(true).serve_connection(io, svc).await;
            });
        }
    });

    let clients = 128usize;
    let per_client = 100usize;
    let total = clients * per_client;
    let sizes = [64usize, 1024, 4096, 16384];
    let t_start = Instant::now();
    let mut handles = Vec::with_capacity(clients);
    for c in 0..clients {
        handles.push(tokio::spawn(async move {
            let Ok(stream) = TcpStream::connect(addr).await else {
                return (per_client, 1usize, Vec::new());
            };
            let _ = stream.set_nodelay(true);
            let io = TokioIo::new(stream);
            let Ok((mut sender, conn)) = hyper::client::conn::http1::handshake(io).await else {
                return (per_client, 1usize, Vec::new());
            };
            tokio::spawn(async move { let _ = conn.await; });
            let mut errors = 0usize;
            let mut dropped = 0usize;
            let mut lats = Vec::with_capacity(per_client);
            for i in 0..per_client {
                let sz = sizes[(c + i) % 4];
                let req = Request::builder()
                    .uri(format!("/payload?size={}&i={}", sz, i))
                    .header("host", addr.to_string())
                    .body(Full::new(Bytes::new()))
                    .unwrap();
                let t0 = Instant::now();
                if sender.ready().await.is_err() {
                    lats.push(t0.elapsed().as_secs_f64() * 1e6);
                    dropped += 1;
                    errors += per_client - i;
                    break;
                }
                let res = sender.send_request(req).await;
                lats.push(t0.elapsed().as_secs_f64() * 1e6);
                match res {
                    Ok(resp) if resp.status() == StatusCode::OK => {
                        match resp.into_body().collect().await {
                            Ok(collected) => {
                                if collected.to_bytes().len() != sz { errors += 1; }
                            }
                            Err(_) => {
                                dropped += 1;
                                errors += 1;
                            }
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
    print_latency_json("stress_http_storm", total, errors, dropped, elapsed_ms, &mut all_lats);
}


#[tokio::main]
async fn main() {
    bench_stress_http_storm().await;
}
