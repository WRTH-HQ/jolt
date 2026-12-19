# Jolt

Status: Steps 0–7 are built (`v0.8.2`). Jolt is fully self-hosted: the
compiler (`compiler/`), minimal language core (`lib/core/`), standard library
(`lib/std/`), formatter, LSP, and package manager are written entirely in Jolt
(`.jt`) and compile themselves to native code via LLVM 21 with zero garbage
collector and zero Rust dependency. Native OS backends cover Linux
(`x86_64`, `aarch64`), Windows (`x86_64`, `aarch64`, pure Win32 with zero
`winpthreads`), macOS (`arm64`, `x86_64`), iOS (`arm64`, Simulator), and
Android (`arm64`, `x64`). Programs of one file or many — with inferred
ownership and borrowing, classes, generics, interfaces, `Result`, arrays,
strings, `Map`, `Set`, multi-core work-stealing `async`/`await` +
`epoll`/`kqueue`/`WSAPoll` I/O, `spawn`, `Channel`, `Shared`, `isolate`
crash containment, cross-compilation (`--target`) and shared/static C libraries
(`--emit shared|static`), incremental build cache, parallel LLVM codegen
(`--jobs`), `std/fs`, `std/io`, `std/json`, `std/net`, `std/http` (with
HTTPS/TLS), `std/crypto`, `std/regex`, `std/collections`, `std/time`, raw
pointers, atomics, C FFI, and freestanding `"runtime": "none"` builds —
compile to native executables and libraries.
See [the roadmap](docs/roadmap.md#where-the-work-stands).

Jolt is a systems language for JavaScript and TypeScript developers. It keeps
TypeScript's syntax, compiles to native code, and has no garbage collector.
Memory safety comes from ownership and borrowing as in Rust, which the
compiler works out from ordinary-looking code with no annotations.

It is for the software TypeScript cannot reach: command-line tools, servers,
databases, drivers, runtimes.

## A first look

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
  for (const [word, count] of countWords(text)) entries.push({ word, count });
  entries.sort((a, b) => b.count - a.count);

  for (const e of entries.slice(0, 10)) console.log(`${e.count}\t${e.word}`);
  return Ok();
}
```

A TypeScript developer can read all of it. What is new is small: `try` in
front of a call that can fail, and a `Result` return type. What is absent is
larger: no garbage collector runs, the file's memory is released the moment
`main` returns, and the `slice` copies nothing.

## Principles

1. **A TypeScript developer is welcome, and Jolt is its own language.**
   TypeScript's syntax and the method names you type from memory, on a
   low-level language that copies neither Node's runtime nor JavaScript's
   quirks.
2. **A familiar spelling that would behave differently is a compile
   error** with a fix, never the same code quietly doing something else.
   The few exceptions are
   [listed](docs/decisions.md#where-the-same-code-still-differs).
3. **Safe by default.** The escape hatch is opt-in per package.
4. **Costs are visible.** Heap allocation shows in a type name; objects are
   copied only by `.clone()`; no hidden allocation, global state or
   failure.
5. **One way to do each thing.**

## The documents

| Document | Covers |
| -------- | ------ |
| [Decisions](docs/decisions.md) | What is fixed, what was decided and why. Start here |
| [Basics](docs/basics.md) | Names, variables, functions, operators |
| [Types](docs/types.md) | `string`, `number`, sized integers, `T?`, unions, conditions |
| [Objects](docs/objects.md) | Objects, interfaces, classes, generics, equality |
| [Ownership](docs/ownership.md) | How memory is managed without a garbage collector |
| [Errors](docs/errors.md) | `Result<T, E>` with `try` and `catch` |
| [Concurrency](docs/concurrency.md) | `async`/`await`, `spawn`, `Channel<T>`, `Shared<T>` |
| [Low-level programming](docs/low-level.md) | Fixed arrays, layout, `unsafe`, calling C |
| [Projects](docs/projects.md) | Modules, the `jolt` tool, tests, the standard library |
| [Roadmap](docs/roadmap.md) | How it gets built |

## What stays the same

- `const`, `let`, functions, arrow functions, classes, `interface`, `type`
- `string`, `number`, `boolean`, `null`, `void`, `never`
- Arrays (`T[]`), tuples, `Map`, `Set`, generics, enums
- Union types and narrowing (`typeof`, discriminant fields, `!== null`)
- `?.`, `??`, `!`, template literals, destructuring, spread
- `import` / `export`, `for...of`, `if`, `switch`, `while`
- `async` / `await`, `Promise.all`, `Promise.race`
- `console.log`, `test(...)` and `expect(...)`

## What is different

| TypeScript                         | Jolt                                           |
| ---------------------------------- | ---------------------------------------------- |
| Garbage collected                  | Ownership; memory freed at end of scope        |
| Any object can be stored anywhere  | A stored object has one owner; the rest borrow |
| `x?: string`                       | `x: string?`                                   |
| `any`, `unknown`, `undefined`      | Removed. `null` is the only "no value"         |
| `number` only                      | `number` (an `f64`) plus `i32`, `u64`, etc.    |
| `throw`, `try { } catch { }`       | `Result<T, E>`, `try f()`, `f() catch ...`     |
| `===` compares object identity     | `===` compares contents; `==` is removed       |
| `if (count)`, `name \|\| "none"`   | Conditions must be boolean or an optional object |
| `items[99]` gives `undefined`      | Out of range stops the program; `items.at(99)` gives `null` |
| `s.length`, `s[1]`, `s.slice(0, 3)` | Strings are UTF-8 and are not indexed by number: positions come from searches, `s.first(3)` takes characters |
| `indexOf` gives `-1`               | Gives `null`                                   |
| `users.map((u) => u.address)`      | A callback cannot hand back part of what it was lent: `.clone()` it or use a loop |
| A closure shares variables with the code around it | A closure that is kept takes its variables; share with `Shared` |
| `[10, 9].sort()` sorts as text     | `sort` needs a comparison function, except on strings |
| `users.filter(...)` is a new array | A `View`: the same objects, usable like an array but not stored, sorted or pushed to |
| A promise can be left running      | A promise must be awaited, returned or stored  |
| Shared objects by default          | Sharing is opt-in with `Shared<T>`             |
| Async runs on one thread           | Tasks run on every core                        |
| Class `extends`                    | Interfaces and composition                     |
| `export default`                   | Named exports only                             |
| Types erased at run time           | Types decide memory layout                     |

## Safety target

| Problem                       | C         | Rust (safe code)            | Jolt (goal)                    |
| ----------------------------- | --------- | --------------------------- | ------------------------------ |
| Use after free, double free   | possible  | prevented                   | prevented                      |
| Null dereference              | possible  | prevented                   | prevented (`T?` must be checked) |
| Out-of-bounds access          | possible  | prevented (checked)         | prevented (checked)            |
| Uninitialized memory          | possible  | prevented                   | prevented                      |
| Data races                    | possible  | prevented                   | prevented                      |
| Leaked tasks and connections  | possible  | possible                    | prevented, except through a cycle of handles (`Shared`, `Channel`) |
| Integer overflow              | undefined for signed | checked in debug, wraps in release | always checked    |
| A dependency using files or the network unasked | possible | possible        | prevented: permissions per dependency |
| Escape hatch in app code      | everything | `unsafe` blocks            | none unless `jolt.json` turns it on for that package |

Jolt aims for the same core guarantees as safe Rust and is stricter in the
last four rows. It does not claim to be safer than Rust in the first five:
those are already fully prevented there.

Deadlocks and reference cycles between `Shared` objects are not prevented,
as in Rust and Go.

## Repository layout

```text
compiler/          Self-hosted Jolt compiler (pure `.jt`)
  syntax/          Lexer, parser, AST, spans, diagnostics, modules, jolt.json
  fmt/             Code formatter (`jolt fmt`)
  sema/            Names, control flow, types, ownership, const eval, permissions
  lsp/             Language Server (`jolt lsp`)
  codegen/         LLVM 21 C-API backend, DWARF debug info, and linking
  cli/             The `jolt` CLI and package manager (`init`, `add`, `remove`, `install`)
