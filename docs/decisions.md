# Design decisions

Status: design sketch. Nothing here is implemented yet.

This is the record of what Jolt is, what has been decided, and why. When two
documents disagree, this one wins.

## Purpose

Jolt lets a JavaScript or TypeScript developer write system software:
command-line tools, servers, databases, drivers, runtimes. It should feel
like home to read and write, be memory safe and resource safe without a
garbage collector, and run close to the speed of Rust.

## Principles

Every decision below is tested against these five, in this order.

1. **It looks like TypeScript.** If TypeScript has a syntax for something,
   Jolt uses it.
2. **Differences are compile errors.** Where Jolt cannot behave like
   TypeScript, the code must fail to compile with a message that says what to
   write instead. The same code must never silently do something else.
3. **Safe by default.** Memory bugs, data races and leaked resources are
   prevented by the compiler. The escape hatch is opt-in per package.
4. **Costs are visible.** Heap allocation always shows in a type name, and
   objects are never copied unless the code says `.clone()`.
5. **One way to do each thing.** A small language is easier to learn than a
   flexible one.

## Agreed with the project owner

These are fixed. Later design work builds on them and does not reopen them.

| Area            | Decision                                                                  |
| --------------- | ------------------------------------------------------------------------- |
| Syntax          | TypeScript syntax wherever possible                                       |
| Memory          | No garbage collector; ownership and borrowing                             |
| Primitive types | `string`, `number` (an `f64`), `boolean`, plus `i8`…`i64`, `u8`…`u64`, `f32`, `f64` |
| Removed types   | No `any`, `unknown` or `undefined`; `null` stays                          |
| Optional        | `x: string?`, not `x?: string`                                            |
| `!`             | Kept: `x!` on an optional, checked at run time                            |
| Generics        | TypeScript syntax, compiled per concrete type                             |
| Errors          | `Result<T, E>`, with `try f()` and `f() catch ...`; no exceptions          |
| Equality        | `===` compares contents; `==` is removed                                  |
| Concurrency     | TypeScript syntax, Go-style tasks and channels, Rust-style safety: `async`/`await`, `spawn`, `Channel<T>`, `Shared<T>` |
| `Promise.all`   | Stops at the first failure; there is no `tryAll`                          |
| References      | Borrows work as in Rust for parameters, locals and results, with no annotations |
| `unsafe`        | Allowed only in packages that opt in                                      |

## The `mut`, `own` and `ref` question

These three words mark how a function uses an argument (`mut` changes it,
`own` keeps it) and whether a result is a borrow (`ref`). The question was
whether they should exist at all, and if so under what names. It was examined
from eight directions.

| Angle            | Question                                    | Finding |
| ---------------- | ------------------------------------------- | ------- |
| **Necessity**    | Can the compiler always work it out?        | No. An interface method, a stored callback type and a C declaration have no body to read. Reading every implementation instead fails for libraries, where implementations are written later by someone else. |
| **Frequency**    | How often does a developer type them?       | Rarely. They are needed only in the three places above. Ordinary functions, methods, locals and callbacks passed as arguments are all inferred. |
| **Familiarity**  | Will a TypeScript developer recognise them? | `mut` reads as "mutate", a word the JS world already uses (state mutation, GraphQL mutations). A modifier before a parameter name matches `constructor(private x: T)`. |
| **Alternatives** | Is there a better spelling?                 | Type-style (`Mut<T>`, `Owned<T>`) looks like a type that could go in a field, which it cannot. Swift's `inout` / `consuming` are longer. `take` is ambiguous, since every function "takes" parameters. `move` and `keep` were close; `own` wins because the concept is called ownership everywhere else. |
| **Reading**      | Does a signature read as a sentence?        | `write(mut this, own chunk: Bytes)` reads "changes this, owns chunk". |
| **Tooling**      | How does a developer learn them?            | The editor shows inferred modes with the same words (`archive(own u)`), so they are learned by reading before they are ever typed. |
| **Safety**       | What does an unmarked parameter mean?       | The least access: read-only. Forgetting a word can only make a signature stricter, never unsafe. |
| **Evolution**    | What if this turns out wrong?               | Adding a word later is easy; removing one breaks code. So the set is kept at three and nothing else is added. |

