# Architecture and Roadmap

Jolt is **fully self-hosted** on **LLVM 21** (currently in the `0.8.x` series, at `0.8.8`) with standalone prebuilt toolchains for Linux, macOS, and Windows. Understanding how the compiler is structured explains why diagnostics stay consistent across the CLI and IDE, how Jolt compiles itself without external runtimes, and what remains before `v1.0.0`.

> **Pre-`v1.0.0` stability notice:** Jolt is in active `0.x` development. Until `v1.0.0` is released, language features, CLI flags, and standard library APIs **may break between releases**. Deprecated APIs are annotated with `@deprecated` where practical, and breaking changes are called out in [`CHANGELOG.md`](../../CHANGELOG.md).

## Compiler architecture

Three structural choices define the Jolt toolchain:

- **100% self-hosted in Jolt:** The compiler (`compiler/`), runtime core (`lib/core/`), standard library (`lib/std/`), formatter (`jolt fmt`), language server (`jolt lsp`), documentation generator (`jolt doc`), linter (`jolt lint`), and package manager are written in Jolt (`.jt`) with no Rust or Node.js dependency. The original Rust bootstrap compiler was retired once Jolt reached a Stage 2 == Stage 3 byte-for-byte fixed point in `v0.7.5`.
- **Direct LLVM 21 C-API backend:** `compiler/codegen/` builds LLVM IR directly through LLVM's C API and emits native executables, object files, LLVM bitcode, shared libraries, static archives, and WebAssembly. Release archives bundle `libLLVM` so users do not need a separate LLVM installation.
- **Native OS backends:** `lib/core/sys/` talks directly to each operating system without POSIX emulation layers: `io_uring` (with automatic `epoll` fallback) and `getrandom` on Linux, `epoll` and `getrandom` on Android, `kqueue` and `arc4random_buf` on macOS and iOS, and native Win32 (`WSAPoll`, `CreateThread`, `BCryptGenRandom`) on Windows with no `winpthreads` or POSIX shim.

## Deep modules connected by queries

Traditional batch compilers often run as a rigid list of passes that mutate one giant AST in place. That works for a one-shot command-line build, but it struggles when an editor (`jolt lsp`) asks for the type of a single expression while you type, or when two passes accidentally re-implement the same rule slightly differently.

Jolt divides its compiler into **deep modules connected by queries** across focused layers (`syntax`, `sema`, `codegen`, `fmt`, `doc`, `lsp`, `cli`):

