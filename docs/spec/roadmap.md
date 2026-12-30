# Roadmap

Jolt is **fully self-hosted** on **LLVM 21** (`0.8.x`) with standalone prebuilt toolchains for Linux, macOS, and Windows.

> **Pre-`v1.0.0` stability notice:** Jolt is in active `0.x` development. Until `v1.0.0` is released, language features, CLI flags, and standard library APIs **may break between releases**. Deprecated APIs are annotated with `@deprecated` where practical, and breaking changes are called out in [`CHANGELOG.md`](../../CHANGELOG.md).

## Compiler architecture

- **100% self-hosted in Jolt:** The compiler (`compiler/`), runtime core (`lib/core/`), standard library (`lib/std/`), formatter (`jolt fmt`), language server (`jolt lsp`), doc generator (`jolt doc`), and package manager are written in Jolt (`.jt`) with no Rust or Node.js dependency. The original Rust bootstrap compiler was retired after Stage 2 == Stage 3 fixed-point self-hosting in `v0.7.5`.
- **Direct LLVM 21 C-API backend:** `compiler/codegen/` builds LLVM IR directly through LLVM's C API and emits native executables, object files, bitcode, shared libraries, static archives, and WebAssembly. Release archives bundle `libLLVM` so users do not need a separate LLVM installation.
- **Native OS backends:** `lib/core/sys/` uses `io_uring` (with automatic `epoll` fallback) and `getrandom` on Linux, `epoll`/`getrandom` on Android, `kqueue`/`arc4random_buf` on macOS and iOS, and native Win32 (`WSAPoll`, `CreateThread`, `BCryptGenRandom`) on Windows with no `winpthreads` or POSIX shim.

### Deep modules, connected by queries

The compiler is split into focused layers (`syntax`, `sema`, `codegen`, `fmt`, `doc`, `lsp`, `cli`). Each phase owns its responsibility behind a narrow interface, and each piece of logic has one canonical home so duplicate implementations do not drift apart:

- The lexer and parser transform source files into a compact indexed syntax tree (`Tree`) preserving exact byte spans for every node.
- Name resolution, flow analysis, type checking, ownership/mode inference, and constant evaluation compute and cache answers on demand, including mutual recursion fixed-points for inferred `mut`/`own` parameter modes.
- Diagnostics travel alongside cached query answers so errors and warnings remain deterministic across CLI, `jolt check` caching, and `jolt lsp`.

Architecture conventions for contributors live in [`.agents/skills/design/SKILL.md`](../../.agents/skills/design/SKILL.md).

### Compiler messages

Because Jolt infers borrows and parameter modes rather than requiring lifetime annotations, diagnostics are designed to be as precise and actionable as Rust's:

- **What:** a fixed error/warning code (e.g. `borrowed-while-changed`, `unused-import`, `redundant-boolean`) and a single-sentence explanation written purely in Jolt's own terms.
- **Where:** file, line, column, and exact underlined span.
- **Context:** secondary labels pointing to every other place involved (such as where a borrow began and where it is last used).
- **Fix:** concrete guidance, plus machine-applicable edits consumed by `jolt fix` and `jolt lsp` quick-fixes.

```
error[borrowed-while-changed]: `users` is changed while `first` still borrows from it
 --> src/main.jt:2:1
  |
1 | const first = users[0];
  |               -------- `first` borrows from `users` here
2 | users.push(newUser);
  | ^^^^^^^^^^^^^^^^^^^ `push` changes `users`
3 | console.log(first.name);
  |             ----- the borrow is still used here
  |
help: copy what you need before the change
  |
1 | const name = users[0].name;
```

All diagnostics support TTY-aware ANSI styling (`--color auto|always|never`) and structured `--json` output for CI, editors, and coding agents.

## Completed milestones

