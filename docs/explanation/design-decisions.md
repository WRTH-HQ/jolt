# Design Decisions

This document records the core design choices behind Jolt and the reasoning behind them. When documentation, language rules, and implementation details need a tie-breaker, these principles guide the answer.

> **Pre-`v1.0.0` stability notice:** Jolt is currently in the `0.x` series. Until `v1.0.0` is released, language rules, CLI flags, and standard library APIs **may break between releases**. Superseded APIs are marked with `@deprecated` where practical, and breaking changes are documented in [`CHANGELOG.md`](../../CHANGELOG.md).

## Purpose

Jolt lets JavaScript and TypeScript developers write systems software (command-line tools, network services, databases, runtimes, and libraries) with familiar syntax, compile-time memory and concurrency safety, zero garbage collection, and native LLVM performance.

## Principles

Every feature in Jolt is evaluated against five principles, in priority order:

1. **Familiar to TypeScript developers, yet its own language.** Jolt adopts TypeScript syntax and familiar method names (`map`, `filter`, `push`, `split`, `trim`, `includes`, `Map`, `Set`, `Math`, `console`). It does not emulate Node.js or JavaScript's historical quirks, and it hides no heap allocation, global state, or implicit failure.
2. **No silent semantic traps.** When familiar TypeScript syntax would behave differently in Jolt, the compiler rejects it with an error and a concrete fix rather than silently doing something unexpected. The deliberate exceptions are listed under [Where the same code still differs](#where-the-same-code-still-differs).
3. **Safe by default.** Use-after-free, data races, null dereferences, and resource leaks are prevented at compile time. Low-level `unsafe` blocks and C FFI are opt-in per package (`"unsafe": true` in `jolt.json`).
4. **Visible costs.** Heap allocation appears explicitly in types (`Shared`, `Channel`, `Promise`, dynamic arrays, and escaping interface or recursive boxes), objects are never implicitly deep-copied (explicit `.clone()` is required), and slices/views borrow rather than copy.
5. **One clear way to do each thing.** Prefer a small, orthogonal set of rules over overlapping features.

## Core language and type system

| Area | Decision | Rationale |
| --- | --- | --- |
| Syntax | TypeScript syntax wherever practical | Minimizes learning curve for TypeScript developers (Principle 1) |
| Primitive types | `string`, `number` (`f64`), `boolean`, sized integers `i8` to `i128`, `u8` to `u128`, `isize`, `usize`, `f32`, `f64` | Covers both everyday TypeScript numeric code and exact systems layouts |
| Removed types | No `any`, `unknown`, or `undefined`; `null` is the single absent value | Eliminates untyped escape hatches and the `null` vs `undefined` split (Principles 3, 5) |
| Optionals | `T?` (also accepts `T \| null`); `!` is runtime-checked | Single nullable model with explicit null handling and no silent null propagation (Principles 2, 3) |
| Generics | Monomorphized per concrete type argument | Zero-cost abstraction with full LLVM specialization (Principle 4) |
| Errors | Explicit `Result<T, E>` with `try expr` and `expr catch ...`; no exceptions | Control flow and failure paths remain visible in signatures and call sites (Principles 1, 4) |
| Equality | `===` compares values by content; `==` is removed | Objects without `Shared` have no pointer identity, so value equality is consistent everywhere (Principles 2, 5) |
| Division | `/` returns `number`; integer division uses `a.div(b)` | Prevents `items.length / 2` from silently truncating (Principle 2) |
| Conversions (`as`) | Checked at run time for narrowing and float-to-int conversions (`as f32` rounds) | No silent integer truncation or wraparound (Principle 3) |
| Integer overflow | Traps in debug and test builds; wraps or elides in `--release` unless using `wrap`, `clamp`, or `safe` | Matches Rust's debug-safety and release-speed trade-off |
| Lengths and indices | Signed (`isize`) | Prevents underflow traps in ordinary loops like `arr.length - 1` or `i >= 0` (Principle 2) |
| Bitwise operators | Require an explicit sized integer type (`i32`, `u64`, `usize`, and so on) | TypeScript silently truncates bitwise operations to 32-bit integers (Principle 2) |
| Strings | UTF-8 with `StringPos` cursors; `s.length` and `s[i]` are compile errors | Avoids UTF-16 code-unit vs UTF-8 byte indexing bugs (Principle 2) |
| Truthiness | Conditions must be `boolean` or an optional value (`if (count)` is an error) | Eliminates `0` and `""` falsiness bugs (Principle 2) |
| Unions and narrowing | Object unions require a discriminant field; `typeof` returns a narrowed string set | Enables sound runtime dispatch and catches impossible branches at compile time (Principles 2, 3) |
| Enums | Exhaustive in `switch`; optional integer representation (`enum Level: u8`) | Prevents invalid raw integers from sneaking into enums while supporting C ABI layouts (Principle 3) |
| `switch` cases | Each `case` has its own block scope | Prevents reading uninitialized `let` bindings across cases (Principle 3) |
| Closures | Unified model: captures are read-only, `mut`, or `own` depending on usage | Keeps closure safety, single-use `own` callbacks, and thread safety under one rule set (Principle 5) |

## Ownership, borrowing, and `mut` / `own` / `ref`

Jolt manages memory with single ownership and lexical lifetimes, with no garbage collector and no lifetime annotations (see [Memory and Ownership](memory-and-ownership.md) for the full model).

- **Move on whole-variable binding:** `const b = a` or `let b = a` moves owned values (objects, arrays, maps, handles with cleanup) so `a` cannot be used afterward. Primitives (`number`, `boolean`, integers) and reference-counted strings copy; `.clone()` requests an explicit copy.
- **Borrowing by default:** Reading a field (`app.config`), indexing (`users[0]`), slicing (`View<T>`), or passing an argument borrows without copying.
- **Deterministic cleanup:** Classes implementing `[Symbol.dispose]()` are always cleaned up automatically when their owning scope ends, with no `using` keyword to forget.
- **Opt-in strict consumption:** `@mustUse` warns when a return value is ignored, and `@linear` on a `class` requires every instance to be explicitly consumed instead of silently dropped.

### Why `mut`, `own`, and `ref` exist

Three modifiers express access modes: `mut` (mutates the argument in place), `own` (takes ownership), and `ref` (returns a borrow).

| Question | Answer |
| --- | --- |
| Why not infer them everywhere? | Interface methods, stored callback types, and `@extern("C")` declarations have no body to inspect, and library boundaries need explicit contracts. |
| Where must they be written? | On interface methods, function types in fields or aliases, `@extern("C")` declarations, and functions that consume an argument and return it (`own`). Everywhere else (regular functions, methods, and inline callbacks), modes are inferred automatically. |
| Why these names? | `mut` is concise and familiar; `own` matches ownership terminology directly without implying a wrapper type (`Owned<T>`) or being ambiguous (`take`). Unmarked parameters default to a read-only borrow, so omitting a modifier is always safe. |
| How do views work? | `arr.slice(a, b)` returns a zero-copy `View<T>` (pointer plus length). Mutating through a view requires an exclusive `mut` view (`const part = mut arr.slice(1, 3)`). Views cannot outlive the array they borrow from. |

## Standard library and prelude

- **`Noun.verb` namespaces:** Every `std/*` module groups operations on a `PascalCase` namespace (`Fs.readText`, `Path.join`, `Os.args`, `Env.get`, `Process.run`, `Time.sleep`, `Http.fetch`, `Json.parse<T>`, `Gzip.compress`, `Crypto.uuid`, `Random.float`, `Iter.range`, `Log.field`, `Float.PI`, `Int.gcd`, `Mem.alignUp`). Call sites stay readable and avoid top-level name collisions.
- **Built-in `Error` interface:** `interface Error { readonly message: string; }` lives in the global prelude and is implemented by every standard library error class (`IoError`, `HttpError`, `JsonError`, `NetError`, `ProcessError`, `CryptoError`, `RegexError`, `CliError`, `BigIntError`, `DateTimeError`, `Utf8Error`, `TimeoutError`, `CompressError`, and `CrashError`). Functions combining multiple fallible modules can return `Result<T, Error>` without importing every concrete error class, while concrete classes remain available for field inspection or `instanceof` narrowing.
- **No implicit `process` global:** Arguments (`Os.args()`, `Os.program()`), exit (`Os.exit()`), and environment variables (`Env.get()`, `Env.set()`, `Env.remove()`) come from explicit `std/os` imports so capabilities are auditable.
- **Strict parsing:** `number.parse(text)` and `i32.parse(text, radix?)` return `T?` and reject trailing characters, whitespace, and out-of-range values. `parseInt`, `parseFloat`, and `Number(x)` are compile errors pointing to `.parse()`.
- **No hidden randomness or globals:** `Math.random()` is replaced by `Random.float()` (`std/random`) and `Crypto.randomBytes()` (`std/crypto`). `NaN` and `Infinity` live under `Number.NaN`, `Number.POSITIVE_INFINITY`, and `Number.NEGATIVE_INFINITY`.
- **Zero-copy string and collection views:** `string.slice`, `trim`, and `split` share underlying UTF-8 bytes; `Map.keys()`, `Map.values()`, and `Set.values()` return borrowed views; `Map` and `Set` preserve insertion order using a SwissTable index; `std/iter` provides lazy zero-intermediate-allocation iterators.
- **Consistent formatting and `console`:** `console.log`, `error`, `warn`, `info`, `debug`, and `trace` print Jolt's canonical single-line value representation (not Node's inspector format). `debug` and `trace` output is controlled by `JOLT_LOG`.