- **A deep module** owns one clear responsibility behind a small public interface, hiding its internal tables and helper logic. Every rule of the language (such as "what is the type of this expression?" or "was this owner moved?") has **one canonical home** so codegen, lint, and LSP never drift out of sync.
- **The lexer and parser run straight through.** One source file goes in and one compact indexed syntax tree (`Tree`) comes out, storing exact byte spans for every token and node. Queries start after parsing.
- **A query is a plain function with a cache.** Instead of exposing internal tables, one module asks another for an answer by calling a query keyed by compact array indices (see [Design Decisions: Compiler structure](design-decisions.md#compiler-structure)). The same key always returns the same cached answer.
- **Cyclic queries are solved as a group.** When mutually recursive functions call each other, inferring their `mut` and `own` parameter modes can reach itself. The ownership home solves each mutually recursive group together to a fixed point rather than treating cycles ad hoc (see [Memory and Ownership: What the checker has to do](memory-and-ownership.md#what-the-checker-has-to-do)).
- **Errors travel with the answer.** A query returns any diagnostics it discovered alongside its cached value. Whether you run `jolt build`, `jolt check` with incremental caching, or edit live buffers in `jolt lsp`, every error is deterministic and shown exactly once.

Contributor architecture rules for adding queries and modules live in [`.agents/skills/design/SKILL.md`](../../.agents/skills/design/SKILL.md).

## Compiler messages

Because Jolt infers borrows and parameter modes instead of asking programmers to write lifetime annotations, compiler errors have to show the compiler's reasoning clearly. Every diagnostic follows four parts:

- **What:** a stable error or warning code (such as `borrowed-while-changed`, `unused-import`, or `redundant-boolean`) and a single-sentence explanation written purely in Jolt's own terms.
- **Where:** file, line, column, and exact underlined span.
- **Context:** secondary labels pointing to every other place involved (for example, where a borrow started and where it is last used).
- **Fix:** concrete guidance, plus machine-applicable edits consumed directly by `jolt fix` and `jolt lsp` quick-fixes.

```text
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

All diagnostics support TTY-aware ANSI styling (`--color auto|always|never`) and structured `--json` output for CI pipelines, editors, and coding agents.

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
| **8. Performance, Tooling and Ecosystem** | `0.8.x` | Active | Whole-program LTO, PGO (`--pgo-gen` / `--pgo-use`), range prover and zero-niche layouts, escape analysis stack promotion, Perceus in-place reuse, path-sensitive null-borrow precision, `@mustUse` and `@linear`, built-in `MultiArray<T>`, completion-based Linux `io_uring`, `blocking()` bounded OS thread pool, `try` on optional `T?`, `i128` / `u128` and `BigInt`, `@target` conditional compilation, `Noun.verb` stdlib + prelude `Error` + `std/iter`, HTTP/2 and WebSocket, TLS, IANA timezones, embedded files, `jolt lint` / `fix` / `doc` / `bench` / `audit` / `test --doc` / `--coverage`, `--sanitize=address\|undefined`, compiler fuzzer, hot-memory LSP with live overlays, LLDB/GDB pretty-printers, `wasm32` / `wasm32-wasi` / `linux-*-musl` / `--static` cross-compilation, workspaces and package registry client |

## Road to `v1.0.0`

Self-hosting (`0.7.x`) and core performance and tooling (`0.8.x`) make Jolt capable of building real systems software while keeping room to refine ergonomics before freezing compatibility:

- **Standard library stabilization (`0.9.x`):** Finalize `Noun.verb` APIs, expand `std/iter` combinators, and polish streaming I/O ergonomics.
- **Package ecosystem and distribution:** Public package registry hosting, signed release checksums, and Homebrew, Winget, and Cargo-style one-line installers.
- **Incremental compiler and LSP scale:** Persistent query-level caching across sessions, faster cold and warm rebuilds on large workspaces, and deeper IDE refactoring actions.
- **Specification and ABI freeze (`1.0.0`):** Lock the core language specification, edition 1 semantics, standard library signatures, and C ABI guarantees so code written for `1.0.0` keeps compiling across `1.x` releases.

## Versions

Pre-`1.0` releases use three numbers, `0.M.R`:

- **`M`** identifies the milestone matching the table above (`0.7.x` self-hosting, `0.8.x` performance and tooling, `0.9.x` stabilization, and so on).
- **`R`** increments with each release inside that milestone (`0.8.0`, `0.8.1`, ..., `0.8.8`) with no upper bound.
- **Pre-`1.0.0` compatibility:** Until `v1.0.0`, breaking changes to syntax, standard library signatures, and CLI flags are permitted between releases.
- **`v1.0.0`** will be cut once the language specification, ownership rules, and standard library APIs are ready for long-term stability guarantees.
- Each release corresponds to a git tag (`v0.M.R`) matching `jolt --version`, with full notes in [`CHANGELOG.md`](../../CHANGELOG.md).

Compiler versions are independent of `"edition"` in `jolt.json`, which identifies the language edition a package targets.

## Verification and quality gates

Every Jolt release passes six verification layers before shipping:

- **Bootstrap fixed point:** `make bootstrap` compiles the compiler and `libjolt_core` through Stage 2 and Stage 3 and requires byte-for-byte identical binaries.
- **Conformance and syntax suites:** Parser precedence tests (`tests/syntax/`) and full-program positive and negative conformance tests (`tests/programs/`) execute under `JOLT_CHECK_MEMORY=1` to catch leaks and use-after-free bugs immediately.
- **Documentation and doc-tests:** Every `ts` code example in `README.md` and `docs/` is parsed and formatted (`scripts/test.py`), alongside `jolt test --doc` for `///` doc comments.
- **Cross-platform CI:** Automated builds and tests run across Linux (x64 and ARM64 via QEMU), macOS ARM64, iOS Simulator, Android NDK, Windows x64, and WebAssembly.
- **Sanitizers and fuzzing:** `--sanitize=address`, `--sanitize=undefined`, and the grammar-aware compiler fuzzer (`make fuzz`) verify `check`, `lint`, `fmt` idempotence, and `build`.
- **Benchmarks:** A 23-workload suite under `bench/` continuously tracks Jolt against C, Go, and Rust.

For practical guides on testing, cross-compilation, and CLI flags, see [Testing and Debugging](../how-to/testing-and-debugging.md), [Cross-Compilation and C FFI](../how-to/cross-compile-and-c-ffi.md), [Freestanding and Unsafe](../how-to/freestanding-and-unsafe.md), and [Reference: CLI and Manifest](../reference/cli-and-manifest.md).
