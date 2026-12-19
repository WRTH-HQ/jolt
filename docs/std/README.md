[← Documentation Home](../README.md) · [Getting Started](../getting-started.md) · [CLI & Package Manager](../cli.md)

# The Jolt Standard Library (`std`)

The Jolt Standard Library is a self-hosted collection of modules shipped with every Jolt toolchain under `lib/std/`. It provides cross-platform filesystem, networking, HTTP/HTTPS, cryptography, regular expressions, JSON, collections, process management, time, and low-level memory primitives — all written in Jolt with zero external runtime dependencies.

---

## Prelude (Available Without Import)

The following types, constructors, and globals are available in every `.jt` file automatically:

| Symbol | Category | Description |
| --- | --- | --- |
| `T[]`, `View<T>` | Collections | Heap-allocated growable array and zero-copy borrowed slice/filter view |
| `Map<K, V>`, `Set<T>` | Collections | Insertion-ordered hash map and hash set |
| `Result<T, E>`, `Ok`, `Err` | Error handling | Explicit success/failure return type |
| `Promise<T>`, `Channel<T>`, `Shared<T>`, `Weak<T>` | Concurrency | Multi-core tasks, bounded/unbounded channels, shared ownership |
| `Bytes` | Alias | Shorthand for `u8[]` |
| `console` | Output | `console.log`, `console.warn`, `console.error` |
| `Math`, `Number` | Numerics | Standard math functions and `Number.isNaN` / `Number.isFinite` |
| `panic(message)` | Control | Abort the current task/program with a diagnostic message |

---

## Modules

| Module | Permission | Summary |
| --- | --- | --- |
| [`std/collections`](collections.md) | — | `Deque<T>`, generational `Pool<T>` / `Handle`, binary heap `PriorityQueue<T>` |
| [`std/crypto`](crypto.md) | — | `sha256`, `hmacSha256`, OS CSPRNG `randomBytes`, Hex & Base64 codecs |
| [`std/fs`](fs.md) | `fs` | Filesystem reads, writes, directory listing, metadata checks, `IoError` |
| [`std/http`](http.md) | `net` | Async HTTP/1.1 & HTTPS `fetch` client and `serve` server |
| [`std/io`](io.md) | — | Stdin/stdout/stderr helpers, `TextEncoder`, `TextDecoder`, `Utf8Error` |
| [`std/json`](json.md) | — | Compile-time typed `parse<T>` / `stringify` and dynamic `JsonValue` |
| [`std/math`](math.md) | — | Mathematical constants, float/trig/integer functions, `wrap`/`clamp`/`safe` |
| [`std/mem`](mem.md) | `unsafe` (for raw ops) | `Pointer<T>`, `Atomic<T>`, `Arena`, `volatile`, `asm`, alignment utilities |
| [`std/net`](net.md) | `net` | Async `TcpListener`, `TcpStream`, and TLS (`tlsExchange`) |
| [`std/os`](os.md) | `env` (for `env()`) | CLI `args`, `program`, `env`, `exit`, and compile-time target introspection |
| [`std/path`](path.md) | — | Cross-platform path joining, normalization, basename, dirname, extension |
| [`std/process`](process.md) | `process` | Subprocess `Command` builder, `run`, `Output`, `cwd`, `pid` |
| [`std/random`](random.md) | — | Fast uniform floating-point pseudo-random generator |
| [`std/regex`](regex.md) | — | Linear-time PikeVM `RegExp` matching, capture groups, and replacement |
| [`std/test`](test.md) | — | Built-in `test` and `expect` assertions for `jolt test` |
| [`std/time`](time.md) | — | Wall/monotonic clocks, async `sleep`, `timeout`, `AbortController`/`AbortSignal` |

> **Permissions:** Application code has full access to every module. Third-party dependencies in `jolt.json` must be explicitly granted the listed permission (`fs`, `net`, `env`, `process`, `unsafe`) before importing restricted modules. See [Projects & Permissions](../projects.md#what-a-dependency-is-allowed-to-do).