## Concurrency and safety

- **TypeScript syntax, Go-style tasks, Rust-style safety:** `async`/`await` runs stackless coroutines on a multi-core work-stealing scheduler, spawning no worker threads until concurrency is actually used. `spawn` schedules concurrent work onto worker cores, `blocking` offloads synchronous blocking calls to a bounded OS thread pool, `Channel<T>` moves owned values between tasks, and `Shared<T>` / `Weak<T>` provide synchronized shared state.
- **Structured cancellation:** Unawaited promises are a compile error. Dropping a `Promise<T>`, losing a `Promise.race`, or failing an entry in `Promise.all` cancels remaining tasks and runs their `[Symbol.dispose]()` cleanups deterministically.
- **Crash containment (`isolate`):** `isolate(fn)` catches panics and runtime traps (overflow, out-of-bounds, assertion failures) inside a task boundary and returns `Result<T, CrashError>` so a server can isolate faulty requests without crashing the process.
- **Compile-time dependency sandboxing:** Third-party packages declared in `jolt.json` cannot import `std/fs`, `std/net`/`std/http`, `std/os`/`std/process`, `std/io`/`std/log`, or `unsafe`/`std/mem` unless explicitly granted in `"allow": [...]` and verified in CI via `jolt audit`. See [Packages and Workspaces](../how-to/packages-and-workspaces.md).

