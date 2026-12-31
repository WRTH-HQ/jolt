# Module `std/net`

DNS resolution and non-blocking async TCP, UDP, Unix domain, and TLS sockets integrated with Jolt's native event reactor (`io_uring`/`epoll` on Linux, `epoll` on Android, `kqueue` on macOS/iOS, `WSAPoll` on Windows; set `JOLT_NO_IO_URING=1` to force `epoll` on Linux). Third-party dependencies require the `net` permission in `jolt.json`.

## Import

```ts
import {
  Datagram,
  Dns,
  NetError,
  TcpListener,
  TcpStream,
  Tls,
  UdpSocket,
  UnixListener,
  UnixStream,
} from "std/net";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `NetError` | Implements `Error`; fields: `kind: "refused" \| "addr-in-use" \| "reset" \| "timed-out" \| "other"`, `message: string` |
| `Datagram` | UDP packet record: `data: Bytes`, `host: string`, `port: number`, `text(): string` |
| `Tls.SniCert` | `{ host: string; cert: string; key: string }` — per-domain certificate entry (exact or `*.domain` wildcard) |
| `Tls.ConnectOptions` | `{ verify?, serverName?, alpn?, roots?, clientCerts?, clientKey?, postQuantum?, groups?, minVersion?, maxVersion?, ticket? }` |
| `Tls.ListenOptions` | `{ cert: string; key: string; sniCerts?: Tls.SniCert[]?; alpn?, minVersion?, maxVersion?, ticketKey? }` |

All listener, socket, and stream types implement `[Symbol.dispose]()` for automatic cleanup on scope exit or task cancellation, and expose a consuming static `Type.close(own handle)` method that prevents use-after-close at compile time.

## Functions & Methods

### `Dns`

| Signature | Description |
| --- | --- |
| `Dns.lookup(host: string): Result<string[], NetError>` | Resolves deduplicated IPv4 and IPv6 addresses |
| `Dns.lookup4(host: string): Result<string[], NetError>` | Resolves IPv4 addresses only |
| `Dns.lookup6(host: string): Result<string[], NetError>` | Resolves IPv6 addresses only |

### `TcpListener` and `TcpStream`

| Type | Members |
| --- | --- |
| `TcpListener` | `TcpListener.bind(host, port)` (`port: 0` for ephemeral), `localPort(): number`, `accept(): Promise<Result<TcpStream, NetError>>`, `close()`, `TcpListener.close(own l)` |
| `TcpStream` | `TcpStream.connect(host, port)`, `read(maxBytes): Promise<Result<string, NetError>>` (`""` on EOF), `write(data: string): Promise<Result<number, NetError>>`, `readBytes(maxBytes)`, `writeBytes(data: Bytes)`, `setNoDelay(enabled: boolean): boolean` (`TCP_NODELAY` on by default), `setReadTimeout(ms)`, `setWriteTimeout(ms)`, `peerAddr(): string`, `close()`, `TcpStream.close(own s)` |

### `UdpSocket`

| Signature | Description |
| --- | --- |
| `UdpSocket.bind(host: string, port: number): Promise<Result<UdpSocket, NetError>>` | Binds non-blocking UDP socket |
| `localPort(): number` | Bound UDP port |
| `send(text: string, host: string, port: number)` / `sendBytes(data: Bytes, host: string, port: number)` | Sends datagram asynchronously |
| `recv(maxBytes: number = 65535): Promise<Result<Datagram, NetError>>` | Receives datagram asynchronously |
| `setReadTimeout(ms: number)` / `close()` / `UdpSocket.close(own s)` | Timeout configuration and shutdown |

### `UnixListener` and `UnixStream` (POSIX)

| Type | Members |
| --- | --- |
| `UnixListener` | `UnixListener.bind(path)`, `accept(): Promise<Result<UnixStream, NetError>>`, `path(): string`, `close()`, `UnixListener.close(own l)` (automatically unlinks socket file on close/disposal) |
| `UnixStream` | `UnixStream.connect(path)`, `read`, `write`, `readBytes`, `writeBytes`, `setReadTimeout`, `setWriteTimeout`, `close()`, `UnixStream.close(own s)` |

### `Tls` namespace

> **Security notice:** Jolt's pure-Jolt TLS 1.2/1.3 and X.509 stack is tested against RFC test vectors and OpenSSL 3 interoperability checks, but has **not** yet undergone an independent third-party security audit. Evaluate accordingly before relying on it for high-risk production workloads.

| Member | Description |
| --- | --- |
| `Tls.connect(host, port, options?: Tls.ConnectOptions?)` | Connects a pure-Jolt TLS 1.3 / TLS 1.2 client returning `Promise<Result<Tls.Stream, NetError>>` (post-quantum X25519MLKEM768, ALPN, mTLS, session tickets) |
| `Tls.listen(host, port, options: Tls.ListenOptions)` | Binds a pure-Jolt TLS server returning `Promise<Result<Tls.Listener, NetError>>` (multi-domain SNI `sniCerts`, ALPN, stateless session tickets) |
| `Tls.Listener` | `accept(): Promise<Result<Tls.Stream, NetError>>`, `localPort(): number`, `close()`, `Tls.Listener.close(own l)` |
| `Tls.Stream` | `alpn(): string`, `version(): Tls.Version`, `cipher(): Tls.Cipher`, `group(): Tls.Group`, `read`, `readBytes`, `write`, `writeBytes`, `close()`, `Tls.Stream.close(own s)` |
| `Tls.Version`, `Tls.Cipher`, `Tls.Group`, `Tls.Ticket` | Negotiated protocol version, cipher suite, key-exchange group, and resumption ticket types |

## Example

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
