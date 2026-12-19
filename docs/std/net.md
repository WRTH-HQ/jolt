[← `std/mem`](mem.md) · [`std` Index](README.md) · Next: [`std/os`](os.md)

# Module `std/net`

```ts
import { TcpListener, TcpStream, tlsExchange, NetError } from "std/net";
```

`std/net` provides non-blocking TCP sockets and TLS exchange wired directly into Jolt's native event reactor (`epoll` on Linux and Android, `kqueue` on macOS and iOS, and `WSAPoll` on Windows). Third-party dependencies require the `net` permission in `jolt.json`.

Socket errors return `Result<T, NetError>`, where `NetError` exposes `kind: "refused" | "addr-in-use" | "reset" | "timed-out" | "other"` and `message: string`. Both `TcpListener` and `TcpStream` implement `[Symbol.dispose]()`, closing their underlying file descriptor or Win32 socket automatically when the owning variable leaves scope or a task is cancelled.

## `TcpListener`

Bind a listening socket asynchronously with `TcpListener.bind(host: string, port: number): Promise<Result<TcpListener, NetError>>`. Passing `port: 0` asks the operating system for an ephemeral port, which you can inspect afterwards with `localPort(): number`.

Call `accept(): Promise<Result<TcpStream, NetError>>` in a loop to accept incoming connections without blocking the worker thread. Call `close(): void` if you want to release the listening socket before the listener leaves scope.

## `TcpStream`

Open an outbound connection with `TcpStream.connect(host: string, port: number): Promise<Result<TcpStream, NetError>>`.

For UTF-8 text protocols, use `read(maxBytes: number): Promise<Result<string, NetError>>` (which returns `""` once the peer closes the stream) and `write(data: string): Promise<Result<number, NetError>>`. For binary protocols, use `readBytes(maxBytes)` and `writeBytes(data: Bytes)`. Configure per-operation deadlines with `setReadTimeout(ms)` and `setWriteTimeout(ms)`, inspect the remote endpoint with `peerAddr(): string`, or shut down early with `close()`.

## `tlsExchange`

```ts
declare function tlsExchange(
  host: string,
  port: number,
  request: string,
  verifyCert: boolean,
): Promise<Result<string, string>>;
```

`tlsExchange` opens a TLS session to `host:port`, transmits `request`, and returns the full response text. Keep `verifyCert` set to `true` in production so server certificates are verified against system trust roots.

```ts
import { TcpListener, TcpStream, NetError } from "std/net";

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
