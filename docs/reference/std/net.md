# Module `std/net`

DNS resolution and non-blocking async TCP, UDP, Unix domain, and TLS sockets integrated with Jolt's native event reactor (`io_uring`/`epoll` on Linux, `epoll` on Android, `kqueue` on macOS/iOS, `WSAPoll` on Windows; set `JOLT_NO_IO_URING=1` to force `epoll` on Linux). Third-party dependencies require the `net` permission in `jolt.json`.

## Import

```ts
import { Dns, NetError, Tcp, Tls, Udp, Unix } from "std/net";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `NetError` | Implements `Error`; fields: `kind: "refused" \| "addr-in-use" \| "reset" \| "timed-out" \| "other"`, `message: string` |
| `Udp.Datagram` | UDP packet record: `data: Bytes`, `host: string`, `port: number`, `text(): string` |
| `Tls.SniCert` | `{ host: string; cert: string; key: string }` — per-domain certificate entry (exact or `*.domain` wildcard) |
| `Tls.ConnectOptions` | `{ verify?, serverName?, alpn?, roots?, clientCerts?, clientKey?, postQuantum?, groups?, minVersion?, maxVersion?, ticket? }` |
| `Tls.ListenOptions` | `{ cert: string; key: string; sniCerts?: Tls.SniCert[]?; alpn?, minVersion?, maxVersion?, ticketKey? }` |

All listener, socket, and stream types implement `[Symbol.dispose]()` for automatic cleanup on scope exit or task cancellation, and expose a consuming static `Type.close(own handle)` method that prevents use-after-close at compile time.

## Namespaces

### `Dns`

| Signature | Description |
| --- | --- |
| `Dns.lookup(host: string): Result<string[], NetError>` | Resolves deduplicated IPv4 and IPv6 addresses |
| `Dns.lookup4(host: string): Result<string[], NetError>` | Resolves IPv4 addresses only |
| `Dns.lookup6(host: string): Result<string[], NetError>` | Resolves IPv6 addresses only |

### `Tcp`

| Member | Description |
| --- | --- |
| `Tcp.connect(host, port)` | Connects a non-blocking TCP client returning `Promise<Result<Tcp.Stream, NetError>>` |
| `Tcp.listen(host, port)` | Binds a non-blocking TCP listener (`port: 0` for ephemeral) returning `Promise<Result<Tcp.Listener, NetError>>` |
| `Tcp.Listener` | `localPort(): number`, `accept(): Promise<Result<Tcp.Stream, NetError>>`, `close()`, `Tcp.Listener.close(own l)` |
| `Tcp.Stream` | `read(maxBytes): Promise<Result<string, NetError>>` (`""` on EOF), `write(data: string): Promise<Result<number, NetError>>`, `readBytes(maxBytes)`, `writeBytes(data: Bytes)`, `setNoDelay(enabled: boolean): boolean` (`TCP_NODELAY` on by default), `setReadTimeout(ms)`, `setWriteTimeout(ms)`, `peerAddr(): string`, `close()`, `Tcp.Stream.close(own s)` |

### `Udp`

| Member | Description |
| --- | --- |
| `Udp.bind(host: string, port: number): Promise<Result<Udp.Socket, NetError>>` | Binds a non-blocking UDP socket |
| `Udp.Socket` | `localPort(): number`, `send(text, host, port)`, `sendBytes(data, host, port)`, `recv(maxBytes = 65535): Promise<Result<Udp.Datagram, NetError>>`, `setReadTimeout(ms)`, `close()`, `Udp.Socket.close(own s)` |
| `Udp.Datagram` | `data: Bytes`, `host: string`, `port: number`, `text(): string` |

### `Unix` (POSIX)

| Member | Description |
| --- | --- |
| `Unix.connect(path: string)` | Connects a Unix domain socket returning `Promise<Result<Unix.Stream, NetError>>` |
| `Unix.listen(path: string)` | Binds a Unix domain listener returning `Promise<Result<Unix.Listener, NetError>>` |
| `Unix.Listener` | `accept(): Promise<Result<Unix.Stream, NetError>>`, `path(): string`, `close()`, `Unix.Listener.close(own l)` (automatically unlinks socket file on close/disposal) |
| `Unix.Stream` | `read`, `write`, `readBytes`, `writeBytes`, `setReadTimeout`, `setWriteTimeout`, `close()`, `Unix.Stream.close(own s)` |

### `Tls`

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
import { Tcp } from "std/net";

async function runEcho(listener: Tcp.Listener): Promise<Result<string, Error>> {
  const conn = try await listener.accept();
  const data = try await conn.read(1024);
  try await conn.write(data);
  return Ok(data);
}

async function runClient(port: number): Promise<Result<string, Error>> {
  const client = try await Tcp.connect("127.0.0.1", port);
  try await client.write("ping");
  return Ok(try await client.read(1024));
}

async function main(): Promise<Result<void, Error>> {
  const listener = try await Tcp.listen("127.0.0.1", 0);
  const port = listener.localPort();

  const replies = try await Promise.all([runEcho(listener), runClient(port)]);
  console.log(`${replies[0]} -> ${replies[1]}`);
  return Ok();
}
```
