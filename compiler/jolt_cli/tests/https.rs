//! End-to-end HTTPS/TLS test for `std/http` `fetch("https://...")`.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("jolt-https-{}-{label}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn https_fetch_succeeds_and_verifies_certificates() {
    let openssl = Command::new("openssl").arg("version").output();
    let python = Command::new("python3").arg("--version").output();
    if openssl.is_err() || python.is_err() {
        return;
    }

    let dir = temp_dir("tls");
    let cert = dir.join("cert.pem");
    let key = dir.join("key.pem");
    let cert_gen = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-keyout",
            key.to_str().unwrap(),
            "-out",
            cert.to_str().unwrap(),
            "-days",
            "1",
            "-subj",
            "/CN=127.0.0.1",
        ])
        .output()
        .expect("generate self-signed cert");
    assert!(cert_gen.status.success(), "openssl req failed");

    let py_server = r#"
import http.server, ssl, sys
class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = b'{"tls":"ok","path":"' + self.path.encode() + b'"}'
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def log_message(self, *args):
        pass
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain(sys.argv[1], sys.argv[2])
srv = http.server.HTTPServer(("127.0.0.1", 0), Handler)
srv.socket = ctx.wrap_socket(srv.socket, server_side=True)
print(srv.server_address[1], flush=True)
srv.handle_request()
srv.handle_request()
srv.server_close()
"#;
    let mut server = Command::new("python3")
        .args([
            "-c",
            py_server,
            cert.to_str().unwrap(),
            key.to_str().unwrap(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn python TLS server");

    let mut reader = BufReader::new(server.stdout.take().expect("server stdout"));
    let mut port_line = String::new();
    reader.read_line(&mut port_line).expect("read port");
    let port: u16 = port_line.trim().parse().expect("valid port");

    let program = dir.join("main.jt");
    fs::write(
        &program,
        format!(
            r#"import {{ fetch, HttpError }} from "std/http";

async function main(): Promise<Result<void, HttpError>> {{
  const strict = await fetch("https://127.0.0.1:{port}/secure");
  const ok = try await fetch("https://127.0.0.1:{port}/secure", {{ insecure: true }});
  console.log(strict.ok, ok.status, ok.body);
  return Ok();
}}
"#
        ),
    )
    .expect("write main.jt");

    let run = Command::new(env!("CARGO_BIN_EXE_jolt"))
        .args(["run", program.to_str().unwrap()])
        .env("JOLT_CHECK_MEMORY", "1")
        .output()
        .expect("run jolt");
    let _ = server.kill();
    let _ = server.wait();
    let _ = fs::remove_dir_all(&dir);

    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success(),
        "jolt run failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(stdout.trim(), r#"false 200 {"tls":"ok","path":"/secure"}"#);
}
