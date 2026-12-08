# Roadmap

Status: plan. Nothing is implemented yet.

The design is complete enough to start building steps 0 to 2. It has been
reviewed three times on paper, and each review found holes that reading
alone had missed, most of them in closures and tasks. The rules that remain uncertain,
listed at the end of [decisions](decisions.md), can only be settled by
implementing them, so the plan reaches the ownership checker as early as
possible.

## How the compiler is built

- **Written in TypeScript.** The people who will contribute are TypeScript
  developers, and the tooling for writing compilers in it is mature.
- **Emits C.** A C compiler then produces the executable. This gives
  optimized code on every platform from the first day without writing a
  backend, and the output can be read when debugging the compiler.
- **Rewritten in Jolt later.** The syntax carries over, but a compiler is
  built from trees and graphs that point at each other, which TypeScript
  holds with a garbage collector. In Jolt those become `Pool` and `Handle`,
  so this is a real port and not a copy. It is also the largest test of
  whether the ownership rules are pleasant to live with.
- **A direct backend (LLVM) later**, once the language is stable, for faster
  builds and better debug information.

## Milestones

| Step | Delivers | Proves |
| ---- | -------- | ------ |
| **0. Syntax** | Parser and formatter for the whole grammar; syntax highlighting | Every rule in the docs about how a line is read has a test (`T?`, `x as T ? a : b`, `try f()`, `f() catch ...`, `u8[16]`) |
| **1. Core** | Numbers, strings, functions, objects, unions, `T?`, type checking, C output. `jolt run` works | A program compiles and runs |
| **2. Ownership** | Moves, borrows in parameters, locals and results, mode inference, borrow tracking, closures, error messages. Includes a checker-only model of `spawn`, `Promise` and `await` with no runtime behind it | The central design: plain TypeScript-looking code is checked with no annotations, and the closure and task rules hold |
| **3. Abstraction** | Generics, interfaces, classes, `Result` with `try` and `catch`, automatic dispose, compile-time constants | Real programs can be structured |
| **4. Library** | Arrays, `Map`, `Set`, strings, `std/fs`, `std/test`, `jolt test`, `jolt fmt` | A useful command-line tool can be written |
| **5. Concurrency** | Task runtime, `async`/`await`, `spawn`, `Channel`, `Shared`, cancellation | The task borrowing rules hold |
| **6. Low level** | `unsafe`, `Ptr`, `declare function`, layout attributes, `"runtime": "none"` | The standard library can be written in Jolt |
| **7. Self-hosting** | The compiler ported to Jolt; direct backend | The language is ready for others |

Compile-time constants need the compiler to run Jolt code itself, which is a
small interpreter beside the C output. It is listed in step 3 and is more
work than one table cell suggests.

Step 2 is the one that decides whether the project works. If the ownership
rules need to change, it is far cheaper to find out there than after the
library and runtime exist. Steps 0 and 1 are kept small for that reason.

## What each step is tested against

- **A conformance suite**: small programs that must compile, and small
  programs that must be rejected with a specific error.
- **The examples in these documents**: every code block in `docs/` becomes a
  test, so the design and the compiler cannot drift apart.
- **Benchmarks against Rust and Go** from step 4 onward, so the speed claim
  is measured as soon as there is something to measure.

## Risks

| Risk | What would show it | Fallback |
| ---- | ------------------ | -------- |
| Inferred modes give confusing errors | Step 2: errors that point far from the real cause | Require `mut` / `own` on more signatures |
| Borrow tracking rejects too much ordinary code | Step 2: common TypeScript patterns fail | Refine the rules; add targeted standard library helpers |
| Borrowing tasks cannot be proven safe through helpers | Step 5 | Tasks own their data unless awaited directly |
| Checking a function again for each closure gives errors that point into library code, or slow builds | Step 2 | Require `mut` / `own` on callback parameter types, so a function is checked once |
| Emitting C limits debugging or speed | Step 4 benchmarks | Move the direct backend earlier |
| Safety checks cost more than expected (overflow checks, string counts, a lock per `Shared` access) | Step 4 and 5 benchmarks | Remove checks the compiler can prove unnecessary; offer unchecked forms inside `unsafe` |
| Porting the compiler to Jolt is painful | Step 7 | Treat the pain points as design bugs and fix the language before release |