**Decision: keep `mut`, `own` and `ref`, and narrow where they are needed.**

- **Written** on interface methods, function types stored in fields, and C
  declarations.
- **Inferred** everywhere else, including exported functions.
- **Callbacks passed as arguments take their modes from the closure.**
  `items.forEach((x) => { x.count += 1; })` works without `forEach`
  declaring anything, because the compiler builds `forEach` for that closure.
- **Exported functions are inferred like any other.** A library author who
  wants to promise a signature writes the words on it, and the compiler
  holds the body to them. There is no generated declaration file: the
  compiler reads library source directly, as Rust and Go do.

## Designer decisions

Made after the owner handed over the remaining design. Each lists the
principle it follows.

| Topic | Decision | Why |
| ----- | -------- | --- |
| Integers with `number` | An integer converts to `number` automatically when mixed with one. The reverse needs `as`. | `sum / items.length` must work (1). Widening is exact up to 2^53, the same limit TypeScript has. |
| Integer division | `/` on two integers gives an integer. | Choosing an integer type is already opting in to systems behaviour; every systems language does this. |
| `as` | Checked: a value that does not fit stops the program. | No silent truncation (3). |
| Truthiness | A condition must be a `boolean` or an optional object. `if (count)` and `if (name)` are errors. | `0` and `""` being false is a known bug source, and an error is better than a guess (2). |
| `arr[i]` and `arr.at(i)` | `arr[i]` out of range is a bug and stops the program. `arr.at(i)` returns `T?`. | TypeScript returns `undefined`, which Jolt does not have (2). `at` already exists in JavaScript. |
| String length | Strings are UTF-8. `s.length` is an error; use `s.byteLength` or iterate characters. | JavaScript counts UTF-16 units, so any `length` would differ silently (2). |
| `slice` | Copies, as in TypeScript; the compiler skips the copy when the result is only read. `view(a, b)` gives a window that can change the original. | Same behaviour as TypeScript by default (2), zero-copy when it matters. |
| Heap allocation | Always named in the type: `T[]`, `string`, `Map`, `Set`, `Box<T>`, `Shared<T>`, `Promise<T>`, stored functions. Mixed interface values and recursive fields need `Box<T>`. | Costs are visible (4). Replaces the earlier automatic boxing. |
| `catch` | A third form, `catch (e) => { ...; return fallback; }`, computes a fallback. | Logging and carrying on was impossible with the two original forms. |
| Module level | Only declarations and compile-time constants. No module-level `let`, no code that runs on import. | Removes global mutable state and import-order bugs (3). |
| Exports | Named exports only. | One way (5). |
| C declarations | `declare function`, as TypeScript already uses for code defined elsewhere. | Familiar syntax (1). |
| `unsafe` | A prefix word like `try` and `await`: `unsafe write(fd, p, n)`. Also a block form. | Consistent with the other prefix words (5). |
| Attributes | TypeScript decorator syntax: `@extern("C")`, `@layout("C")`, `@inline`. | Familiar syntax (1). |
| Tests | `test("name", () => { expect(x).toEqual(y); })`, run by the built-in tool. | The shape every JS test runner uses (1). |
| Compiler | Written in TypeScript first, emitting C. Rewritten in Jolt later. | Contributors are TypeScript developers, and TypeScript source ports to Jolt almost line for line. See [roadmap](roadmap.md). |

## Still unproven

These rules are designed but can only be validated by building the checker.

- **Mode inference at scale.** Inferring read / `mut` / `own` across large
  programs with recursion and generics, with error messages that point at
  the real cause.
- **Borrow tracking for locals and results** without lifetime annotations.
- **Borrowing tasks.** Proving that a promise which borrows is awaited before
  the borrow ends, including through helpers such as `map`.
- **Speed.** "Close to Rust" is the target the design allows, not a
  measurement.
