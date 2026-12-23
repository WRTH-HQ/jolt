# The Jolt Documentation

This documentation is organized into three parts: a guide to learning the language, reference pages for the standard library, and manuals for the `jolt` toolchain and target platforms.

## Learning Jolt

Start with [Getting Started](overview/getting-started.md) to install Jolt, compile your first program, create a project with `jolt init`, and learn how Jolt's ownership, error handling, and type rules relate to TypeScript.

Once you have a project running, read the language guide in order or jump to a specific topic:

1. [Names, variables, functions and operators](guide/basics.md) covers lexical scoping, `const` and `let`, function declarations, control flow, and operators.
2. [Types](guide/types.md) explains primitive types, sized integers (`i8` through `u64`, `isize`, `usize`), UTF-8 strings, optionals (`T?`), union narrowing, arrays, views, `Map`, `Set`, and enums.
3. [Objects, interfaces, classes and generics](guide/objects.md) describes object layouts, methods, interfaces, value equality (`===`), and monomorphized generics.
4. [Ownership](guide/ownership.md) presents the eight ownership and borrowing rules that let Jolt free memory deterministically without a garbage collector or lifetime annotations.
5. [Errors](guide/errors.md) introduces `Result<T, E>`, `Ok`, `Err`, propagating errors with `try`, and recovering with `catch`.
6. [Concurrency](guide/concurrency.md) covers multi-core `async` and `await`, `spawn`, structured task lifetimes, `Channel<T>`, `Shared<T>`, `TaskGroup`, and `isolate`.
7. [Low-level programming](guide/low-level.md) documents fixed-size arrays, C-compatible struct layout, `unsafe`, `Pointer<T>`, `Atomic<T>`, `Arena`, `volatile`, inline assembly, C FFI, and freestanding builds.
8. [Projects, modules and tools](guide/projects.md) explains module imports, program entry points, built-in testing, embedded files, and dependency permissions.

## Standard Library

The [standard library reference](std/README.md) documents the built-in prelude (`T[]`, `View<T>`, `Map`, `Set`, `Result`, `Promise`, `Channel`, `Shared`, `console`, `Math`) alongside dedicated pages for all 19 `std/*` modules:

[`std/cli`](std/cli.md), [`std/collections`](std/collections.md), [`std/compress`](std/compress.md), [`std/crypto`](std/crypto.md), [`std/fs`](std/fs.md), [`std/http`](std/http.md), [`std/io`](std/io.md), [`std/json`](std/json.md), [`std/log`](std/log.md), [`std/math`](std/math.md), [`std/mem`](std/mem.md), [`std/net`](std/net.md), [`std/os`](std/os.md), [`std/path`](std/path.md), [`std/process`](std/process.md), [`std/random`](std/random.md), [`std/regex`](std/regex.md), [`std/test`](std/test.md), and [`std/time`](std/time.md).

## Tooling and Platforms

The [CLI and package manager manual](tooling/cli.md) documents every `jolt` subcommand (`init`, `add`, `remove`, `install`, `update`, `tree`, `run`, `build`, `test`, `check`, `watch`, `fmt`, `lsp`, `upgrade`), the `jolt.json` manifest and workspaces, deterministic lockfiles (`jolt.lock`), per-CGU incremental build caching, parallel codegen, and VS Code integration.

The [cross-compilation and C FFI guide](tooling/cross-compilation.md) explains how to build native binaries and libraries for Linux, macOS, Windows, Android, and iOS, how to expose Jolt functions to C via `@extern("C")`, and how to target freestanding environments with `"runtime": "none"`.

## Specification and Architecture

For the design principles behind the language and the exact places where Jolt deliberately diverges from TypeScript, read [Design Decisions](spec/decisions.md). For the compiler's query-based module architecture and milestone history, read [Roadmap](spec/roadmap.md).
