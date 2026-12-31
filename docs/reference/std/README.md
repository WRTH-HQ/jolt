# Standard Library

The Jolt standard library (`lib/std/`) is written in Jolt with no external runtime dependencies and ships with every toolchain. Import any module by its `"std/<name>"` path.

## Global prelude

These types, constructors, and globals are always in scope without an `import`:

| Category | Symbols |
| --- | --- |
| Collections & text | `string`, `StringPos`, `T[]`, `Array<T, N>`, `View<T>`, `Bytes` (`u8[]`), `Map<K, V>`, `Set<T>` |
| Errors & optionals | `Result<T, E>`, `Ok`, `Err`, `Error`, `null`, `panic` |
| Concurrency | `Promise<T>`, `Channel<T>`, `Shared<T>`, `Weak<T>`, `TaskGroup`, `spawn`, `blocking`, `isolate` |
| Built-in interfaces | `Copy`, `Clone`, `Equatable`, `Comparable`, `Hashable`, `Disposable`, `Error` |
| Utility types | `Partial<T>`, `Pick<T, K>`, `Omit<T, K>`, `Readonly<T>` |
| Globals | `console` (`io` permission for dependencies), `Math`, `Number` |

See [Types & Collections](../types.md) and [Errors & Concurrency](../errors-and-concurrency.md) for prelude details.

## Modules

Application code may import any safe `std/*` module directly. Third-party dependencies must be explicitly granted the listed permission in `jolt.json` under `"allow"`.

### Data structures, iteration, and text

| Module | Permission | Key exports |
| --- | --- | --- |
| [`std/cli`](cli.md) | None | `Cli`, `ParsedArgs`, `CliError`, `Ansi` |
| [`std/collections`](collections.md) | None | `Deque<T>`, `Pool<T>`, `Handle<T>`, `PriorityQueue<T>`, `MultiArray<T>` |
| [`std/compress`](compress.md) | None | `Deflate`, `Zlib`, `Gzip`, `Checksum`, `CompressError` |
| [`std/crypto`](crypto.md) | None | `Crypto`, `Sha256`, `Sha384`, `Sha512`, `Sha3_256`, `Sha3_512`, `Blake2b`, `Blake3`, `Hmac`, `Pbkdf2`, `Hkdf`, `Argon2id`, `Scrypt`, `AesGcm`, `Aes128Gcm`, `AesCtr`, `AesCbc`, `ChaCha20Poly1305`, `XChaCha20Poly1305`, `Ed25519`, `X25519`, `Ed448`, `X448`, `P256`, `P384`, `P521`, `Secp256k1`, `Rsa`, `MlKem768`, `X25519MlKem768`, `Pem`, `X509`, `Hex`, `Base64`, `CryptoError` (plus `std/crypto/tls` for `Tls`, `TlsConn`, `Quic`) |
| [`std/iter`](iter.md) | None | `Iterator<T>`, `Iter`, `RangeIter`, `ArrayIter<T>`, `RepeatIter<T>` |
| [`std/json`](json.md) | None | `Json`, `JsonValue`, `JsonError` |
| [`std/log`](log.md) | `io` | `Log`, `Logger`, `LogLevel`, `LogField` |
| [`std/regex`](regex.md) | None | `RegExp`, `Match`, `RegexError` |

### Filesystem, streams, and OS

| Module | Permission | Key exports |
| --- | --- | --- |
| [`std/fs`](fs.md) | `fs` | `Fs`, `File`, `Symlink`, `FileInfo`, `IoError` |
| [`std/io`](io.md) | `io` (streams) | `Stdin`, `Stdout`, `Stderr`, `Reader`, `Writer`, `Io`, `ByteBuffer`, `Utf8`, `Utf8Error` |
| [`std/os`](os.md) | `os` | `Os`, `Env`, `Signal` |
| [`std/path`](path.md) | None | `Path` |
| [`std/process`](process.md) | `os` | `Process`, `Command`, `Child`, `Output`, `ProcessError` |

### Networking and time

| Module | Permission | Key exports |
| --- | --- | --- |
| [`std/http`](http.md) | `net` | `Http`, `HttpClient`, `HttpListener`, `Request`, `Response`, `Router`, `Cookie`, `Multipart`, `Static`, `WebSocket`, `HttpError` |
| [`std/net`](net.md) | `net` | `Dns`, `TcpListener`, `TcpStream`, `UdpSocket`, `UnixListener`, `UnixStream`, `Tls`, `TlsListener`, `TlsStream`, `NetError` |
| [`std/time`](time.md) | None | `Time`, `DateTime`, `ZonedDateTime`, `TimeZone`, `AbortController`, `AbortSignal`, `TimeoutError`, `DateTimeError` |

### Math, memory, randomness, and testing

| Module | Permission | Key exports |
| --- | --- | --- |
| [`std/math`](math.md) | None | `Float`, `Int`, `BigInt`, `BigIntError`, `wrap`, `clamp`, `safe` |
| [`std/mem`](mem.md) | `unsafe` | `Pointer<T>`, `Atomic<T>`, `Arena`, `Mem`, `volatile`, `alloc`, `realloc`, `free`, `sizeOf`, `alignOf`, `asm` |
| [`std/random`](random.md) | None | `Random` |
| [`std/test`](test.md) | None | `test`, `testAsync`, `describe`, `skip`, `bench`, `expect`, `Assert`, `Suite`, `Test` |
