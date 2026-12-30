# TypeScript Gotchas & Quick Reference

Jolt looks like TypeScript on the surface, but it compiles ahead-of-time to native machine code with no garbage collector, no runtime exceptions, and no implicit coercion. If you (or an AI coding agent) are coming from TypeScript, keep these rules in mind to write code that compiles on the first try.

## Top differences from TypeScript

| TypeScript habit | Jolt rule | Example |
| --- | --- | --- |
| `x?: number` / `T \| undefined` | No `undefined`; use nullable `T?` and `null` | `x: number?` |
| `==` / `!=` | Strict equality only (`===` / `!==`) | `a === b` |
| `try { ... } catch (e)` / `throw` | Explicit `Result<T, E>` with `try` and `catch` | `const v = try read()` |
| `any` / `unknown` | Static types everywhere; use generics or unions | `function id<T>(x: T): T` |
| `var` | Only `const` and `let` | `let count: usize = 0;` |
| Top-level executable code | Programs start at `function main(): void` (except `*.test.jt`) | `function main(): void { ... }` |
| Implicit integer/float mixing | Explicit `as` casts between `number` (`f64`), `f32`, `i32`, `usize`, etc. | `(arr.length as usize)` |
| `parseInt(s)` / `parseFloat(s)` | Typed `T.parse(s)` returning `T?` | `i32.parse("42") ?? 0` |
| `process.argv` / `process.env` | Import `Os` / `Env` from `"std/os"` | `Env.get("HOME")` |
| `new Error("msg")` | Implement built-in `Error` interface (no import needed) | `class AppError implements Error` |
| Free mutation of parameters | Modes (`mut`/`own`) are inferred on regular functions; write them on interfaces, function types, or public contracts | `function push(mut xs: i32[])` |
| Implicit deep copying | Values move on ownership transfer; call `.clone()` when keeping both | `const copy = text.clone();` |

## Entry point and types

Every runnable program defines `function main(): void` (or `async function main(): Promise<void>`). Integer division with `/` yields `number` (`f64`); use `a.div(b)` for integer division (or `Math.floor` for floats).

```ts
function main(): void {
  const port: u16 = u16.parse("8080") ?? 3000;
  const label: string? = null;
  const host = label ?? "127.0.0.1";
  console.log(`${host}:${port}`);
}
```

## Error handling (`Result`, `try`, `catch`)

Jolt has no `throw`. Fallible functions return `Result<T, E>` (`Ok(value)` or `Err(error)`). You never need to import `Result`, `Ok`, `Err`, or the built-in `Error` interface. They are always in scope, and every standard library error type implements `Error` (`{ message: string }`).

- Propagate an error out of a function returning `Result`: `const text = try Fs.readText(path);`
- Recover with a fallback value: `const text = Fs.readText(path) catch "";`
- Recover with a block (must exit via `return`, `break`, `continue`, or `panic`): `const text = Fs.readText(path) catch (e) { console.error(e.message); return; };`
- Inspect directly: check `res.ok`, then read `res.value` or `res.error.message`.

```ts
import { Fs } from "std/fs";

function loadConfig(path: string): Result<string, Error> {
  const raw = try Fs.readText(path);
  return Ok(raw.trim());
}

function main(): void {
  const cfg = loadConfig("config.txt") catch (err) {
    console.error(`failed: ${err.message}`);
    return;
  };
  console.log(cfg);
}
```

## Ownership, borrowing, and `.clone()`

Jolt manages memory deterministically at compile time without a garbage collector or lifetime annotations:

- Parameters are **borrowed read-only** by default, and the compiler infers `mut` or `own` from the function body.
- You can write `mut` (mutates in place) or `own` (takes ownership) explicitly on any parameter, and they are required on interfaces, function types, `@extern("C")` declarations, and functions that consume and return an argument.
- Primitive numbers, booleans, strings, and enums copy automatically. Do not call `.clone()` on primitives (`jolt lint` flags unnecessary `.clone()` calls).
- Owned values (arrays, objects, classes, maps, sets) move when stored or passed to `own` parameters. Call `.clone()` only when you need to keep using the original afterwards.
- Use `@mustUse` to warn on ignored return values, and `@linear` on a `class` when every instance must be explicitly consumed instead of dropped at scope exit.

```ts
function pushGreeting(mut out: string[], name: string): void {
  out.push(`hello, ${name}`);
}

function main(): void {
  const lines: string[] = [];
  const user = "jolt";
  pushGreeting(lines, user);
  console.log(`${user}: ${lines[0]}`);
}
```

## Standard library (`Noun.verb`) cheat sheet

All standard library modules follow a `Noun.verb` style. Import only the noun class you need; unused modules and functions are excluded from your binary.

