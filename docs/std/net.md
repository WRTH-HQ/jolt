[← `std/mem`](mem.md) · [`std` Index](README.md) · [`std/os` →](os.md)

# Module `std/net`

```ts
import { TcpListener, TcpStream, tlsExchange, NetError } from "std/net";
```

**Permission required for third-party dependencies:** `net`

Non-blocking TCP networking integrated with Jolt's native event reactor (`epoll` on Linux/Android, `kqueue` on macOS/iOS, `WSAPoll` on Windows), plus TLS exchange support. Both `TcpListener` and `TcpStream` implement `[Symbol.dispose]()` so sockets are closed automatically when leaving scope.

---

## Error Type

### Class `NetError`

| Field | Type | Description |
| --- | --- | --- |
| `kind` | `"refused" \| "addr-in-use" \| "reset" \| "timed-out" \| "other"` | Structured network error category. |
| `message` | `string` | Human-readable error message. |

---

## Class `TcpListener`

| Signature | Description |
| --- | --- |
| `static async bind(host: string, port: number): Promise<Result<TcpListener, NetError>>` | Binds a TCP listening socket. Pass `port: 0` to request an ephemeral port. |
| `localPort(): number` | Returns the bound local port number. |
| `accept(): Promise<Result<TcpStream, NetError>>` | Asynchronously accepts the next incoming client connection. |
| `close(): void` | Explicitly closes the listening socket. |
| `[Symbol.dispose](): void` | Closes the socket automatically when the listener goes out of scope. |

---

## Class `TcpStream`

| Signature | Description |
| --- | --- |
| `static async connect(host: string, port: number): Promise<Result<TcpStream, NetError>>` | Asynchronously connects to `host:port`. |
| `async read(maxBytes: number): Promise<Result<string, NetError>>` | Reads up to `maxBytes` as UTF-8 text (`""` on EOF). |
| `write(data: string): Promise<Result<number, NetError>>` | Writes UTF-8 `data` and returns the number of bytes sent. |
| `readBytes(maxBytes: number): Promise<Result<Bytes, NetError>>` | Reads up to `maxBytes` of raw binary data. |
| `writeBytes(data: Bytes): Promise<Result<number, NetError>>` | Writes raw `Bytes` and returns the number of bytes sent. |
| `setReadTimeout(ms: number): Result<void, NetError>` | Configures socket receive timeout in milliseconds. |
| `setWriteTimeout(ms: number): Result<void, NetError>` | Configures socket send timeout in milliseconds. |
| `peerAddr(): string` | Returns the remote peer's `ip:port` string. |
| `close(): void` | Explicitly closes the connection. |
| `[Symbol.dispose](): void` | Closes the connection automatically at scope exit. |

---

## TLS

| Signature | Description |
| --- | --- |
| `async tlsExchange(host: string, port: number, request: string, verifyCert: boolean): Promise<Result<string, string>>` | Opens a TLS connection to `host:port`, sends `request`, and reads the response. Set `verifyCert` to `true` in production. |

---

## Example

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

---

## See Also

- [`std/http`](http.md) — high-level HTTP/HTTPS client and server
- [Concurrency](../concurrency.md) — tasks, `spawn`, and cancellation
- [`examples/tcp_echo.jt`](../../examples/tcp_echo.jt)
