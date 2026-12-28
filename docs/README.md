# Jolt Documentation

Jolt is a compiled systems programming language built on LLVM. It compiles to standalone native binaries with deterministic memory management, compile-time data-race safety, and explicit error values.

This documentation has four parts: an overview for getting started, the language guide, the standard library reference, and the toolchain manual.

## Overview

Start with [Getting Started](overview/getting-started.md) to install Jolt, build and run your first program, create a project with `jolt init`, and learn the core concepts of the language.

## Language Guide

Read the chapters in order or open a specific topic:

1. [Names, variables, functions and operators](guide/basics.md) covers lexical scope, `const` and `let`, functions, operators, loops, and `switch`.
2. [Types](guide/types.md) covers primitive types, sized integers (`i8` to `i128`, `u8` to `u128`, `isize`, `usize`), floats (`f32`, `f64`), UTF-8 strings, optionals (`T?`), union narrowing, enums, arrays, views, `Map`, and `Set`.
3. [Objects, interfaces, classes and generics](guide/objects.md) covers object layouts, interfaces, classes, deterministic cleanup, value equality (`===`), and generics.
4. [Ownership](guide/ownership.md) explains the eight ownership and borrowing rules that free memory deterministically without a garbage collector or lifetime annotations.
5. [Errors](guide/errors.md) covers `Result<T, E>`, `Ok`, `Err`, the built-in `Error` interface, propagating errors with `try`, handling errors with `catch`, and task isolation.
6. [Concurrency](guide/concurrency.md) covers multi-core `async` and `await`, `spawn`, `blocking`, structured cancellation, `Channel<T>`, `Shared<T>`, and `TaskGroup`.
7. [Low-level programming](guide/low-level.md) covers fixed-size arrays (`Array<T, N>`), layout attributes, `unsafe`, `Pointer<T>`, `Atomic<T>`, `Arena`, `volatile`, inline assembly, C bindings, and freestanding builds.
8. [Projects, modules and tools](guide/projects.md) covers project manifests, modules, `main`, built-in tests, embedded files, conditional compilation (`@target`), and package permissions.

## Standard Library

The [standard library reference](std/README.md) documents the built-in types and all 19 `std/*` modules:

[`std/cli`](std/cli.md), [`std/collections`](std/collections.md), [`std/compress`](std/compress.md), [`std/crypto`](std/crypto.md), [`std/fs`](std/fs.md), [`std/http`](std/http.md), [`std/io`](std/io.md), [`std/json`](std/json.md), [`std/log`](std/log.md), [`std/math`](std/math.md), [`std/mem`](std/mem.md), [`std/net`](std/net.md), [`std/os`](std/os.md), [`std/path`](std/path.md), [`std/process`](std/process.md), [`std/random`](std/random.md), [`std/regex`](std/regex.md), [`std/test`](std/test.md), and [`std/time`](std/time.md).

## Tooling and Platforms

- [CLI and package manager](tooling/cli.md) documents every `jolt` command, `jolt.json`, workspaces, `jolt.lock`, incremental build caching, formatting, and the language server.
- [Cross-compilation and C FFI](tooling/cross-compilation.md) documents target triples, building for Linux, macOS, Windows, Android, and iOS, exporting C libraries with `@extern("C")`, and freestanding builds (`"runtime": "none"`).