| Module | Primary nouns & common calls |
| --- | --- |
| `"std/fs"` | `Fs.readText`, `Fs.writeText`, `Fs.readBytes`, `Fs.writeBytes`, `Fs.exists`, `Fs.isFile`, `Fs.isDir`, `Fs.readDir`, `Fs.createDir`, `Fs.remove`, `Fs.removeDir`, `Fs.walk`, `Fs.stat`, `Fs.createTempDir`, `File.open`, `Symlink` |
| `"std/path"` | `Path.join`, `Path.dirname`, `Path.basename`, `Path.ext`, `Path.normalize`, `Path.isAbsolute` |
| `"std/os"` | `Os.args`, `Os.program`, `Os.name`, `Os.arch`, `Os.target`, `Os.homeDir`, `Os.tempDir`, `Os.cpuCount`, `Os.exit`, `Env.get`, `Env.set`, `Env.remove`, `Signal.listen`, `Signal.onShutdown` |
| `"std/process"` | `Process.run`, `Process.cwd`, `Process.setCwd`, `Process.pid`, `new Command(prog)` |
| `"std/io"` | `Io.readAll`, `Io.readLine`, `Io.forEachLine`, `Io.copy`, `Stdin`, `Stdout`, `Stderr`, `Utf8.encode`, `Utf8.decode`, `ByteBuffer` |
| `"std/json"` | `Json.parse<T>(text)`, `Json.stringify(val)`, `Json.parseValue(text)` |
| `"std/http"` | `Http.fetch`, `Http.fetchStream`, `Http.serve`, `Http.serveAsync`, `HttpClient`, `HttpListener`, `Router`, `Cookie`, `Multipart`, `Static`, `WebSocket` |
| `"std/net"` | `Dns.lookup`, `TcpListener`, `TcpStream`, `UdpSocket`, `UnixListener`, `UnixStream`, `TlsListener`, `TlsStream` |
| `"std/time"` | `Time.nowMs`, `Time.monotonicMs`, `Time.sleep`, `Time.timeout`, `DateTime`, `ZonedDateTime`, `AbortController` |
| `"std/crypto"` | `Sha256.hash`, `Sha256.hmac`, `Sha512`, `Pbkdf2`, `Hkdf`, `AesGcm`, `Ed25519`, `X25519`, `Crypto.randomBytes`, `Crypto.uuid`, `Crypto.secureEqual`, `Hex`, `Base64` |
| `"std/compress"` | `Gzip.compress`, `Gzip.decompress`, `Zlib`, `Deflate`, `Checksum.crc32`, `Checksum.adler32` |
| `"std/regex"` | `RegExp.compile(pat)`, `re.test(s)`, `re.match(s)`, `re.findAll(s)`, `re.replace(s, rep)` |
| `"std/collections"` | `Deque<T>`, `Pool<T>`, `PriorityQueue<T>` (plus prelude `Map<K, V>`, `Set<T>`, `T[]`, `View<T>`, `MultiArray<T>`) |
| `"std/cli"` | `Cli`, `ParsedArgs`, `Ansi` (`Ansi.bold`, `Ansi.red`, `Ansi.green`, `Ansi.isTty`, `Ansi.enabled`) |
| `"std/log"` | `Log`, `Logger`, `LogLevel` |
| `"std/math"` | `Float` (`Float.PI`, `Float.sin`, `Float.lerp`, ...), `Int`, `BigInt`, `wrap`, `clamp`, `safe` (plus prelude `Math`) |
| `"std/mem"` | `Mem`, `Pointer<T>`, `Atomic<T>`, `Arena`, `alloc`, `realloc`, `free`, `sizeOf`, `alignOf`, `volatile`, `asm` |
| `"std/random"` | `Random.float`, `Random.int`, `Random.bool` |
| `"std/test"` | `test`, `testAsync`, `describe`, `skip`, `bench`, `Assert` (`Assert.ok`, `Assert.eq`, `Assert.ne`, `Assert.fail`), `expect` |

## CLI workflow for developers and AI agents

Jolt's CLI gives fast, structured feedback for both terminals and automated loops:

- **Typecheck fast (human or JSON):** `jolt check main.jt` or `jolt check --json main.jt`
- **Auto-apply compiler fixes:** `jolt fix main.jt` (preview with `jolt fix --dry-run main.jt`)
- **Lint for dead code and warnings:** `jolt lint main.jt` (strict in CI: `jolt lint --deny-warnings --json main.jt`, dead code only: `jolt lint --dead main.jt`)
- **Run tests & coverage:** `jolt test` (filter with `-k <pat>`, list with `--list`, rerun only failures with `--failed`, find bottlenecks with `--slowest 5`, measure function/branch coverage with `--coverage`, check for leaks with `--check-memory`)
- **Run release benchmarks & track regressions:** `jolt bench --save base.json` and `jolt bench --compare base.json`
- **Generate API docs:** `jolt doc` (HTML by default, or `--format md`)
- **Format in standard layout:** `jolt fmt main.jt` (check-only: `jolt fmt --check main.jt`)
- **Build debug vs release:** `jolt build main.jt` (full stack traces on crash + DWARF debug info) or `jolt build --release main.jt` (zero-overhead optimized binary)
