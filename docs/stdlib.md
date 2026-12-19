# Standard Library Reference (`std/*`)

Jolt ships a self-hosted standard library under `lib/std/` with zero external runtime dependencies. Every module is imported by its `"std/<name>"` specifier, and core types (`Array`, `View`, `Map`, `Set`, `Result`, `Ok`, `Err`, `console`, `Math`, `Number`) are available in every file without an import.

---

## Module Overview

| Module | Purpose |
| --- | --- |
| [`std/collections`](#stdcollections) | `Deque<T>`, `Pool<T>` / `Handle<T>`, `PriorityQueue<T>` |
| [`std/crypto`](#stdcrypto) | `sha256`, `hmacSha256`, `randomBytes`, Hex and Base64 codecs |
| [`std/fs`](#stdfs) | File and directory I/O (`readText`, `writeText`, `readBytes`, `readDir`, …) |
| [`std/http`](#stdhttp) | Async HTTP/HTTPS `fetch` client and `serve` server |
| [`std/io`](#stdio) | Stdin/stdout/stderr helpers, `TextEncoder`, `TextDecoder` |
| [`std/json`](#stdjson) | Typed `parse<T>` / `stringify` and dynamic `JsonValue` |
| [`std/math`](#stdmath) | Constants, float/integer/trig math, checked/wrapping arithmetic |
| [`std/mem`](#stdmem) | `Pointer<T>`, `Atomic<T>`, `Arena`, `volatile`, `alloc`/`free`, `sizeOf`/`alignOf`, alignment helpers, inline `asm` |
| [`std/net`](#stdnet) | Async `TcpListener`, `TcpStream`, and TLS (`tlsExchange`) |
| [`std/os`](#stdos) | CLI `args`, `env`, `exit`, `os`, `arch`, `target` |
| [`std/path`](#stdpath) | Cross-platform path manipulation (`join`, `normalize`, `basename`, `dirname`, `ext`) |
| [`std/process`](#stdprocess) | Subprocess execution (`Command`, `run`, `Output`, `cwd`, `pid`) |
| [`std/random`](#stdrandom) | Uniform pseudo-random floats (`random`) |
| [`std/regex`](#stdregex) | Linear-time PikeVM regular expressions (`RegExp`, `Match`) |
| [`std/test`](#stdtest) | Built-in test framework (`test`, `expect`) |
| [`std/time`](#stdtime) | Wall/monotonic clocks, async `sleep`, `AbortController` / `AbortSignal` |

---

## Core Prelude (Always Available)

- **Collections:** `T[]` (dynamic array), `View<T>` (zero-copy slice/lazy filter view), `Map<K, V>`, `Set<T>`
- **Error handling:** `Result<T, E>`, `Ok(value)`, `Err(error)`
- **Concurrency:** `Promise<T>`, `Promise.all`, `Promise.race`, `Promise.allSettled`, `Channel<T>`, `Shared<T>`, `Weak<T>`
- **Built-ins:** `console.log`, `console.warn`, `console.error`, `Math.*`, `Number.isNaN`, `Number.isFinite`, `panic(message)`

---

## `std/collections`

**Exports:** `Deque`, `Pool`, `Handle`, `PriorityQueue`

Data structures for queues, graphs/arenas, and priority scheduling without garbage collection.

- `Deque<T>`: O(1) ring-buffer double-ended queue (`pushBack`, `pushFront`, `popBack`, `popFront`, `length`).
- `Pool<T>` & `Handle<T>`: Generational index pool for graph/tree structures without cyclic references.
- `PriorityQueue<T>`: Binary min-heap keyed by a custom comparator.

```ts
import { Deque } from "std/collections";

function main(): void {
  const q = new Deque<number>();
  q.pushBack(10);
  q.pushFront(5);
  console.log(q.popFront() ?? 0);
}
```

---

## `std/crypto`

**Exports:** `sha256`, `sha256Bytes`, `hmacSha256`, `hmacSha256Bytes`, `randomBytes`, `toHex`, `fromHex`, `toBase64`, `fromBase64`, `CryptoError`

Pure-Jolt SHA-256, HMAC-SHA256, OS CSPRNG (`getrandom` / `arc4random_buf` / `BCryptGenRandom`), Hex, and Base64 codecs.

```ts
import { sha256, toBase64, randomBytes } from "std/crypto";

function main(): void {
  const digest = sha256("hello");
  const token = toBase64(randomBytes(16));
  console.log(`${digest.first(12)} ${token.byteLength}`);
}
```

---

## `std/fs`

**Exports:** `readText`, `writeText`, `readBytes`, `writeBytes`, `exists`, `isFile`, `isDir`, `createDir`, `readDir`, `removeFile`, `removeDir`, `IoError`

Cross-platform filesystem operations returning `Result<T, IoError>`. Requires `"fs"` permission for external dependencies.

```ts
import { readText, writeText, removeFile, IoError } from "std/fs";

function main(): Result<void, IoError> {
  try writeText("/tmp/jolt-doc-example.txt", "hello");
  const text = try readText("/tmp/jolt-doc-example.txt");
  console.log(text);
  try removeFile("/tmp/jolt-doc-example.txt");
  return Ok();
}
```

---

## `std/http`

**Exports:** `fetch`, `serve`, `Request`, `Response`, `FetchOptions`, `ServeOptions`, `HttpServer`, `HttpError`

Async HTTP/1.1 client (with HTTPS/TLS support) and multi-core HTTP server.

```ts
import { serve, Response, HttpError } from "std/http";

async function startServer(): Promise<Result<void, HttpError>> {
  const server = try serve({ port: 8080 }, (req) => {
    if (req.path === "/health") {
      return Response.json("{\"ok\":true}");
    }
    return Response.text("Not Found", 404);
  });
  server.close();
  return Ok();
}
```

---

## `std/io`

**Exports:** `readLine`, `readAll`, `readAllBytes`, `writeStdout`, `writeStderr`, `TextEncoder`, `TextDecoder`, `IoError`, `Utf8Error`

Standard stream I/O and UTF-8 encoding/decoding between `string` and `Bytes` (`u8[]`).

```ts
import { TextEncoder, TextDecoder, Utf8Error } from "std/io";

function roundTrip(): Result<string, Utf8Error> {
  const bytes = TextEncoder.encode("Jolt");
  return TextDecoder.decode(bytes);
}
```

---

## `std/json`

**Exports:** `parse<T>` (compiler intrinsic), `stringify` (compiler intrinsic), `parseValue`, `JsonValue`, `JsonError`

Compile-time typed JSON deserialization and serialization, plus dynamic `JsonValue` parsing.

```ts
import { parse, stringify, JsonError } from "std/json";

type Config = { host: string; port: number };

function loadConfig(raw: string): Result<string, JsonError> {
  const cfg = try parse<Config>(raw);
  return Ok(stringify(cfg));
}
```

---

## `std/math`

**Exports:**
- **Constants:** `PI`, `TAU`, `E`, `LN2`, `LN10`, `LOG2E`, `LOG10E`, `SQRT2`, `SQRT1_2`, `EPSILON`, `INFINITY`, `NEG_INFINITY`, `NAN`
- **Floating-point:** `abs`, `min`, `max`, `floor`, `ceil`, `round`, `trunc`, `fract`, `sign`, `sqrt`, `cbrt`, `pow`, `exp`, `exp2`, `expm1`, `log`, `log2`, `log10`, `log1p`, `mulAdd`, `copysign`, `lerp`, `inverseLerp`, `smoothstep`, `clampValue`, `isNaN`, `isFinite`, `isInfinite`
- **Trigonometry:** `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh`, `hypot`, `degToRad`, `radToDeg`
- **Integer helpers:** `gcd`, `lcm`, `isPowerOfTwo`, `nextPowerOfTwo`
- **Overflow-mode intrinsics:** `wrap`, `clamp`, `safe`

---

## `std/mem`

**Exports:** `Pointer`, `Atomic`, `Arena`, `volatile`, `alloc`, `free`, `sizeOf`, `alignOf`, `alignUp`, `alignDown`, `isAligned`, `asm`

Low-level memory primitives, bump arenas, atomic operations, alignment helpers, and inline assembly. See [Low-Level Programming](low-level.md) for usage and `unsafe` requirements.

---

## `std/net`

**Exports:** `TcpListener`, `TcpStream`, `tlsExchange`, `NetError`

Non-blocking TCP sockets integrated with Jolt's native `epoll` / `kqueue` / `WSAPoll` event reactor, plus TLS client exchange. Requires `"net"` permission for external dependencies.

---

## `std/os`

**Exports:** `args`, `program`, `env`, `exit`, `os`, `arch`, `target`

- `args(): string[]` — Command-line arguments passed after the executable name.
- `program(): string` — Path/name of the running executable (`argv[0]`).
- `env(name: string): string?` — Read an environment variable (`null` if unset).
- `exit(code: number): never` — Terminate the process with an exit code.
- `os()`, `arch()`, `target()` — Compile-time target platform identifiers.

---

## `std/path`

**Exports:** `join`, `normalize`, `basename`, `dirname`, `ext`, `isAbsolute`

Cross-platform path manipulation (handles POSIX `/` and Windows `\` / drive letters).

---

## `std/process`

**Exports:** `Command`, `run`, `Output`, `ProcessError`, `cwd`, `pid`

Spawn child processes, capture stdout/stderr/exit status, query working directory and PID. Requires `"process"` permission for external dependencies.

```ts
import { Command, ProcessError } from "std/process";

function checkVersion(): Result<string, ProcessError> {
  const cmd = new Command("jolt");
  cmd.arg("--version");
  const out = try cmd.output();
  return Ok(out.stdout.trim());
}
```

---

## `std/random`

**Exports:** `random`

Returns a uniform floating-point value in `[0, 1)`. For cryptographic randomness, use `randomBytes` from `std/crypto`.

---

## `std/regex`

**Exports:** `RegExp`, `Match`, `RegexError`

Linear-time PikeVM regex engine (immune to catastrophic backtracking).

```ts
import { RegExp, RegexError } from "std/regex";

function findNumbers(text: string): Result<string[], RegexError> {
  const re = try RegExp.compile("[0-9]+");
  return Ok(re.findAll(text));
}
```

---

## `std/test`

**Exports:** `test`, `expect`, `Expectation`

Built-in test runner primitives used in `*.test.jt` files and executed via `jolt test`.

```ts
import { test, expect } from "std/test";

test("addition works", () => {
  expect(2 + 2).toBe(4);
});
```

---

## `std/time`

**Exports:** `nowMs`, `monotonicMs`, `sleep`, `AbortController`, `AbortSignal`, `TimeoutError`

Wall-clock timestamps (`nowMs`), monotonic timers (`monotonicMs`), async non-blocking `sleep(ms)`, and cooperative cancellation via `AbortController` / `AbortSignal`.
