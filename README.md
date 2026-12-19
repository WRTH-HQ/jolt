# Jolt

**A systems programming language with TypeScript's syntax, inferred ownership, and native LLVM 21 performance — no garbage collector.**

> Latest release: (`v0.8.2`) · Self-hosted compiler & stdlib · LLVM 21 · Linux, macOS, Windows, Android, iOS

Jolt brings the ergonomics of TypeScript to systems programming: CLI tools, high-throughput servers, databases, libraries, and embedded/freestanding code. You write familiar TypeScript syntax and get deterministic memory management, data-race-free multi-core concurrency, and standalone native binaries.

---

## Why Jolt?

- **TypeScript syntax, zero GC:** Familiar `const`/`let`, classes, interfaces, generics, union narrowing, `async`/`await`, `Map`/`Set`, and `console.log` — compiled directly to native machine code via LLVM 21.
- **Inferred ownership & borrowing:** Rust-grade memory safety without lifetime annotations. Memory is freed deterministically at the end of scope, and views (`slice`, `filter`) are zero-copy.
- **Safe, multi-core concurrency:** Work-stealing `async`/`await` tasks backed by `epoll` / `kqueue` / `WSAPoll`, plus `spawn`, `Channel<T>`, `Shared<T>`, and `isolate` crash containment.
- **Batteries-included toolchain:** Single `jolt` binary with compiler, package manager (`init`, `add`, `remove`, `install`), test runner, formatter, LSP, incremental cache, parallel codegen (`--jobs`), and cross-compilation (`--target`).

## Quick Install

Prebuilt standalone releases bundle the `jolt` compiler, LLVM, `libjolt_core`, and `lib/std/` — **no separate LLVM installation required**.

**Linux & macOS:**

```bash
curl -fsSL https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.sh | bash
```

**Windows (PowerShell):**

```powershell
powershell -c "irm https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.ps1 | iex"
```

Verify your install:

```bash
jolt --version
```

## Quick Look

```ts
import { readText, IoError } from "std/fs";
import { args } from "std/os";

type Entry = { word: string; count: number };

function countWords(text: string): Map<string, number> {
  const counts = new Map<string, number>();
  for (const line of text.split("\n")) {
    for (const word of line.toLowerCase().split(" ")) {
      if (word === "") continue;
      counts.set(word, (counts.get(word) ?? 0) + 1);
    }
  }
  return counts;
}

function main(): Result<void, IoError> {
  const path = args().at(0) ?? "README.md";
  const text = try readText(path);

  const entries: Entry[] = [];
  for (const [word, count] of countWords(text)) {
    entries.push({ word, count });
  }
  entries.sort((a, b) => b.count - a.count);

  for (const e of entries.slice(0, 10)) {
    console.log(`${e.count}\t${e.word}`);
  }
  return Ok();
}
```

Run it directly or compile an optimized native binary:

```bash
jolt run examples/words.jt README.md
jolt build --release examples/words.jt -o words
```

No garbage collector pauses, zero-copy `slice`, explicit `Result` error propagation via `try`, and deterministic cleanup when `main` returns.

## TypeScript vs. Jolt

| Concept | TypeScript | Jolt |
| --- | --- | --- |
| Memory management | Garbage collector | Inferred ownership; freed at end of scope |
| Optional values | `x?: string`, `undefined`, `null` | `x: string?` (`null` only; `undefined`/`any` removed) |
| Numbers | `number` (`f64`) only | `number` (`f64`), `f32`, `i8`–`i64`, `u8`–`u64`, `isize`/`usize` |
| Error handling | `throw` / `try { } catch { }` | `Result<T, E>` with `try f()` and `f() catch ...` |
| Equality | `===` compares object identity | `===` compares values; `==` removed |
| Strings | UTF-16 indexed by number | UTF-8; slice via search positions or `.first(n)` |
| Concurrency | Single-threaded event loop | Multi-core work-stealing tasks + `Channel<T>` / `Shared<T>` |
| Inheritance | Class `extends` | Interfaces and composition |
| Security | Unbounded dependency access | Opt-in per-dependency permissions in `jolt.json` |

See [Design Decisions](docs/decisions.md) for the complete list and rationale.

