# Jolt

Status: design sketch. Nothing is implemented yet.

Jolt is a systems language for TypeScript developers. It keeps TypeScript's
syntax and habits wherever it can, compiles to native code, and has no garbage
collector. Memory safety comes from ownership and borrowing as in Rust, which
the compiler works out from ordinary-looking code with no annotations.

- [Types](docs/types.md): what stays from TypeScript, what goes, and `T?`.
- [Objects, interfaces, classes and generics](docs/objects.md)
- [Ownership](docs/ownership.md): how memory is managed without a GC.
- [Errors](docs/errors.md): `Result<T, E>` with `try` and `catch`, no exceptions.
- [Concurrency](docs/concurrency.md): `async`/`await`, `spawn`, channels and `Shared<T>`.

## Design goal

A TypeScript developer should be able to read Jolt on day one and write it in
the first week. The test for every feature is: does this look and behave the
way TypeScript does? When the answer has to be no, the difference should show
up as a compile error that explains itself, never as different behaviour at
run time.

## What stays the same

- `const`, `let`, functions, arrow functions, classes, `interface`, `type`
- `string`, `number`, `boolean`, `null`, `void`, `never`
- Arrays (`T[]`), tuples, `Map`, `Set`, generics, enums
- Union types and narrowing (`typeof`, discriminant fields, `!== null`)
- `?.`, `??`, template literals, destructuring, spread
- `import` / `export`, `for...of`, `if`, `switch`, `while`

## What is different

| TypeScript                         | Jolt                                         |
| ---------------------------------- | -------------------------------------------- |
| Garbage collected                  | Ownership; memory freed at end of scope      |
| Any object can be stored anywhere  | A stored object has one owner; the rest borrow |
| `x?: string`                       | `x: string?`                                 |
| `any`, `unknown`, `undefined`      | Removed. `null` is the only "no value"       |
| `number` only                      | `number` (an `f64`) plus `i32`, `u64`, etc.  |
| Types erased at run time           | Types decide memory layout                   |
| `===` compares object identity     | `===` compares contents; `==` is removed     |
| `throw`, `try { } catch { }`       | `Result<T, E>`, `try f()`, `f() catch ...`   |
| Shared objects by default          | Sharing is opt-in with `Shared<T>`           |
| Async runs on one thread           | Async runs on a thread pool                  |
| Class `extends`                    | Interfaces and composition                   |

## Safety target

| Problem                       | C         | Rust (safe code)            | Jolt (goal)                    |
| ----------------------------- | --------- | --------------------------- | ------------------------------ |
| Use after free, double free   | possible  | prevented                   | prevented                      |
| Null dereference              | possible  | prevented                   | prevented (`T?` must be checked) |
| Out-of-bounds access          | possible  | prevented (checked)         | prevented (checked)            |
| Uninitialized memory          | possible  | prevented                   | prevented                      |
| Data races                    | possible  | prevented                   | prevented                      |
| Integer overflow              | undefined for signed | checked in debug, wraps in release | always checked    |
| Escape hatch in app code      | everything | `unsafe` blocks            | none unless the package opts in |

Jolt aims for the same core guarantees as safe Rust and is stricter in the
last two rows. It does not claim to be safer than Rust in the first five:
those are already fully prevented there.

### `unsafe`

Raw pointers, manual memory and calls into C are needed to write the standard
library, allocators and drivers. They are allowed only inside `unsafe` blocks,
and only in packages whose manifest declares `unsafe: true`. Application code
that does not opt in cannot contain one, and the build tool lists every
package in a program that does.