| Milestone | Versions | Status | Highlights |
| --- | --- | --- | --- |
| **0. Syntax** | `0.0.x` | Done | Lexer, parser, formatter (`jolt fmt`), syntax highlighting, span-accurate diagnostics |
| **1. Core** | `0.1.x` | Done | Primitives, strings, objects, unions, `T?`, type checker, direct LLVM codegen, `jolt run` / `jolt build` |
| **2. Ownership** | `0.2.x` | Done | Single ownership, moves, borrow tracking, automatic `mut`/`own` mode inference, closures |
| **3. Abstraction** | `0.3.x` | Done | Generics, interfaces, classes, `Result<T, E>` with `try`/`catch`, `[Symbol.dispose]`, compile-time `const` evaluation |
| **4. Library** | `0.4.x` | Done | Arrays, `View<T>`, SwissTable `Map`/`Set`, UTF-8 strings, `std/fs`, `std/test`, `jolt test` |
| **5. Concurrency** | `0.5.x` | Done | Multi-core work-stealing runtime, `async`/`await`, `spawn`, `Channel<T>`, `Shared<T>`, `Weak<T>`, `TaskGroup`, cancellation, `std/time` |
| **6. Low-level** | `0.6.x` | Done | `unsafe`, `Pointer<T>`, `Atomic<T>`, `volatile`, `@extern("C")`, `@layout("C")` / `@packed` / `@align`, `Array<T, N>`, freestanding `--runtime none`, `isolate`, `std/net`, `std/json` |
| **7. Self-hosting** | `0.7.x` | Done | Full compiler, runtime (`lib/core/`), and stdlib (`lib/std/`) rewritten in Jolt; Stage 2 == Stage 3 byte-for-byte fixed point; Rust seed retired |
| **8. Performance, Tooling & Ecosystem** | `0.8.x` | Active | Whole-program LTO, PGO (`--pgo-gen`/`--pgo-use`), range prover & zero-niche layouts, escape analysis stack promotion, Perceus in-place reuse, path-sensitive null-borrow precision, `@mustUse` & `@linear`, built-in `MultiArray<T>`, completion-based Linux `io_uring`, `Noun.verb` stdlib + prelude `Error` + `std/iter`, HTTP/2 & WebSocket, TLS, IANA timezones, embedded files, `jolt lint` / `fix` / `doc` / `bench` / `audit` / `test --doc` / `--coverage`, `--sanitize=address\|undefined`, compiler fuzzer, hot-memory LSP with live overlays, LLDB/GDB pretty-printers, `wasm32` / `wasm32-wasi` / `linux-*-musl` / `--static` cross-compilation, workspaces & package registry client |

## Road to `v1.0.0`

Finishing self-hosting (`0.7.x`) and core tooling (`0.8.x`) makes Jolt usable for real systems software, while keeping the freedom to refine ergonomics before freezing compatibility:

- **Standard library stabilization (`0.9.x`):** Finalize `Noun.verb` APIs, expand `std/iter` combinators, and polish streaming I/O ergonomics.
- **Package ecosystem & distribution:** Public package registry hosting, signed release checksums, and Homebrew / Winget / Cargo-style one-line installers.
- **Incremental compiler & LSP scale:** Persistent query-level caching across sessions, faster cold/warm rebuilds on large workspaces, and deeper IDE refactoring actions.
- **Specification & ABI freeze (`1.0.0`):** Lock the core language specification, edition 1 semantics, standard library signatures, and C ABI guarantees so code written for `1.0.0` keeps compiling across `1.x` releases.

## Versions

Pre-`1.0` releases use three numbers, `0.M.R`:

- **`M`** identifies the milestone (matching the table above: `0.7.x` self-hosting, `0.8.x` performance & tooling, `0.9.x` stabilization, etc.).
- **`R`** increments with each release inside that milestone (`0.8.0`, `0.8.1`, …) with no upper bound.
- **Pre-`1.0.0` compatibility:** Until `v1.0.0`, breaking changes to syntax, standard library signatures, and CLI flags are permitted between releases.
- **`v1.0.0`** will be cut once the language specification, ownership rules, and standard library APIs are ready for long-term stability guarantees.
- Each release corresponds to a git tag (`v0.M.R`), matching `jolt --version`, with full notes in [`CHANGELOG.md`](../../CHANGELOG.md).

Compiler versions are independent of `"edition"` in `jolt.json`, which identifies the language edition a package targets.

## Verification and quality gates

Every release is verified across multiple layers:

- **Bootstrap fixed point:** `make bootstrap` compiles the compiler and `libjolt_core` through Stage 2 and Stage 3 and requires byte-for-byte identical outputs.
- **Conformance & syntax suites:** Parser precedence tests (`tests/syntax/`) and full-program positive/negative conformance tests (`tests/programs/`) executed under `JOLT_CHECK_MEMORY=1`.
- **Documentation & doc-tests:** Every code example in `README.md` and `docs/` is parsed, formatted, and checked (`scripts/test.py`), alongside `jolt test --doc` for `///` examples.
- **Cross-platform CI:** Automated verification across Linux (x64 + ARM64 QEMU), macOS ARM64, iOS Simulator, Android NDK, Windows x64, and WebAssembly.
- **Sanitizers & fuzzing:** `--sanitize=address`, `--sanitize=undefined`, and the grammar-aware compiler fuzzer (`make fuzz`) checking `check`, `lint`, `fmt` idempotence, and `build`.
- **Benchmarks:** Continuous 23-workload comparison against C, Go, and Rust under `bench/`.
