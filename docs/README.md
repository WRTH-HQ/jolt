# The Jolt Documentation

Welcome to the official documentation for the **Jolt** programming language.

Whether you are coming from TypeScript and want native speed, or coming from Rust/C and want familiar syntax with inferred ownership, start with the guide below.

---

## Getting Started

- **[Getting Started](getting-started.md)** — Install Jolt, run your first program, create a project with `jolt init`, and learn the 5-minute TypeScript-to-Jolt mental model.

## The Jolt Book (Language Guide & Specification)

Read these chapters in order to learn the full language, or jump straight to a topic:

1. **[Basics](basics.md)** — Identifiers, `const` and `let`, functions, control flow, and operators.
2. **[Types](types.md)** — Primitives, sized integers, UTF-8 `string`, optionals (`T?`), union narrowing, `T[]`, `View<T>`, `Map`, `Set`, and enums.
3. **[Objects, Interfaces, Classes & Generics](objects.md)** — Structural object types, interfaces, classes, value equality (`===`), and monomorphized generics.
4. **[Ownership & Borrowing](ownership.md)** — The eight ownership rules that eliminate garbage collection without lifetime annotations.
5. **[Error Handling](errors.md)** — `Result<T, E>`, `Ok` / `Err`, propagating errors with `try`, and recovering with `catch`.
6. **[Concurrency](concurrency.md)** — Multi-core `async` / `await`, `spawn`, `Promise.all` / `race`, `Channel<T>`, `Shared<T>`, and `isolate`.
7. **[Low-Level & Systems Programming](low-level.md)** — Fixed arrays, `@layout("C")`, `@packed`, `@align`, `Pointer<T>`, `Atomic<T>`, `Arena`, `volatile`, inline `asm`, C FFI, and freestanding builds.
8. **[Projects, Modules & Permissions](projects.md)** — Module resolution, `jolt.json`, testing, embedding files, and per-dependency permissions.

## Standard Library Reference

- **[Standard Library (`std/*`)](stdlib.md)** — Complete module-by-module reference for all 16 built-in libraries (`std/collections`, `std/crypto`, `std/fs`, `std/http`, `std/io`, `std/json`, `std/math`, `std/mem`, `std/net`, `std/os`, `std/path`, `std/process`, `std/random`, `std/regex`, `std/test`, `std/time`) plus the core prelude.

## Tooling & Platforms

- **[The `jolt` CLI & Package Manager](cli.md)** — Full command reference (`init`, `add`, `remove`, `install`, `run`, `build`, `test`, `check`, `fmt`, `lsp`), `jolt.json` & `jolt.lock`, build caching, parallel codegen, and editor setup.
- **[Cross-Compilation, C Libraries & Freestanding](cross-compilation.md)** — Compiling for Linux, macOS, Windows, Android, and iOS; emitting executables, shared libraries (`.so`/`.dylib`/`.dll`), and static archives (`.a`); C ABI interop and `"runtime": "none"`.

## Design & Architecture

- **[Design Decisions](decisions.md)** — Core principles, rationale for language choices, and exact differences from TypeScript.
- **[Roadmap & Compiler Architecture](roadmap.md)** — Deep modules connected by queries, compiler pipeline, milestone history, and versioning.
