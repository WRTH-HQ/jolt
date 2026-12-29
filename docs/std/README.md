# The Jolt Standard Library

The Jolt standard library (`lib/std/`) ships with every toolchain and is written in Jolt with no external runtime dependencies. Every module is imported by its `"std/<name>"` path and compiles alongside your application into a single native binary.

## The prelude

Core types and globals are always in scope without an import: dynamic arrays (`T[]`), zero-copy borrowed views (`View<T>`), insertion-ordered hash collections (`Map<K, V>` and `Set<T>`), byte buffers (`Bytes`, an alias for `u8[]`), explicit error results (`Result<T, E>`, `Ok`, `Err`, and the built-in `Error` interface implemented by all stdlib errors), concurrency handles (`Promise<T>`, `Channel<T>`, `Shared<T>`, `Weak<T>`), `console`, `Math`, `Number`, and `panic`.

## Modules

### Data structures and text

- [`std/cli`](cli.md) provides a typed command-line flag/option parser (`Cli`, `ParsedArgs`), automatic `--help` formatting, and `Ansi` terminal color helpers.
- [`std/collections`](collections.md) provides `Deque<T>`, generational `Pool<T>` and `Handle`, the binary min-heap `PriorityQueue<T>`, and SoA containers `MultiArray2`, `MultiArray3`, and `MultiArray4`.
- [`std/compress`](compress.md) implements pure-Jolt RFC 1951 `Deflate`, RFC 1950 `Zlib`, RFC 1952 `Gzip`, and `Checksum` (`crc32`, `adler32`).
- [`std/iter`](iter.md) provides lazy, zero-intermediate-allocation iterators (`Iterator<T>`, `Iter.range`, `RangeIter`, `ArrayIter<T>`, `RepeatIter<T>`).
- [`std/json`](json.md) provides compile-time typed `Json.parse<T>` and `Json.stringify` as well as dynamic `Json.parseValue` and `JsonValue`.
- [`std/log`](log.md) provides a structured leveled `Logger` (`Log`, `LogLevel`, text and JSON output, `withFields`, `JOLT_LOG`). Requires the `io` permission for third-party dependencies.
- [`std/regex`](regex.md) implements a linear-time PikeVM regular expression engine (`RegExp`, `Match`) that avoids catastrophic backtracking.
- [`std/crypto`](crypto.md) provides `Sha256`, `Sha512`, HMAC, `Pbkdf2`, `Hkdf`, `AesGcm`, `Ed25519`, `X25519`, `Crypto` (`randomBytes`, `uuid`, `secureEqual`, `secureEqualText`), and `Hex` and `Base64` codecs.

### Filesystem, streams, and processes

- [`std/fs`](fs.md) provides `Fs` file and directory operations (`Fs.readText`, `Fs.writeText`, `Fs.walk`, `Fs.createTempDir`), streaming RAII `File` handles (`File.open`, `File.close`, `File.chmod`), `Symlink`, and `FileInfo` metadata. Requires the `fs` permission for third-party dependencies.
- [`std/io`](io.md) covers `Stdin`, `Stdout`, and `Stderr` streams, composable `Reader`/`Writer` interfaces (`Io`, `ByteBuffer`), and `Utf8` for UTF-8 conversion.
- [`std/path`](path.md) provides `Path` for cross-platform lexical path joining, normalization, and extension/directory splitting.
- [`std/os`](os.md) provides `Os` (arguments, host info, directories, exit, target introspection), `Env` (`Env.get`, `Env.set`, `Env.remove`), and `Signal` (`Signal.listen`, `Signal.onShutdown`) (`os` permission for dependencies).
- [`std/process`](process.md) provides `Command` and `Process` (`Process.run`, `Process.cwd`, `Process.setCwd`, `Process.pid`), streaming piped stdio through `Child`, and captured `Output` (`os` permission for dependencies).

### Networking and time

- [`std/net`](net.md) provides `Dns` resolution and non-blocking `TcpListener`, `TcpStream`, `UdpSocket`, `UnixListener`, `UnixStream`, `TlsListener`, and `TlsStream` integrated with the native event reactor (`net` permission for dependencies).
- [`std/http`](http.md) provides `Http` (`Http.fetch`, `Http.fetchStream`, `Http.serve`, `Http.serveAsync`), `HttpClient` (TLS ALPN, HPACK, auto-gzip, SSE), `HttpListener`, `Router`, `Cookie`, `Multipart`, `Static`, and RFC 6455 `WebSocket` (`net` permission for dependencies).
- [`std/time`](time.md) provides `Time` (`Time.nowMs`, `Time.monotonicMs`, `Time.sleep`, `Time.timeout`), UTC `DateTime` and `ZonedDateTime` with ISO-8601 and HTTP date formatting, and cooperative cancellation with `AbortController` and `AbortSignal`.

### Math, memory, randomness, and testing

- [`std/math`](math.md) exports `Float` (constants like `Float.PI`, floating-point and trigonometric helpers), `Int` integer helpers, arbitrary-precision `BigInt`, and the `wrap`, `clamp`, and `safe` overflow namespaces.
- [`std/mem`](mem.md) exposes `Pointer<T>`, `Atomic<T>`, `Arena` (`slice<T>` and `alloc<T>`), `Mem` alignment utilities, `volatile`, `alloc`, `free`, `sizeOf`, `alignOf`, and inline `asm`.
- [`std/random`](random.md) provides `Random` (`Random.float`, `Random.int`, `Random.bool`), a fast non-cryptographic generator.
- [`std/test`](test.md) provides `test`, `testAsync`, `describe`, `bench`, `Assert`, `expect`, `Suite`, and deterministic async scheduling (`Test`) for `*.test.jt` files run with `jolt test`.

Application code can import any standard module freely. Third-party dependencies listed in `jolt.json` must be explicitly granted any required capability (`fs`, `net`, `os`, `io`, or `unsafe`) before the compiler allows them to import restricted APIs.
