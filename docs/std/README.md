[← Documentation Home](../README.md) · [Getting Started](../getting-started.md) · [CLI & Package Manager](../cli.md)

# The Jolt Standard Library

The Jolt standard library (`lib/std/`) ships with every toolchain and is written in Jolt with no external runtime dependencies. Every module is imported by its `"std/<name>"` path and compiles alongside your application into a single native binary.

## The prelude

Core types and globals are always in scope without an import: dynamic arrays (`T[]`), zero-copy borrowed views (`View<T>`), insertion-ordered hash collections (`Map<K, V>` and `Set<T>`), byte buffers (`Bytes`, an alias for `u8[]`), explicit error results (`Result<T, E>`, `Ok`, `Err`), concurrency handles (`Promise<T>`, `Channel<T>`, `Shared<T>`, `Weak<T>`), `console`, `Math`, `Number`, and `panic`.

## Modules

### Data structures and text

- [`std/collections`](collections.md) provides `Deque<T>`, generational `Pool<T>` and `Handle`, and the binary min-heap `PriorityQueue<T>`.
- [`std/compress`](compress.md) implements pure-Jolt RFC 1951 deflate/inflate, RFC 1950 zlib, RFC 1952 gzip, and CRC-32 and Adler-32 checksums.
- [`std/json`](json.md) provides compile-time typed `parse<T>` and `stringify` as well as dynamic `parseValue` and `JsonValue`.
- [`std/regex`](regex.md) implements a linear-time PikeVM regular expression engine (`RegExp`, `Match`) that avoids catastrophic backtracking.
- [`std/crypto`](crypto.md) provides SHA-256, SHA-512, HMAC, constant-time comparison, UUID v4, OS cryptographic random bytes, and Hex, Base64, and Base64URL codecs.

### Filesystem, streams, and processes

- [`std/fs`](fs.md) reads and writes files, streams through RAII `File` handles, renames and copies files, and queries metadata (`IoError`). Requires the `fs` permission for third-party dependencies.
- [`std/io`](io.md) covers standard input, output, and error streams alongside `TextEncoder` and `TextDecoder` for UTF-8 conversion.
- [`std/path`](path.md) handles cross-platform lexical path joining, normalization, and extension/directory splitting.
- [`std/os`](os.md) exposes command-line arguments, environment variables (`env` permission for dependencies), OS signal listeners (`onSignal`, `onShutdown`), host info, process exit, and compile-time target introspection.
- [`std/process`](process.md) spawns child processes via `Command` and `run`, streams piped stdio through `Child`, captures `Output`, and queries or changes `cwd` (`process` permission for dependencies).

### Networking and time

- [`std/net`](net.md) provides non-blocking `TcpListener`, `TcpStream`, `UdpSocket`, persistent `TlsStream`, and `tlsExchange` integrated with the native event reactor (`net` permission for dependencies).
- [`std/http`](http.md) builds async HTTP/1.0, HTTP/1.1, and HTTP/2 clients (`fetch`, `fetchStream`, `HttpClient` with TLS ALPN, HPACK, auto-gzip, and SSE), concurrent `serve`/`HttpListener` servers, and RFC 6455 `WebSocket` support on top of `std/net` (`net` permission for dependencies).
- [`std/time`](time.md) provides wall and monotonic clocks, UTC `DateTime` with ISO-8601 and HTTP date formatting, async `sleep`, `timeout`, and cooperative cancellation with `AbortController` and `AbortSignal`.

### Math, memory, randomness, and testing

- [`std/math`](math.md) exports mathematical constants, floating-point and trigonometric functions, integer helpers, and the `wrap`, `clamp`, and `safe` overflow namespaces.
- [`std/mem`](mem.md) exposes `Pointer<T>`, `Atomic<T>`, `Arena`, `volatile`, `alloc`, `free`, `sizeOf`, `alignOf`, alignment utilities, and inline `asm`.
- [`std/random`](random.md) provides a fast non-cryptographic floating-point generator (`random`).
- [`std/test`](test.md) provides `test` and `expect` for `*.test.jt` files run with `jolt test`.

Application code can import any standard module freely. Third-party dependencies listed in `jolt.json` must be explicitly granted any required capability (`fs`, `net`, `env`, `process`, or `unsafe`) before the compiler allows them to import restricted APIs.
