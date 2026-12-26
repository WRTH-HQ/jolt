use bytes::Bytes;
use http_body_util::{BodyExt, Full, StreamBody};
use hyper::body::{Frame, Incoming};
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


async fn bench_sse() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv_handle = tokio::spawn(async move {
        if let Ok((stream, _)) = listener.accept().await {
            let io = TokioIo::new(stream);
            let _ = hyper::server::conn::http1::Builder::new()
                .serve_connection(
                    io,
                    service_fn(|_req: Request<Incoming>| async move {
                        let stream = futures_util::stream::iter((0..2000).map(|i| {
                            let chunk = format!(
                                "id: {}\nevent: tick\ndata: {{\"seq\":{},\"msg\":\"jolt-sse-benchmark-payload-0123456789\"}}\n\n",
                                i, i
                            );
                            Ok::<_, Infallible>(Frame::data(Bytes::from(chunk)))
                        }));
                        Ok::<_, Infallible>(
                            Response::builder()
                                .status(StatusCode::OK)
                                .header("content-type", "text/event-stream")
                                .header("cache-control", "no-cache")
                                .body(StreamBody::new(stream))
                                .unwrap(),
                        )
                    }),
                )
                .await;
        }
    });

    let t_start = Instant::now();
    let stream = TcpStream::connect(addr).await.unwrap();
    let io = TokioIo::new(stream);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(io).await.unwrap();
    let conn_task = tokio::spawn(async move {
        let _ = conn.await;
    });

    let req = Request::builder()
        .uri("/sse")
        .header("host", addr.to_string())
        .body(Full::new(Bytes::new()))
        .unwrap();
    let mut res = sender.send_request(req).await.unwrap();
    let mut buf = String::new();
    let mut count = 0usize;
    let mut errors = 0usize;
    let mut dropped = 0usize;
    while let Some(frame_res) = res.body_mut().frame().await {
        let Ok(frame) = frame_res else {
            dropped += 1;
            break;
        };
        if let Some(data) = frame.data_ref() {
            buf.push_str(std::str::from_utf8(data).unwrap_or(""));
            while let Some(idx) = buf.find("\n\n") {
                let block = buf[..idx].to_string();
                buf.drain(..idx + 2);
                let mut ev = "";
                let mut d_len = 0usize;
                for line in block.lines() {
                    if let Some(v) = line.strip_prefix("event:") {
                        ev = v.trim();
                    } else if let Some(v) = line.strip_prefix("data:") {
                        d_len += v.trim().len();
                    }
                }
                if ev != "tick" || d_len == 0 {
                    errors += 1;
                }
                count += 1;
            }
        }
    }
    let elapsed_ms = t_start.elapsed().as_secs_f64() * 1e3;
    conn_task.abort();
    srv_handle.abort();
    if count != 2000 {
        if dropped == 0 {
            dropped += 1;
        }
        errors += 2000 - count;
    }
    let ops_sec = (count as f64) * 1000.0 / elapsed_ms;
    println!(
        "{{\"bench\":\"sse\",\"ops\":{},\"errors\":{},\"dropped\":{},\"elapsed_ms\":{},\"ops_per_sec\":{},\"p50_us\":0,\"p95_us\":0,\"p99_us\":0}}",
        count,
        errors,
        dropped,
        round2(elapsed_ms),
        round2(ops_sec),
    );
}


#[tokio::main]
async fn main() {
    bench_sse().await;
}
