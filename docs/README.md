# The Jolt Documentation

Welcome to the official documentation for the **Jolt** programming language.

---

## Getting Started

- **[Getting Started](getting-started.md)** — Install Jolt, build your first program, create a project with `jolt init`, and learn the five core shifts from TypeScript.

---

## The Jolt Book

Read these chapters in order to learn the complete language:

1. **[Names, Variables, Functions & Operators](basics.md)** — Declarations, scoping, control flow, and operators.
2. **[Types](types.md)** — Primitives, sized integers, UTF-8 `string`, optionals (`T?`), union narrowing, `T[]`, `View<T>`, `Map`, `Set`, and enums.
3. **[Objects, Interfaces, Classes & Generics](objects.md)** — Object layouts, interfaces, classes, value equality (`===`), and monomorphized generics.
4. **[Ownership & Borrowing](ownership.md)** — The eight ownership rules that eliminate garbage collection without lifetime annotations.
5. **[Error Handling](errors.md)** — `Result<T, E>`, `Ok` / `Err`, propagating errors with `try`, and recovering with `catch`.
6. **[Concurrency](concurrency.md)** — Multi-core `async` / `await`, `spawn`, `Promise.all` / `race`, `Channel<T>`, `Shared<T>`, `TaskGroup`, and `isolate`.
7. **[Low-Level & Systems Programming](low-level.md)** — Fixed arrays, `@layout("C")`, `@packed`, `@align`, `Pointer<T>`, `Atomic<T>`, `Arena`, `volatile`, inline `asm`, C FFI, and freestanding builds.
8. **[Projects, Modules & Permissions](projects.md)** — Module resolution, `jolt.json`, testing, embedding files, and per-dependency permissions.

---

## Standard Library Reference (`std`)

Browse the **[Standard Library Index](std/README.md)** or jump straight to a module:

| Data & Text | Systems & I/O | Networking & Async | Tooling & Math |
| --- | --- | --- | --- |
| [`std/collections`](std/collections.md) | [`std/fs`](std/fs.md) | [`std/http`](std/http.md) | [`std/math`](std/math.md) |
| [`std/json`](std/json.md) | [`std/io`](std/io.md) | [`std/net`](std/net.md) | [`std/random`](std/random.md) |
| [`std/regex`](std/regex.md) | [`std/os`](std/os.md) | [`std/time`](std/time.md) | [`std/test`](std/test.md) |
| [`std/crypto`](std/crypto.md) | [`std/path`](std/path.md) | | |
| | [`std/process`](std/process.md) | | |
| | [`std/mem`](std/mem.md) | | |

---

## Tooling & Platforms

- **[The `jolt` CLI & Package Manager](cli.md)** — Full command reference (`init`, `add`, `remove`, `install`, `run`, `build`, `test`, `check`, `fmt`, `lsp`), `jolt.json`, `jolt.lock`, build caching, parallel codegen, and VS Code LSP setup.
- **[Cross-Compilation, C Libraries & Freestanding](cross-compilation.md)** — Target aliases and triples for Linux, macOS, Windows, Android, and iOS; emitting executables, shared libraries (`.so`/`.dylib`/`.dll`), and static archives (`.a`); `@extern("C")` interop and `"runtime": "none"`.

---

## Language Specification & Architecture

- **[Design Decisions](decisions.md)** — Core design principles, rationale, and exact differences from TypeScript.
- **[Roadmap & Compiler Architecture](roadmap.md)** — Deep modules connected by queries, compiler phases, milestone history, and versioning.
