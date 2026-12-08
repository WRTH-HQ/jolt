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
- **Emits LLVM from the first day.** The compiler writes LLVM's
  intermediate code as text and hands it to LLVM, which produces the
  executable. This is the backend Rust, Swift and Zig are built on. It was
  chosen by the project owner over starting with C output and switching
  later. See [why LLVM](#why-llvm-from-the-start).
- **Rewritten in Jolt later.** The syntax carries over, but a compiler is
  built from trees and graphs that point at each other, which TypeScript
  holds with a garbage collector. In Jolt those become `Pool` and `Handle`,
  so this is a real port and not a copy. It is also the largest test of
  whether the ownership rules are pleasant to live with.

### Why LLVM from the start

| | LLVM from the start | C first, LLVM later |
| --- | --- | --- |
| Backend work thrown away | None | The whole C backend |
| Overflow checks | Built-in operations that report overflow | Hand-written checks around C's own rules for signed overflow |
| Telling the optimizer what ownership proves | Direct: a `mut` borrow is marked as the only pointer to its object | Only what C can express |
| `async` | LLVM's coroutine support | Hand-built state machines |
| `isolate` | LLVM's unwinding support | `setjmp` or a C++ runtime |
| Debugging a Jolt program | Line numbers and variables point at Jolt source | They point at generated C |
| Building for another system | LLVM targets every platform from one install; its linker comes with it | A C cross-compiler per target |
| Calling C functions | The compiler must follow each platform's rules for passing structs itself | Free: the C compiler does it |
| Reading the compiler's output | LLVM text is harder to read than C | Easy |
| Time to the first running program | Longer | Shorter |

The last three rows are the price. The one that needs care is calling C:
passing a struct by value to a C function follows rules that differ per
platform, and LLVM leaves them to the compiler in front of it. The first
versions therefore pass structs to C by pointer only.

The compiler is in TypeScript and LLVM is a C++ library, so the two meet
through a file: the compiler writes LLVM text (`.ll`), and the `jolt` tool
runs LLVM's own programs on it. No binding between TypeScript and C++ is
needed. One LLVM version is pinned and shipped with the tool, because the
text format changes between versions.

None of this affects steps 0 and 2. The parser and the ownership checker
produce no code at all.

## Milestones

| Step | Delivers | Proves |
| ---- | -------- | ------ |
| **0. Syntax** | Parser and formatter for the whole grammar; syntax highlighting | Every rule in the docs about how a line is read has a test (`T?`, `x as T ? a : b`, `try f()`, `f() catch ...`, `u8[16]`) |
| **1. Core** | Numbers, strings, functions, objects, unions, `T?`, type checking, LLVM output. `jolt run` works | A program compiles and runs |
| **2. Ownership** | Moves, borrows in parameters, locals and results, mode inference, borrow tracking, closures, error messages. Includes a checker-only model of `spawn`, `Promise` and `await` with no runtime behind it | The central design: plain TypeScript-looking code is checked with no annotations, and the closure and task rules hold |
| **3. Abstraction** | Generics, interfaces, classes, `Result` with `try` and `catch`, automatic dispose, compile-time constants | Real programs can be structured |
| **4. Library** | Arrays, `Map`, `Set`, strings, `std/fs`, `std/test`, `jolt test`, `jolt fmt` | A useful command-line tool can be written |
| **5. Concurrency** | Task runtime, `async`/`await`, `spawn`, `Channel`, `Shared`, cancellation | The task borrowing rules hold |
| **6. Low level** | `unsafe`, `Ptr`, `declare function`, layout attributes, `"runtime": "none"` | The standard library can be written in Jolt |
| **7. Self-hosting** | The compiler ported to Jolt | The language is ready for others |

Compile-time constants need the compiler to run Jolt code itself, which is a
small interpreter beside the LLVM output. It is listed in step 3 and is more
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
| LLVM slows down the early steps, or its text format changes under the compiler | Step 1 takes much longer than planned; an LLVM upgrade breaks the output | Pin one LLVM version; keep step 1 to the few instructions it needs |
| Safety checks cost more than expected (overflow checks, string counts, a lock per `Shared` access) | Step 4 and 5 benchmarks | Remove checks the compiler can prove unnecessary; offer unchecked forms inside `unsafe` |
| Porting the compiler to Jolt is painful | Step 7 | Treat the pain points as design bugs and fix the language before release |