lib/
  core/            Minimal language core (`libjolt_core.a`: memory, string, array, Chase-Lev scheduler, epoll/kqueue/WSAPoll reactor, `sys/{posix,linux,android,darwin,windows}/`)
  std/             Self-hosted multi-file standard library (`math/`, `crypto/`, `regex/`, `json/`, `fs/`, `io/`, `net/`, `http/`, `process/`, `collections/`, `time/`, `sys/{posix,linux,android,darwin,windows}/`, …)
scripts/           Self-hosted test runner (`test.py`), multi-platform smoke tests, installer (`install.sh`), and stdlib sync (`sync_std.py`)
tests/             Compiler-agnostic `.jt` conformance and syntax test suite
examples/          Runnable showcase programs
editors/           VS Code extension (`editors/vscode`)
docs/              Language specification and roadmap
```

## Examples

| Example | Shows |
| --- | --- |
| [`examples/hello.jt`](examples/hello.jt) | Minimal CLI program with `std/os` arguments |
| [`examples/words.jt`](examples/words.jt) | Word-frequency tool using `std/fs`, `Map`, views, and sorting |
| [`examples/json_config.jt`](examples/json_config.jt) | Typed `parse<T>` / `stringify` in `std/json` and `std/time` clocks |
| [`examples/tcp_echo.jt`](examples/tcp_echo.jt) | Loopback TCP server/client with `std/net`, `spawn`, and auto-dispose |
| [`examples/isolate_workers.jt`](examples/isolate_workers.jt) | Callbacks in class fields and `isolate` crash containment |
| [`examples/low_level_packet.jt`](examples/low_level_packet.jt) | `@layout("C")`, `Array<u8, 4>`, `.rodata` constants, `wrap`/`clamp`/`safe`, `Atomic`, `Pointer` & `volatile` |
| [`examples/api_server.jt`](examples/api_server.jt) | Concurrent JSON REST API server with auth and `std/http` |
| [`examples/jgrep.jt`](examples/jgrep.jt) | Recursive regex file search CLI using `std/regex` and `std/fs` |
| [`examples/job_scheduler.jt`](examples/job_scheduler.jt) | Multi-core priority job scheduler using `PriorityQueue`, `Pool`, and `Arena` |

## Installing

Install a standalone prebuilt release (includes the `jolt` compiler, bundled
LLVM, `libjolt_core`, and `lib/std/` — **no separate LLVM install required**):

**Linux & macOS:**

```bash
curl -fsSL https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.sh | bash
```

**Windows (PowerShell):**

```powershell
powershell -c "irm https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.ps1 | iex"
```

## Building from source

Jolt compiles itself with LLVM 21 and a system C linker (`cc`). On Debian or
Ubuntu, install `llvm-21-dev` from `apt.llvm.org` and `libzstd-dev`:

```bash
sudo apt-get install llvm-21-dev libzstd-dev
```

With an existing `jolt` binary (in `build/jolt` or passed via `JOLT=/path/to/jolt`):

```bash
make build                          # rebuild build/libjolt_core.a and build/jolt
make bootstrap                      # verify Stage 2 == Stage 3 byte-for-byte fixed point
make test                           # run conformance, doc samples, freestanding, showcase, LSP, cross-targets
./build/jolt run examples/hello.jt Jolt
./build/jolt build --release --jobs 4 examples/words.jt
./build/jolt build --target macos-arm64 --emit obj examples/hello.jt -o hello.o
./build/jolt build --target android-arm64 --emit shared lib.jt -o libmylib.so
./build/jolt build --target ios-sim-arm64 --emit static lib.jt -o libmylib.a
./build/jolt build --target windows-x64 examples/hello.jt -o hello.exe
./build/jolt init my-app && ./build/jolt add ../utils && ./build/jolt install --frozen
./build/jolt remove utils
./build/jolt check path/to/file.jt
./build/jolt fmt path/to/file.jt
./build/jolt test
```

Syntax highlighting and LSP integration for VS Code are in
[`editors/vscode`](editors/vscode). The conformance tests are the Jolt programs
under [`tests/`](tests), one folder per rule of the docs.