## Compiler structure

The Jolt compiler is written in Jolt itself, and its internal data layout is deliberately designed to fit single ownership and cache-friendly native code without pointer graphs or reference cycles:

- **Flat arrays addressed by integer indices.** Syntax tree nodes (`Tree`), resolved symbols, types, control-flow blocks, and diagnostics live in contiguous arrays rather than heap-allocated trees of parent-child pointers. A node, symbol, or type is identified by a small integer index into its owning array.
- **Why index keys matter.** An integer index is a trivial copied value: any compiler pass can pass node IDs or type IDs around, store them in side tables, or use them as keys in query caches without cloning subtrees, fighting borrows, or building reference cycles. Contiguous arrays also keep related nodes close together in CPU cache and free an entire compilation unit in a handful of array deallocations.
- **Queries keyed by indices.** After the lexer and parser build the indexed `Tree` straight through for each source file, semantic phases (`names`, `types`, `flow`, `ownership`, `evaluate`, `lint`) and `codegen` communicate by calling cached query functions keyed by those array indices. Each piece of language logic lives in one home module, and errors travel alongside cached query results so every diagnostic is deterministic and reported once.

See [Architecture and Roadmap](architecture-and-roadmap.md#deep-modules-connected-by-queries) for how these modules connect across CLI builds, `jolt check` caching, and `jolt lsp`.

## Adopted ideas and deliberate non-goals

### Adopted from other ecosystems

| Idea | Inspiration | In Jolt | Rationale |
| --- | --- | --- | --- |
| Capability permissions | Deno | `"allow": ["net"]` per dependency plus `jolt audit` | Memory safety alone does not prevent supply-chain filesystem or network abuse (Principle 3) |
| Generational arenas | Vale, game engines | `Pool<T>` and `Handle<T>` in `std/collections` | Graphs and parent-linked trees without reference cycles or locks |
| Crash isolation | Erlang | `isolate(fn)` returning `Result<T, CrashError>` | Services survive faulty requests cleanly |
| Compile-time evaluation | Zig | Module-level `const` evaluation into `.rodata` | Lookup tables and constant data at zero runtime cost (Principle 4) |
| Embedded assets | Go | `import x from "./file" with { type: "text" \| "bytes" }` | Single self-contained native executables using standard TS import attributes (Principle 1) |
| Single binary and cross-compiling | Go, Zig | `jolt build --target ... [--static]` | Deployment is copying one binary |
| Editions | Rust | `"edition"` in `jolt.json` | Allows language evolution after `v1.0.0` without breaking existing packages |
| Lazy zero-copy iteration | Rust iterators | `View<T>.filter(...)` and `std/iter` | Expressive pipelines without intermediate array allocations (Principle 4) |

### Deliberately left out

| Idea | Why left out |
| --- | --- |
| `defer` | Automatic `[Symbol.dispose]()` cleanup at scope exit cannot be forgotten and avoids a second cleanup mechanism (Principle 5). |
| Macros | Introduces a second metaprogramming language inside the language (Principle 5). |
| `match` expressions | Exhaustive `switch` already covers discriminated unions and enums using TypeScript syntax (Principle 1). |
| Actors | Overlaps with `Channel<T>` and `Shared<T>` (Principle 5). |
| Extension methods | Obscures where methods are defined and complicates name resolution. |
| Operator overloading | Not present in TypeScript (Principle 1); keeps expression costs predictable (Principle 4). |
| Lifetime annotations on structs | Avoids the annotation complexity Jolt is designed to eliminate; `Pool<T>` / `Handle<T>` covers graph structures. |
| Optional garbage collector | Two memory models would fragment the standard library and package ecosystem. |
| Untyped compile-time generics | Checking generic bodies against constraints keeps errors at the call site instead of deep inside template expansions. |

## Where the same code still differs

Principle 2 turns most TypeScript semantic traps into compile errors. The cases below are the deliberate places where valid TypeScript code also compiles in Jolt with different runtime semantics:

| Code | TypeScript / JS | Jolt | Why |
| --- | --- | --- | --- |
| `a === b` on objects, `switch (a)` | Reference identity | Structural content equality | Objects without `Shared` have value semantics |
| `map.get({ x: 1 })` | Never matches | Matches equal key contents | Follows from value `===` |
| `"a" < "b"`, `padStart`, `split("")` | UTF-16 code units | Unicode scalar values (UTF-8) | Correct handling of emoji and non-BMP text |
| `arr[i]` out of range | `undefined` | Runtime trap (`arr.at(i)` returns `T?`) | No `undefined` type |
| `x!` on `null` | Silently proceeds with `null` | Runtime trap | `!` is checked at run time |
| `n.div(0)` / `n % 0` on integers | `NaN` | Runtime trap | Integers have no `NaN` |
| Negative or fractional counts (`repeat(2.9)`, `padStart(-1)`) | Truncated or clamped | Runtime trap (`invalid-count`) | Invalid counts fail loudly instead of hiding bugs |
| `(-0).toString()`, `` `${-0}` `` | `"0"` | `"-0"` | Consistent with `console.log(-0)` |
| `1e21.toFixed(2)` | `"1e+21"` | Fixed decimal digits | `toFixed` always emits fixed decimal notation |
| Sized integer overflow (`u8`, `i32`, and so on) | N/A | Traps in debug; use `wrap`, `clamp`, or `safe` | Explicit overflow control |
| `null` in defaults, spreads, `?.` | Distinct from `undefined` | Single absent value (`null`) | One absence model |
| Dynamic `text.replace(a, b)` with `$&` | Interpreted as replacement pattern | Inserted literally | External input is never treated as a pattern |
| Dynamic `console.log(text, n)` with `%d` | Format specifier interpolation | Printed literally | Prevents unexpected format injection |
| Unawaited or dropped `Promise<T>` | Keeps running in background | Compile error or cancelled on drop | Tasks cannot outlive their owner |
| Losers of `Promise.race` / failed `Promise.all` | Keep running | Cancelled automatically | Structured concurrency |
| `[Symbol.dispose]` in `const` | Requires `using` | Always runs at scope exit | Prevents resource leaks |
| Concurrent task execution order | Single-threaded event loop | Multi-core parallel scheduler | True parallel execution |

For deeper discussions of specific subsystems, see [Memory and Ownership](memory-and-ownership.md), [Errors and Safety](errors-and-safety.md), [Concurrency Model](concurrency-model.md), and [Coming from TypeScript](coming-from-typescript.md).
