use bytes::Bytes;
use http_body_util::Full;
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper::Request;
use hyper::Response;
use hyper::StatusCode;
use hyper_util::rt::TokioExecutor;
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


async fn bench_http2(batches: usize, concurrency: usize) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv_handle = tokio::spawn(async move {
        let pad = "0123456789abcdef".repeat(6);
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let _ = stream.set_nodelay(true);
            let pad_c = pad.clone();
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
                    .serve_connection(
                        io,
                        service_fn(move |req: Request<Incoming>| {
                            let pad_r = pad_c.clone();
                            async move {
                                if req.uri().path() == "/item" {
                                    let id = query_i(&req);
                                    let body = format!("item:{}:{}", id, pad_r);
                                    Ok::<_, Infallible>(
                                        Response::builder()
                                            .status(StatusCode::OK)
                                            .header("content-type", "text/plain")
                                            .body(Full::new(Bytes::from(body)))
                                            .unwrap(),
                                    )
                                } else {
                                    Ok(Response::builder()
                                        .status(StatusCode::NOT_FOUND)
                                        .body(Full::new(Bytes::from_static(b"not found")))
                                        .unwrap())
                                }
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
    let (sender, conn) = hyper::client::conn::http2::handshake(TokioExecutor::new(), io)
        .await
        .unwrap();
    let conn_task = tokio::spawn(async move {
        let _ = conn.await;
    });

    let do_batch = |sender: hyper::client::conn::http2::SendRequest<Full<Bytes>>, b: usize| async move {
        let t0 = Instant::now();
        let mut handles = Vec::with_capacity(concurrency);
        for c in 0..concurrency {
            let mut s = sender.clone();
            let idx = b * concurrency + c;
            handles.push(tokio::spawn(async move {
                let req = Request::builder()
                    .uri(format!("http://127.0.0.1/item?i={}", idx))
                    .body(Full::new(Bytes::new()))
                    .unwrap();
                match s.send_request(req).await {
                    Ok(res) => {
                        let st = res.status();
                        match res.into_body().collect().await {
                            Ok(collected) => {
                                let body = collected.to_bytes();
                                (st == StatusCode::OK && body.starts_with(b"item:"), false)
                            }
                            Err(_) => (false, true),
                        }
                    }
                    Err(_) => (false, true),
                }
            }));
        }
        let mut errs = 0usize;
        let mut drops = 0usize;
        for h in handles {
            match h.await {
                Ok((ok, dropped)) => {
                    if !ok {
                        errs += 1;
                    }
                    if dropped {
                        drops += 1;
                    }
                }
                Err(_) => {
                    errs += 1;
                    drops += 1;
                }
            }
        }
        (t0.elapsed().as_secs_f64() * 1e6, errs, drops)
    };

    let _ = do_batch(sender.clone(), 0).await;

    let total = batches * concurrency;
    let mut errors = 0usize;
    let mut dropped = 0usize;
    let mut lats = Vec::with_capacity(total);
    let t_start = Instant::now();
    for b in 0..batches {
        let (dt_us, errs, drops) = do_batch(sender.clone(), b).await;
        errors += errs;
        dropped += drops;
        for _ in 0..concurrency {
            lats.push(dt_us);
        }
    }
    let elapsed_ms = t_start.elapsed().as_secs_f64() * 1e3;
    drop(sender);
    conn_task.abort();
    srv_handle.abort();
    print_latency("http2", total, errors, dropped, elapsed_ms, &mut lats);
}


#[tokio::main]
async fn main() {
    bench_http2(250, 8).await;
}
