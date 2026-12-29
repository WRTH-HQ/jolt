# Module `std/net`

```ts
import {
  Datagram,
  Dns,
  TcpListener,
  TcpStream,
  TlsListener,
  TlsStream,
  UdpSocket,
  UnixListener,
  UnixStream,
} from "std/net";
```

`std/net` provides DNS resolution, non-blocking TCP sockets, UDP sockets, Unix domain sockets, and persistent or one-shot TLS sessions wired directly into Jolt's native event reactor (completion-based `io_uring` with a runtime-managed cancellation-safe buffer pool and automatic `epoll` fallback on Linux—disable with `JOLT_NO_IO_URING=1`—`epoll` on Android, `kqueue` on macOS and iOS, and `WSAPoll` on Windows). Third-party dependencies require the `net` permission in `jolt.json`.

Socket errors return `Result<T, NetError>`, where `NetError` exposes `kind: "refused" | "addr-in-use" | "reset" | "timed-out" | "other"` and `message: string`. `TcpListener`, `TcpStream`, `UdpSocket`, `UnixListener`, `UnixStream`, `TlsListener`, and `TlsStream` all implement `[Symbol.dispose]()`, closing their underlying sockets and TLS sessions automatically when leaving scope or when a task is cancelled. Each handle also provides a consuming static method (`TcpStream.close(stream)`, `TcpListener.close(listener)`, `UdpSocket.close(socket)`, `UnixStream.close(stream)`, `UnixListener.close(listener)`, `TlsStream.close(stream)`, `TlsListener.close(listener)`) that takes the handle by `own`, turning any accidental use after close into a compile-time `used-after-move` error.

## `Dns`

Resolve hostnames into deduplicated IP address strings with `Dns.lookup(host: string): Result<string[], NetError>` (both IPv4 and IPv6), `Dns.lookup4(host: string): Result<string[], NetError>` (IPv4 only), and `Dns.lookup6(host: string): Result<string[], NetError>` (IPv6 only).

## `TcpListener`

Bind a listening socket asynchronously with `TcpListener.bind(host: string, port: number): Promise<Result<TcpListener, NetError>>`. Passing `port: 0` asks the operating system for an ephemeral port, which you can inspect afterwards with `localPort(): number`.

Call `accept(): Promise<Result<TcpStream, NetError>>` in a loop to accept incoming connections without blocking the worker thread. Call `close(): void` if you want to release the listening socket before the listener leaves scope.

## `TcpStream`

Open an outbound connection with `TcpStream.connect(host: string, port: number): Promise<Result<TcpStream, NetError>>`.

For UTF-8 text protocols, use `read(maxBytes: number): Promise<Result<string, NetError>>` (which returns `""` once the peer closes the stream) and `write(data: string): Promise<Result<number, NetError>>`. For binary protocols, use `readBytes(maxBytes)` and `writeBytes(data: Bytes)`. `TCP_NODELAY` is enabled by default on accepted and connected streams and can be toggled with `setNoDelay(enabled: boolean): boolean`. Configure per-operation deadlines with `setReadTimeout(ms)` and `setWriteTimeout(ms)`, inspect the remote endpoint with `peerAddr(): string`, or shut down early with `close()`.

## `UdpSocket`

Bind a non-blocking UDP socket with `UdpSocket.bind(host: string, port: number): Promise<Result<UdpSocket, NetError>>` and inspect the bound port with `localPort(): number`. Send datagrams asynchronously using `send(text: string, host: string, port: number)` or `sendBytes(data: Bytes, host: string, port: number)`, and receive them with `recv(maxBytes = 65535): Promise<Result<Datagram, NetError>>` (configurable with `setReadTimeout(ms)`). Each `Datagram` holds `data: Bytes`, `host: string`, `port: number`, and `text(): string`.

## `UnixListener` and `UnixStream`

On POSIX systems (Linux, macOS, Android, iOS), bind a local Unix domain socket server with `UnixListener.bind(path: string): Promise<Result<UnixListener, NetError>>`, accept connections with `accept(): Promise<Result<UnixStream, NetError>>`, inspect its bound path with `path(): string`, and unlink the socket file automatically on `close()` or disposal. Connect from a client with `UnixStream.connect(path: string): Promise<Result<UnixStream, NetError>>`, which exposes the same `read`, `write`, `readBytes`, `writeBytes`, `setReadTimeout`, `setWriteTimeout`, and `close` methods as `TcpStream`.

## `TlsListener` and `TlsStream`

Bind a non-blocking TLS server with `TlsListener.bind(host: string, port: number, certPath: string, keyPath: string, alpnProtos: string[]? = null): Promise<Result<TlsListener, NetError>>` using PEM certificate chain and private key files. Call `accept(): Promise<Result<TlsStream, NetError>>` to accept encrypted connections asynchronously with optional ALPN protocol negotiation (for example `["h2", "http/1.1"]`), inspect the bound port with `localPort()`, and release the socket and TLS context with `close()`.

Open a persistent non-blocking client TLS session with `TlsStream.connect(host: string, port: number, verifyCert = true): Promise<Result<TlsStream, NetError>>`, or negotiate application-layer protocols such as HTTP/2 via `TlsStream.connectAlpn(host, port, ["h2", "http/1.1"], verifyCert)` and inspect the negotiated protocol with `protocol(): string`. Exchange multiple messages over the same encrypted connection via `read(maxBytes)`, `readBytes(maxBytes)`, `write(data)`, `writeBytes(data)`, and `close()`. Keep `verifyCert` set to `true` in production so certificates and hostnames are verified against system trust roots.

For one-shot request/response exchanges, `TlsStream.exchange(host, port, request, verifyCert)` and `TlsStream.exchangeBytes(host, port, request, verifyCert)` connect, transmit, read to EOF, and close in one call.

```ts
import { TcpListener, TcpStream } from "std/net";

async function runEcho(listener: TcpListener): Promise<Result<string, Error>> {
  const conn = try await listener.accept();
  const data = try await conn.read(1024);
  try await conn.write(data);
  return Ok(data);
}

async function runClient(port: number): Promise<Result<string, Error>> {
  const client = try await TcpStream.connect("127.0.0.1", port);
  try await client.write("ping");
  return Ok(try await client.read(1024));
}

async function main(): Promise<Result<void, Error>> {
  const listener = try await TcpListener.bind("127.0.0.1", 0);
  const port = listener.localPort();

  const replies = try await Promise.all([runEcho(listener), runClient(port)]);
  console.log(`${replies[0]} -> ${replies[1]}`);
  return Ok();
}
```

For higher-level HTTP/HTTPS requests and routing, see [`std/http`](http.md). For a full concurrent echo server example, see [`examples/tcp_echo.jt`](../../examples/tcp_echo.jt).
