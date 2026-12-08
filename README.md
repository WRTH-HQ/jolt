# Jolt

Status: design sketch. Nothing is implemented yet.

Jolt is a systems language for TypeScript developers. It keeps TypeScript's
syntax and habits wherever it can, compiles to native code, and has no garbage
collector. Memory safety comes from ownership and borrowing, which the
compiler works out from ordinary-looking code.

- [Types](docs/types.md): what stays from TypeScript, what goes, and `T?`.
- [Ownership](docs/ownership.md): how memory is managed without a GC.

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
| `const b = a` shares the object    | `const b = a` moves it; `a` is unusable      |
| `x?: string`                       | `x: string?`                                 |
| `any`, `unknown`, `undefined`      | Removed. `null` is the only "no value"       |
| `number` only                      | `number` (an `f64`) plus `i32`, `u64`, etc.  |
| Types erased at run time           | Types decide memory layout                   |

## Safety target

| Problem                       | C         | Rust (safe code)            | Jolt (goal)                    |
| ----------------------------- | --------- | --------------------------- | ------------------------------ |
| Use after free, double free   | possible  | prevented                   | prevented                      |
| Null dereference              | possible  | prevented                   | prevented (`T?` must be checked) |
| Out-of-bounds access          | possible  | prevented (checked)         | prevented (checked)            |
| Uninitialized memory          | possible  | prevented                   | prevented                      |
| Data races                    | possible  | prevented                   | prevented (thread design open) |
| Integer overflow              | undefined for signed | checked in debug, wraps in release | always checked    |
| Escape hatch in app code      | everything | `unsafe` blocks            | none; only `extern` bindings   |

Jolt aims for the same core guarantees as safe Rust and is stricter in the
last two rows. It does not claim to be safer than Rust in the first five:
those are already fully prevented there.
