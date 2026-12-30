# Coming from TypeScript

At first glance, Jolt reads almost like TypeScript: you see `const`, `let`, `function`, `class`, `interface`, `type`, `async`/`await`, template strings, and familiar methods like `map`, `filter`, `push`, `trim`, and `split`. That familiarity is intentional so you can read and write useful code right away.

Under the hood, however, Jolt is a **systems language compiled ahead of time to native machine code** through LLVM. There is no JavaScript virtual machine, no garbage collector, no dynamic object prototypes, and no implicit type coercion. Understanding *why* Jolt departs from JavaScript in specific places turns surprises into clear mental models.

## Ahead-of-time native compilation and `main`

TypeScript erases its types and emits JavaScript that executes top to bottom inside Node.js or a browser. Because JavaScript is dynamic, it tolerates `any`, `unknown`, `var`, and arbitrary top-level statements running during module import.

Jolt compiles directly to a standalone native binary. The compiler must know the exact memory layout and type of every value before generating machine instructions:

- **Every executable starts at `function main()`.** Top-level code contains only declarations and module-level `const` bindings (test files ending in `.test.jt` are the exception). No code runs hidden inside an `import`.
- **No `any`, `unknown`, or `var`.** Static types hold everywhere. Use generics (`function id<T>(x: T): T`), discriminated unions, or interfaces instead of untyped escape hatches, and use `const` or `let` for bindings.
- **No ambient `process` or `Math.random()`.** Command-line arguments (`Os.args()`), environment variables (`Env.get()`), exit (`Os.exit()`), and randomness (`Random.float()`, `Crypto.randomBytes()`) come from explicit `std/*` imports so a package's system capabilities can be audited at compile time.

```ts
import { Env } from "std/os";

function main(): void {
  const user = Env.get("USER") ?? "guest";
  console.log(`hello, ${user}`);
}
```

## Value semantics and structural `===`

In JavaScript, every object lives on the heap behind a reference, so `{ x: 1 } === { x: 1 }` is `false` because the two objects sit at different memory addresses. That also means looking up `{ x: 1 }` in a `Map` never matches unless you kept the exact same object reference. JavaScript also retains `==` with its notorious coercion table (`"" == 0`, `[] == false`).

In Jolt, plain objects and class instances are **inline values**, not heap pointers with hidden object identities:

- **Only `===` and `!==` exist.** Loose `==` and `!=` are removed.
- **`===` compares by content.** Two objects, arrays, or class instances with equal fields are equal (`{ x: 1 } === { x: 1 }` is `true`), and `Map` or `Set` lookups match equal keys by content.
- **Shared identity is explicit.** Only when you wrap data in `Shared<T>` do multiple handles refer to the same heap cell.

```js
// JavaScript / TypeScript
const same = { x: 1 } === { x: 1 }; // false (different heap pointers)
```

```ts
// Jolt
const a = { x: 1 };
const b = { x: 1 };
console.log(a === b); // true (same contents)
```

## One absent value: `null` without `undefined`

JavaScript splits absence across `null` and `undefined`. Omitting a property gives `undefined`, indexing past the end of an array gives `undefined`, reading an uninitialized `let` gives `undefined`, and JSON drops `undefined` while keeping `null`.

Jolt has **no `undefined`**. `null` is the single absent value, written as `T?` (shorthand for `T | null`), and every variable must be initialized before it is read:

- Omitting an optional field (`nickname: string?`) or a trailing optional argument produces `null`.
- Reading an out-of-bounds array index (`items[99]`) does not silently return `undefined`; it stops immediately as a runtime bug. When an index might legitimately be out of range, call `items.at(99)`, which returns `T?`.
- The non-null assertion `user!` is not a TypeScript-only compile-time cast that vanishes at run time; in Jolt it is checked at run time and stops the program if `user` is `null`.
- Conditions in `if` and `while` accept only `boolean` or an optional `T?` (checking for non-null). Writing `if (count)` or `if (name)` is a compile error, eliminating bugs where `0` or `""` is accidentally treated as absent.

