# Jolt Documentation

Jolt is a compiled systems programming language built on LLVM. It compiles to standalone native binaries with deterministic memory management, compile-time data-race safety, and explicit error values.

This documentation follows the [Diátaxis](https://diataxis.fr/) structure so you can go straight to what you need.

## Tutorials

New to Jolt or new to systems programming? Follow these hands-on lessons in order:

1. [Your First Program](tutorials/01-first-program.md): install Jolt, build your first native binary, and start a project with `jolt init`.
2. [Data & Control Flow](tutorials/02-data-and-control-flow.md): work with variables, sized integers, UTF-8 strings, arrays, functions, loops, and `switch`.
3. [Types, Objects & Errors](tutorials/03-types-objects-and-errors.md): model data with objects, classes, optionals (`T?`), enums, generics, and `Result<T, E>`.
4. [Ownership in Practice](tutorials/04-ownership-in-practice.md): learn borrowing, `mut`, `own`, `.clone()`, `@mustUse`, and `@linear` without a garbage collector.
5. [Build a Concurrent Web Service](tutorials/05-concurrent-web-service.md): build, test, and ship a multi-core async HTTP JSON service.

## How-to Guides

Already know what you want to build? Jump straight to a task recipe:

- [HTTP & Networking](how-to/http-and-networking.md): HTTP/1.1, HTTP/2, WebSockets, SSE, HTTPS/TLS, TCP, and UDP.
- [Files, JSON & CLI Tools](how-to/files-json-and-cli.md): files, paths, CLI flags, JSON, regular expressions, and compression.
- [Testing & Debugging](how-to/testing-and-debugging.md): unit tests, `--check-memory`, sanitizers, deterministic concurrency testing, coverage, and benchmarks.
- [Packages & Workspaces](how-to/packages-and-workspaces.md): `jolt.json`, dependencies, workspaces, capability permissions, asset embedding, and `@target`.
- [Cross-Compilation & C FFI](how-to/cross-compile-and-c-ffi.md): cross-target builds, calling C libraries, and exporting C libraries with `@extern("C")`.
- [Optimize Memory & Speed](how-to/optimize-memory-and-speed.md): borrows, `Arena`, `MultiArray<T>`, `View<T>`, layout control, and profile-guided optimization.
- [Freestanding & Unsafe Code](how-to/freestanding-and-unsafe.md): `"runtime": "none"`, `unsafe`, `Pointer<T>`, `Atomic<T>`, `volatile`, and inline assembly.

## Reference

Need exact syntax, flags, or API signatures? Look them up directly:

- [Syntax & Operators](reference/syntax.md): lexical rules, declarations, operators, control flow, and modules.
- [Types & Collections](reference/types.md): primitives, sized integers, strings, optionals, unions, enums, `Array<T, N>`, `View<T>`, `MultiArray<T>`, `Map`, `Set`, objects, interfaces, classes, and generics.
- [Attributes & Modifiers](reference/attributes.md): `@layout`, `@packed`, `@align`, `@extern`, `@target`, `@mustUse`, `@linear`, `@deprecated`, `own`, and `mut`.
- [Errors & Concurrency](reference/errors-and-concurrency.md): `Result<T, E>`, `Error`, `try`, `catch`, `Promise<T>`, `Channel<T>`, `Shared<T>`, `TaskGroup`, `spawn`, and `blocking`.
- [Low-Level & C ABI](reference/low-level.md): `unsafe`, `Pointer<T>`, `Atomic<T>`, `Arena`, `volatile`, inline `asm`, C ABI mapping, and freestanding rules.
- [CLI & Manifest](reference/cli-and-manifest.md): all `jolt` commands, flags, `jolt.json`, workspaces, permissions, formatter, LSP, and environment variables.
- [Standard Library](reference/std/README.md): built-in prelude types and all 20 `std/*` modules ([`std/cli`](reference/std/cli.md), [`std/collections`](reference/std/collections.md), [`std/compress`](reference/std/compress.md), [`std/crypto`](reference/std/crypto.md), [`std/fs`](reference/std/fs.md), [`std/http`](reference/std/http.md), [`std/io`](reference/std/io.md), [`std/iter`](reference/std/iter.md), [`std/json`](reference/std/json.md), [`std/log`](reference/std/log.md), [`std/math`](reference/std/math.md), [`std/mem`](reference/std/mem.md), [`std/net`](reference/std/net.md), [`std/os`](reference/std/os.md), [`std/path`](reference/std/path.md), [`std/process`](reference/std/process.md), [`std/random`](reference/std/random.md), [`std/regex`](reference/std/regex.md), [`std/test`](reference/std/test.md), [`std/time`](reference/std/time.md)).

## Explanation

Want to understand why Jolt works the way it does?

- [Memory & Ownership](explanation/memory-and-ownership.md): stack vs heap, the eight ownership rules, deterministic cleanup, ARC, and the slab allocator.
- [Errors & Safety](explanation/errors-and-safety.md): why Jolt uses `Result<T, E>` and `null` instead of exceptions and `undefined`, plus task isolation.
- [Concurrency Model](explanation/concurrency-model.md): multi-core work-stealing tasks, non-blocking OS I/O, structured concurrency, and compile-time data-race safety.
- [Coming from TypeScript](explanation/coming-from-typescript.md): mental-model shifts and gotchas when moving from JavaScript or TypeScript.
- [Design Decisions](explanation/design-decisions.md): recorded language and compiler design decisions.
- [Architecture & Roadmap](explanation/architecture-and-roadmap.md): deep modules connected by queries, LLVM pipeline, and version roadmap.
