use bytes::Bytes;
use http_body_util::Full;
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper::Request;
use hyper::Response;
use hyper::StatusCode;
use hyper_util::rt::TokioIo;
use std::convert::Infallible;
use std::time::Instant;
use tokio::net::TcpListener;
use tokio::net::TcpStream;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn pct(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (((sorted.len() - 1) as f64) * p).floor() as usize;
    sorted[idx]
}

fn print_latency(bench: &str, ops: usize, errors: usize, dropped: usize, elapsed_ms: f64, lats: &mut Vec<f64>) {
    lats.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let ops_sec = if elapsed_ms > 0.0 {
        (ops as f64) * 1000.0 / elapsed_ms
    } else {
        0.0
    };
    println!(
        "{{\"bench\":\"{}\",\"ops\":{},\"errors\":{},\"dropped\":{},\"elapsed_ms\":{},\"ops_per_sec\":{},\"p50_us\":{},\"p95_us\":{},\"p99_us\":{}}}",
        bench,
        ops,
        errors,
        dropped,
        round2(elapsed_ms),
        round2(ops_sec),
        round2(pct(lats, 0.50)),
        round2(pct(lats, 0.95)),
        round2(pct(lats, 0.99)),
    );
}


fn query_i(req: &Request<Incoming>) -> &str {
    req.uri()
        .query()
        .and_then(|q| q.strip_prefix("i="))
        .unwrap_or("0")
}


async fn bench_http1() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv_handle = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let _ = stream.set_nodelay(true);
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let _ = hyper::server::conn::http1::Builder::new()
                    .keep_alive(true)
                    .serve_connection(
                        io,
                        service_fn(|req: Request<Incoming>| async move {
                            if req.uri().path() == "/echo" {
                                let id = query_i(&req);
                                let body = format!("{{\"ok\":true,\"id\":{}}}", id);
                                Ok::<_, Infallible>(
                                    Response::builder()
                                        .status(StatusCode::OK)
                                        .header("content-type", "application/json")
                                        .body(Full::new(Bytes::from(body)))
                                        .unwrap(),
                                )
                            } else {
                                Ok(Response::builder()
                                    .status(StatusCode::NOT_FOUND)
                                    .body(Full::new(Bytes::from_static(b"not found")))
                                    .unwrap())
                            }
                        }),
                    )
                    .await;
            });
        }
    });

    let stream = TcpStream::connect(addr).await.unwrap();
    let _ = stream.set_nodelay(true);
    let io = TokioIo::new(stream);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(io).await.unwrap();
    let conn_task = tokio::spawn(async move {
        let _ = conn.await;
    });

    for i in 0..100 {
        if sender.ready().await.is_err() {
            break;
        }
        let req = Request::builder()
            .uri(format!("/echo?i={}", i))
            .header("host", addr.to_string())
            .body(Full::new(Bytes::new()))
            .unwrap();
        let res = sender.send_request(req).await.unwrap();
        let _ = res.into_body().collect().await.unwrap();
    }

    let total = 2000;
    let mut errors = 0;
    let mut dropped = 0;
    let mut lats = Vec::with_capacity(total);
    let t_start = Instant::now();
    for i in 0..total {
        let t0 = Instant::now();
        if sender.ready().await.is_err() {
            lats.push(t0.elapsed().as_secs_f64() * 1e6);
            dropped += 1;
            errors += total - i;
            break;
        }
        let req = Request::builder()
            .uri(format!("/echo?i={}", i))
            .header("host", addr.to_string())
            .body(Full::new(Bytes::new()))
            .unwrap();
        match sender.send_request(req).await {
            Ok(res) => {
                let st = res.status();
                match res.into_body().collect().await {
                    Ok(collected) => {
                        let body = collected.to_bytes();
                        lats.push(t0.elapsed().as_secs_f64() * 1e6);
                        if st != StatusCode::OK || !body.starts_with(b"{\"ok\":true") {
                            errors += 1;
                        }
                    }
                    Err(_) => {
                        lats.push(t0.elapsed().as_secs_f64() * 1e6);
                        dropped += 1;
                        errors += 1;
                    }
                }
            }
            Err(_) => {
                lats.push(t0.elapsed().as_secs_f64() * 1e6);
                dropped += 1;
                errors += 1;
            }
        }
    }
    let elapsed_ms = t_start.elapsed().as_secs_f64() * 1e3;
    drop(sender);
    conn_task.abort();
    srv_handle.abort();
    print_latency("http1", total, errors, dropped, elapsed_ms, &mut lats);
}


#[tokio::main]
async fn main() {
    bench_http1().await;
}
