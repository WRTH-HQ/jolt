[← `std/mem`](mem.md) · [`std` Index](README.md) · Next: [`std/os`](os.md)

# Module `std/net`

```ts
import {
  Datagram,
  NetError,
  TcpListener,
  TcpStream,
  TlsListener,
  TlsStream,
  UdpSocket,
  tlsExchange,
  tlsExchangeBytes,
} from "std/net";
```

`std/net` provides non-blocking TCP sockets, UDP sockets, and persistent or one-shot TLS sessions wired directly into Jolt's native event reactor (`epoll` on Linux and Android, `kqueue` on macOS and iOS, and `WSAPoll` on Windows). Third-party dependencies require the `net` permission in `jolt.json`.

Socket errors return `Result<T, NetError>`, where `NetError` exposes `kind: "refused" | "addr-in-use" | "reset" | "timed-out" | "other"` and `message: string`. `TcpListener`, `TcpStream`, `UdpSocket`, `TlsListener`, and `TlsStream` all implement `[Symbol.dispose]()`, closing their underlying sockets and TLS sessions automatically when leaving scope or when a task is cancelled.

## `TcpListener`

Bind a listening socket asynchronously with `TcpListener.bind(host: string, port: number): Promise<Result<TcpListener, NetError>>`. Passing `port: 0` asks the operating system for an ephemeral port, which you can inspect afterwards with `localPort(): number`.

Call `accept(): Promise<Result<TcpStream, NetError>>` in a loop to accept incoming connections without blocking the worker thread. Call `close(): void` if you want to release the listening socket before the listener leaves scope.

## `TcpStream`

Open an outbound connection with `TcpStream.connect(host: string, port: number): Promise<Result<TcpStream, NetError>>`.

For UTF-8 text protocols, use `read(maxBytes: number): Promise<Result<string, NetError>>` (which returns `""` once the peer closes the stream) and `write(data: string): Promise<Result<number, NetError>>`. For binary protocols, use `readBytes(maxBytes)` and `writeBytes(data: Bytes)`. `TCP_NODELAY` is enabled by default on accepted and connected streams and can be toggled with `setNoDelay(enabled: boolean): boolean`. Configure per-operation deadlines with `setReadTimeout(ms)` and `setWriteTimeout(ms)`, inspect the remote endpoint with `peerAddr(): string`, or shut down early with `close()`.

## `UdpSocket`

Bind a non-blocking UDP socket with `UdpSocket.bind(host: string, port: number): Promise<Result<UdpSocket, NetError>>` and inspect the bound port with `localPort(): number`. Send datagrams asynchronously using `send(text: string, host: string, port: number)` or `sendBytes(data: Bytes, host: string, port: number)`, and receive them with `recv(maxBytes = 65535): Promise<Result<Datagram, NetError>>` (configurable with `setReadTimeout(ms)`). Each `Datagram` holds `data: Bytes`, `host: string`, `port: number`, and `text(): string`.

## `TlsListener`, `TlsStream`, and `tlsExchange`

Bind a non-blocking TLS server with `TlsListener.bind(host: string, port: number, certPath: string, keyPath: string, alpnProtos: string[]? = null): Promise<Result<TlsListener, NetError>>` using PEM certificate chain and private key files. Call `accept(): Promise<Result<TlsStream, NetError>>` to accept encrypted connections asynchronously with optional ALPN protocol negotiation (for example `["h2", "http/1.1"]`), inspect the bound port with `localPort()`, and release the socket and TLS context with `close()`.

Open a persistent non-blocking client TLS session with `TlsStream.connect(host: string, port: number, verifyCert = true): Promise<Result<TlsStream, NetError>>`, or negotiate application-layer protocols such as HTTP/2 via `TlsStream.connectAlpn(host, port, ["h2", "http/1.1"], verifyCert)` and inspect the negotiated protocol with `protocol(): string`. Exchange multiple messages over the same encrypted connection via `read(maxBytes)`, `readBytes(maxBytes)`, `write(data)`, `writeBytes(data)`, and `close()`. Keep `verifyCert` set to `true` in production so certificates and hostnames are verified against system trust roots.

For one-shot request/response exchanges, `tlsExchange(host, port, request, verifyCert)` and `tlsExchangeBytes(host, port, request, verifyCert)` connect, transmit, read to EOF, and close in one call.

```ts
import { NetError, TcpListener, TcpStream } from "std/net";

async function runEcho(listener: TcpListener): Promise<Result<string, NetError>> {
  const conn = try await listener.accept();
  const data = try await conn.read(1024);
  try await conn.write(data);
  return Ok(data);
}

async function runClient(port: number): Promise<Result<string, NetError>> {
  const client = try await TcpStream.connect("127.0.0.1", port);
  try await client.write("ping");
  return await client.read(1024);
}

async function main(): Promise<Result<void, NetError>> {
  const listener = try await TcpListener.bind("127.0.0.1", 0);
  const port = listener.localPort();

  const replies = try await Promise.all([runEcho(listener), runClient(port)]);
  console.log(`${replies[0]} -> ${replies[1]}`);
  return Ok();
}
```

For higher-level HTTP/HTTPS requests and routing, see [`std/http`](http.md). For a full concurrent echo server example, see [`examples/tcp_echo.jt`](../../examples/tcp_echo.jt).