## Documentation

Start with **[The Jolt Documentation](docs/README.md)** — organized like Rust's documentation into Getting Started, The Jolt Book, per-module Standard Library Reference, and Tooling Guides:

- **Getting Started:** [Installation, Hello World & First Project](docs/getting-started.md)
- **The Jolt Book:** [Basics](docs/basics.md) · [Types](docs/types.md) · [Objects & Generics](docs/objects.md) · [Ownership](docs/ownership.md) · [Errors](docs/errors.md) · [Concurrency](docs/concurrency.md) · [Low-Level & Unsafe](docs/low-level.md) · [Projects & Modules](docs/projects.md)
- **Standard Library (`std`):** [Full Module Index](docs/std/README.md) ([`fs`](docs/std/fs.md), [`http`](docs/std/http.md), [`net`](docs/std/net.md), [`json`](docs/std/json.md), [`crypto`](docs/std/crypto.md), [`regex`](docs/std/regex.md), [`collections`](docs/std/collections.md), [`time`](docs/std/time.md), [`mem`](docs/std/mem.md), …)
- **Tooling & Platforms:** [CLI & Package Manager](docs/cli.md) · [Cross-Compilation & C FFI](docs/cross-compilation.md)
- **Architecture:** [Design Decisions](docs/decisions.md) · [Roadmap](docs/roadmap.md)

## Supported Targets

| Platform | Architectures | Emitted Outputs |
| --- | --- | --- |
| Linux | `x86_64`, `aarch64` | Executable, `.so`, `.a`, `.o`, `.bc` |
| macOS | `arm64`, `x86_64` | Executable, `.dylib`, `.a`, `.o`, `.bc` |
| Windows | `x86_64`, `aarch64` (native Win32, zero `winpthreads`) | `.exe`, `.dll`, `.a`, `.o`, `.bc` |
| Android | `arm64`, `x64` (Android NDK) | Executable, `.so`, `.a`, `.o`, `.bc` |
| iOS | `arm64`, Simulator (`arm64`) | Executable, `.dylib`, `.a`, `.o`, `.bc` |
| Freestanding | Any target (`"runtime": "none"`) | `.o`, `.a`, `.bc` |

## Examples

Explore runnable programs in [`examples/`](examples/):

- [`hello.jt`](examples/hello.jt) — CLI arguments with `std/os`
- [`words.jt`](examples/words.jt) — Word-frequency counter (`std/fs`, `Map`, views)
- [`json_config.jt`](examples/json_config.jt) — Typed `parse<T>` / `stringify` in `std/json`
- [`tcp_echo.jt`](examples/tcp_echo.jt) — Async TCP server/client with `std/net` and `spawn`
- [`api_server.jt`](examples/api_server.jt) — Concurrent JSON REST server with `std/http`
- [`jgrep.jt`](examples/jgrep.jt) — Recursive regex file search CLI (`std/regex`, `std/fs`)
- [`job_scheduler.jt`](examples/job_scheduler.jt) — Multi-core scheduler (`PriorityQueue`, `Pool`, `Arena`)
- [`low_level_packet.jt`](examples/low_level_packet.jt) — `@layout("C")`, `Pointer`, `Atomic`, `volatile`
- [`isolate_workers.jt`](examples/isolate_workers.jt) — Crash-contained `isolate` workers

## Building from Source

Jolt is 100% self-hosted (compiler, runtime core, standard library, formatter, LSP, and package manager are written in `.jt`) and links against LLVM 21.

On Ubuntu/Debian, install `llvm-21-dev` (from `apt.llvm.org`) and `libzstd-dev`:

```bash
sudo apt-get install llvm-21-dev libzstd-dev
```

Then build and test using an existing `jolt` binary (`build/jolt` or `JOLT=/path/to/jolt`):

```bash
make build       # build build/libjolt_core.a and build/jolt
make bootstrap   # verify Stage 2 == Stage 3 byte-for-byte fixed point
make test        # run syntax, conformance, docs, showcase, LSP, and cross-target suites
```

Editor support (syntax highlighting + `jolt lsp` integration for VS Code) lives in [`editors/vscode`](editors/vscode).

## License

[MIT](LICENSE)