For the full rationale behind `T?` and `null`, see [Errors and Safety](errors-and-safety.md#why-there-is-only-one-absent-value-null).

## Sized numbers, explicit casts, and UTF-8 strings

JavaScript has one everyday numeric type: 64-bit floating-point `number`. That works for general scripting, but systems code needs exact byte sizes for network protocols, file formats, cryptographic math, and memory-efficient arrays.

Jolt keeps `number` (an alias for `f64`) so ordinary math feels natural, and adds explicit fixed-width integers (`i8` through `i128`, `u8` through `u128`, `isize`, `usize`) and `f32`:

- **No silent mixing or truncation.** Smaller integers widen automatically to larger integers of the same signedness (`u8` to `u32`) and integers widen to `number`, but narrowing, switching signedness, or converting float to integer requires an explicit checked `as` cast (`Math.floor(x) as i32`).
- **Division stays predictable.** `/` always produces a floating-point `number` (`10 / 4` is `2.5`, never silently truncated). Integer division uses `.div()` (`(lo + hi).div(2)`).
- **Signed lengths.** `items.length` has type `isize` rather than `usize`, preventing unsigned underflow traps in familiar loops like `items.length - 1`.
- **Explicit bitwise widths.** JavaScript silently converts floats to 32-bit integers before applying `&`, `|`, `^`, or `<<`. Jolt requires an explicit sized integer type (`u32`, `u64`, and so on) so bit widths are never guessed.
- **Strict parsing.** Instead of `parseInt("42px")` quietly returning `42` or `Number("")` returning `0`, every numeric type provides `T.parse(text)` returning `T?` and rejecting whitespace or trailing garbage (`u16.parse("8080") ?? 3000`).

```js
// JavaScript / TypeScript
const port = parseInt("8080px", 10); // 8080 (silently ignores "px")
```

```ts
// Jolt
const port: u16 = u16.parse("8080") ?? 3000;
const bad = i32.parse("42px"); // null
```

Strings also reflect native UTF-8 reality. JavaScript strings are UTF-16 code-unit sequences where `"😀".length` is `2` and `s[0]` can slice an emoji in half. Jolt strings are always valid UTF-8, and `s.length` and `s[i]` are compile errors. Use `s.byteLength` for raw byte counts, iterate characters with `for (const ch of s)`, and slice safely with `StringPos` cursors returned by `s.start`, `s.end`, `s.next(pos)`, and `s.indexOf(...)`. Likewise, `s.replace(a, b)` inserts `b` literally rather than interpreting `$&` replacement patterns.

## Explicit `Result<T, E>` instead of exceptions

TypeScript relies on `throw` and `try { ... } catch (e)` blocks, where `e` is untyped and nothing forces a caller to know a function can throw.

Jolt has no exceptions. Functions that can fail return `Result<T, E>` (`Ok(value)` or `Err(error)`), and callers must handle every `Result` with `try` (propagate upward) or `catch` (recover inline). Every standard library error implements the built-in `Error` interface, so you do not need to import error classes just to combine fallible calls.

```js
// JavaScript / TypeScript
function loadPort(path: string): number {
  try {
    return parseInt(readFileSync(path, "utf8"), 10);
  } catch (e) {
    return 8080;
  }
}
```

```ts
// Jolt
import { Fs } from "std/fs";

function loadPort(path: string): number {
  const raw = Fs.readText(path) catch "8080";
  return number.parse(raw.trim()) ?? 8080;
}
```

See [Errors and Safety](errors-and-safety.md) for why Jolt separates recoverable `Result` errors from programming bugs.

## Ownership, mutability, and deterministic cleanup

In JavaScript, assigning `const b = a` creates two references to the same heap object, and a garbage collector cleans up memory whenever it decides to run.

In Jolt, single ownership replaces the garbage collector:

- **`const` vs `let`** works like TypeScript: `const` stops you from reassigning the variable name, not from mutating fields of an object inside it (only module-level `const` bindings are deeply read-only).
- **Whole-variable bindings move objects.** Writing `const b = a` transfers ownership of an object, array, or map from `a` to `b`; `a` cannot be used afterward unless you explicitly copy with `const b = a.clone()`. Primitive numbers, booleans, and strings copy cheaply so you never `.clone()` them.
- **Passing arguments borrows by default.** You do not copy an array or object when passing it to a function, and you rarely write ownership annotations: the compiler infers whether a regular function reads, mutates (`mut`), or consumes (`own`) each parameter. You only need to write `mut` or `own` on bodyless signatures (interfaces, stored callback types, `@extern("C")`) or when explicitly promising a public contract.
- **Cleanup is automatic without `using`.** Any class defining `[Symbol.dispose](): void` is cleaned up automatically when its owner leaves scope, including on early returns from `try`.

```ts
function pushGreeting(mut out: string[], name: string): void {
  out.push(`hello, ${name}`);
}

function main(): void {
  const lines: string[] = [];
  const user = "jolt";
  pushGreeting(lines, user);
  console.log(`${user}: ${lines[0]}`);
}
```

For the full mental model and all eight ownership rules, read [Memory and Ownership](memory-and-ownership.md).

## Multi-core structured concurrency vs the event loop

JavaScript runs `async` functions on a single-threaded event loop: two functions never execute at the exact same instant, unawaited promises keep running in the background, and losers of `Promise.race` keep working until they finish on their own.

Jolt's `async` tasks run **in parallel across all CPU cores** on a work-stealing scheduler:

- There are no `.then()` chains; use `await` inside `async` functions.
- Dropping or ignoring a `Promise<T>` is a compile error, and losing tasks in `Promise.race` or remaining tasks after a failure in `Promise.all` are cancelled and cleaned up automatically.
- Because tasks run simultaneously on different cores, two concurrent tasks cannot mutate the same local variable or object directly; use `Channel<T>` to move values between tasks or `Shared<T>` for synchronized state.

See [Concurrency Model](concurrency-model.md) for how tasks, cancellation, and data-race checks fit together.

## Where identical code still behaves differently

Jolt turns almost every TypeScript pitfall (`==`, `undefined`, `parseInt`, `s.length`, `if (count)`, unawaited promises) into a compile error with a helpful fix. A small set of valid TypeScript expressions also compile in Jolt with intentionally different runtime behavior:

| Expression | TypeScript / JS | Jolt |
| --- | --- | --- |
| `a === b` on objects, `map.get({ x: 1 })` | Compares object references | Compares structural contents |
| `"a" < "b"`, `padStart`, `split("")` | Counts UTF-16 code units | Counts Unicode scalar values (UTF-8) |
| `arr[i]` out of bounds | Returns `undefined` | Runtime bug trap (use `arr.at(i)` for `T?`) |
| `x!` when `x` is `null` | Unchecked type cast | Runtime bug trap |
| `n.div(0)` / integer `% 0` | `NaN` | Runtime bug trap |
| `repeat(2.9)` or `padStart(-1)` | Silently truncates or clamps | Runtime bug trap (`invalid-count`) |
| `(-0).toString()`, `` `${-0}` `` | `"0"` | `"-0"` |
| `1e21.toFixed(2)` | `"1e+21"` | Fixed decimal digits |
| `text.replace(a, b)` with `$&` | Pattern expansion | Inserted literally |
| `console.log(text, n)` with `%d` | Format interpolation | Printed literally |
| `null` in defaults, spreads, `?.` | Distinct from `undefined` | Single absent value (`null`) |
| Losers of `Promise.race` / failed `Promise.all` | Keep running in background | Cancelled and disposed automatically |
| `[Symbol.dispose]` on a `const` object | Requires `using` | Runs automatically at scope exit |
| Concurrent task execution order | Single-threaded event loop | Multi-core parallel scheduler |

Ready to write your first native Jolt program? Start with [Tutorial 1: Your First Program](../tutorials/01-first-program.md), or browse the [Standard Library Reference](../reference/std/README.md) and [CLI and Manifest Reference](../reference/cli-and-manifest.md).
