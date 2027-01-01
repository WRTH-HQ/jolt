# Syntax & Operators

This page specifies Jolt's lexical structure, declarations, functions, closures, expressions, operator precedence, control-flow statements, and module syntax.

## Lexical structure

### Comments

| Syntax | Kind |
| --- | --- |
| `// ...` | Single-line comment (to end of line) |
| `/* ... */` | Block comment |
| `/// ...` | Single-line documentation comment (parsed by `jolt doc` and `jolt test --doc`) |
| `/** ... */` | Block documentation comment (parsed by `jolt doc`) |

### Identifiers and namespaces

- Identifiers start with a Unicode letter, `_`, or `$`, followed by letters, digits, `_`, or `$`.
- Single underscore `_` is a discard binding: it cannot be read and may be repeated in the same scope, parameter list, or destructuring pattern.
- Types and values occupy separate namespaces, so a type alias, interface, class, or enum may share a name with a variable or function.
- Built-in primitive type names (`number`, `string`, `boolean`, `void`, `never`, `f32`, `f64`, `i8`, `i16`, `i32`, `i64`, `i128`, `u8`, `u16`, `u32`, `u64`, `u128`, `isize`, `usize`) are reserved and cannot be used as names for `type`, `interface`, `class`, or `enum`.

### Reserved keywords

```text
await       break       case        catch       class       const
continue    default     do          else        enum        export
extends     false       for         function    if          import
instanceof  let         new         null        return      switch
this        true        try         typeof      unsafe      while
```

Contextual keywords (valid as ordinary identifiers outside their syntactic position): `as`, `async`, `declare`, `from`, `get`, `implements`, `interface`, `mut`, `namespace`, `of`, `own`, `private`, `public`, `readonly`, `ref`, `set`, `static`, `type`, `with`.

### Literals

| Kind | Examples | Notes |
| --- | --- | --- |
| Integer | `0`, `42`, `1_000_000`, `0xff`, `0b1010`, `0o755` | Underscore separators allowed; adopts expected numeric type or defaults to `number` |
| Float | `3.14`, `1e6`, `2.5e-3` | Typed as `number` (`f64`), or `f32` when expected |
| Boolean | `true`, `false` | Type `boolean` |
| Null | `null` | Single absent value; used with optional types (`T?`) |
| String | `"hello"`, `'world'` | Escapes: `\n`, `\t`, `\r`, `\0`, `\\`, `\"`, `\'`, `\xHH`, `\uHHHH`, `\u{H...}`, surrogate pairs |
| Template | `` `sum: ${a + b}` `` | Interpolates `string`, numeric types, and `boolean`; normalizes line breaks to `\n` |

## Scoping and variables

Jolt uses lexical block scoping (`{ ... }`).

- **Declaration order:** `const` and `let` bindings must be declared before they are read. Top-level and block-local `function` and type declarations are visible throughout their enclosing scope (supporting mutual recursion).
- **Shadowing:** Redeclaring the same name in the same block (including shadowing a parameter in a function's top block) is a compile error. Inner blocks may shadow outer names.
- **`const`:** Requires an initializer and cannot be reassigned. For local objects and arrays, fields and elements remain mutable unless marked `readonly`.
- **Module-level `const`:** Deeply read-only and compile-time evaluated (may call pure functions). There is no module-level `let`.
- **`let`:** May be reassigned. May omit an initializer if given an explicit type annotation; the compiler enforces definite initialization on all control-flow paths before any read.
- **Assignment targets:** Variables, object fields, and array elements only. Function parameters holding owned or borrowed objects cannot be reassigned unless marked `own`.

```ts
function classify(count: number): string {
  let label: string;
  if (count > 1) {
    label = "many";
  } else {
    label = "one";
  }
  return label;
}
```

## Functions and closures

### Function declarations

```ts
function span(from: number, to: number = from + 1, unit = "px"): string {
  return `${to - from}${unit}`;
}
```

- Every parameter requires either a type annotation or a literal default (`number`, `string`, `true`, `false`).
- Default expressions evaluate left to right on each call when the argument is omitted or `null`; earlier parameters are in scope. Inside the body, a defaulted parameter is non-null.
- Trailing `T?` parameters and defaulted parameters may be omitted by callers.
- Omitted return types are inferred from `return` statements (`void` if none). Recursive functions whose return value is used require an explicit return type.
- Calling a `void` function produces no value and cannot be assigned or passed as an argument; `return voidFn();` is allowed inside another `void` function.
- Every reachable path in a non-`void` function must return or diverge (`panic`, `Os.exit`).

### Arrow functions and closures

```ts
const double = (n: number): number => n * 2;
const add = (a: number, b: number): number => {
  return a + b;
};
```

- A closure used locally or passed as a callback borrows captured variables in place.
- A closure that is kept (returned, assigned to a `let`, stored in a field or collection, or passed to an unawaited task) takes ownership of captured variables (including mutable primitives).
- Each iteration of a `for` loop creates a fresh binding for closures captured inside the loop.
- Closure call modes (read, `mut`, `own`) are inferred from the body; see [Attributes & Modifiers](attributes.md).

## Expressions and operators

### Operator precedence

Listed from highest precedence (binds tightest) to lowest precedence:

| Level | Operators | Associativity | Description |
| --- | --- | --- | --- |
| 16 | `(...)`, literals, identifiers | N/A | Primary expressions |
| 15 | `a.b`, `a?.b`, `a[i]`, `a(...)`, `a!`, `new T(...)` | Left to right | Member access, optional chaining, indexing, call, non-null assertion, construction |
| 14 | `x++`, `x--` | N/A | Postfix increment and decrement |
| 13 | `!x`, `~x`, `-x`, `+x`, `++x`, `--x`, `typeof x`, `await x`, `try x`, `unsafe x`, `mut x` | Right to left | Prefix unary, type inspection, async await, error propagation, unsafe, mutable view |
| 12 | `**` | Right to left | Exponentiation |
| 11 | `*`, `/`, `%` | Left to right | Multiply, floating-point divide, remainder |
| 10 | `+`, `-` | Left to right | Add / string concatenation, subtract |
| 9 | `<<`, `>>`, `>>>` | Left to right | Bitwise shifts |
| 8 | `<`, `>`, `<=`, `>=`, `instanceof`, `as` | Left to right | Relational comparison, class check, numeric cast |
| 7 | `===`, `!==` | Left to right | Deep value equality and inequality |
| 6 | `&` | Left to right | Bitwise AND |
| 5 | `^` | Left to right | Bitwise XOR |
| 4 | `\|` | Left to right | Bitwise OR |
| 3 | `&&` | Left to right | Logical AND (short-circuiting) |
| 2 | `\|\|` | Left to right | Logical OR (short-circuiting) |
| 1 | `??` | Left to right | Null coalescing (short-circuiting) |
| 0 | `cond ? a : b`, `expr catch ...` | Right to left | Ternary conditional, error handling |
| -1 | `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `**=`, `&=`, `\|=`, `^=`, `<<=`, `>>=`, `>>>=`, `&&=`, `\|\|=`, `??=` | Right to left | Assignment and compound assignment |

Note on `as` with ternary `? :`: `x as T ? a : b` parses as `(x as T) ? a : b`. Wrap optional target types in parentheses: `x as (T?)`.

### Arithmetic, integer division, and bitwise rules

| Operator / Method | Operands | Result and behavior |
| --- | --- | --- |
| `+`, `-`, `*`, `**` | Two numbers (or same sized integer) | Float arithmetic or sized integer arithmetic; integer overflow traps in debug/test builds |
| `/` | Two numbers or integers | Always floating-point `number` (or `f32` if both are `f32`); never traps (`Infinity`, `-Infinity`, `NaN`) |
| `a.div(b)` | Two whole-number integers | Truncating integer division toward zero; traps on zero divisor or signed `MIN / -1` overflow |
| `%` | Two numbers or integers | Remainder with sign of left operand; integer `%` traps on zero divisor |
| `safe.div` / `safe.rem` | Two sized integers (`std/math`) | Returns `T?` (`null` on zero divisor or signed overflow) |
| `+` (strings) | `string` with `string`, number, or `boolean` | Concatenation; converts numeric or boolean operand to text left to right |
| `&`, `\|`, `^`, `~` | Sized integers only (`i8`..`i128`, `u8`..`u128`, `isize`, `usize`) | Compile error on `number` (`f64`) |
| `<<`, `>>`, `>>>` | Sized integers only | `>>` sign-extends signed, zero-fills unsigned; `>>>` is unsigned only; shift count `>=` bit width traps |

Calling `a /= b` on an integer is a compile error because `/` produces `number`. Write `a = a.div(b)`. For explicit wrapping or saturating arithmetic, see [`std/math`](std/math.md).

### Equality, conditions, and optional operators

- **Value equality only:** `===` and `!==` compare values by contents at every depth. `==` and `!=` do not exist and are rejected at parse time.
- **No implicit boolean coercion:** Conditions in `if`, `while`, `do...while`, `for`, `? :`, `&&`, `||`, and `!` must be `boolean` or an optional object, array, or class value (testing `!== null`). Numbers and strings are rejected as conditions.
- **Optional chaining (`?.`):** Evaluates to `null` if the receiver is `null`, otherwise accesses the property or method.
- **Null coalescing (`??`, `??=`):** `a ?? b` returns `a` if non-null, otherwise evaluates `b`. `x ??= b` assigns `b` only if `x` is `null` and narrows `x` afterward.
- **Non-null assertion (`!`):** Unwraps `T?` to `T`, trapping if `null`.
- Using `?.`, `??`, `??=`, `!`, or `=== null` on a non-optional value is a compile error.

## Control flow

### `if` / `else if` / `else`

```ts
function sign(n: number): i32 {
  if (n > 0) {
    return 1;
  } else if (n < 0) {
    return -1;
  } else {
    return 0;
  }
}
```

### `switch`

- Compares the switched expression against `case` expressions using `===`.
- Each `case` clause has its own lexical block scope.
- Execution falls through consecutive `case` clauses until `break`, `return`, or the end of the `switch`. `continue` targets an enclosing loop.
- Duplicate `case` literals, mismatched types, and multiple `default` clauses are compile errors.
- Exhaustiveness is checked for `boolean`, string literal unions, discriminated object unions, and `enum` types. When every branch of an exhaustive `switch` returns, no trailing `return` is required.

```ts
function label(code: i32): string {
  switch (code) {
    case 200:
      return "ok";
    case 301:
    case 302:
      return "redirect";
    default:
      return "error";
  }
}
```

### Loops

| Statement | Behavior |
| --- | --- |
| `while (cond) { ... }` | Tests `cond` before each iteration |
| `do { ... } while (cond);` | Runs body once, then tests `cond` (counts as definitely initializing variables assigned in body) |
| `for (init; cond; step) { ... }` | Runs `init` once, checks `cond` before each turn, runs `step` after each turn |
| `for (const x of iter) { ... }` | Iterates elements of `T[]`, `Array<T, N>`, `View<T>`, `Set<T>`, `Map<K, V>` (`const [k, v]`), or Unicode scalar values of `string` |
| `for await (const x of stream) { ... }` | Asynchronously receives values from a `Channel<T>` or async stream until closed |

- `break` exits the innermost loop or `switch`.
- `continue` advances the innermost loop to its next iteration.
- Labeled `break` and `continue` are not supported.

## Modules

Each `.jt` file is a module. Top-level statements are restricted to declarations (`import`, `export`, `const`, `function`, `class`, `interface`, `type`, `enum`, `namespace`, `declare function`, and `test`/`describe`/`bench` calls in `*.test.jt` files). Circular imports are rejected (`import-cycle`).

### `import` and `export`

```ts
import { Fs } from "std/fs";
import { parse as parseConfig, Config } from "./config";
import schemaText from "./schema.sql" with { type: "text" };
import iconBytes from "./icon.png" with { type: "bytes" };

export const DEFAULT_PORT: u16 = 8080;
export type ServerConfig = { port: u16 };
export function start(cfg: ServerConfig): void {
  console.log(cfg.port);
}
```

| Import path form | Resolution |
| --- | --- |
| `"./file"` or `"../file"` | Relative file within the same package (`.jt` suffix optional) |
| `"std/<module>"` | Built-in standard library module (see [Standard Library](std/README.md)) |
| `"<package>"` | Dependency declared in `jolt.json` |
| `import x from "./file" with { type: "text" }` | Compile-time embedded UTF-8 `string` asset inside the importing package |
| `import x from "./file" with { type: "bytes" }` | Compile-time embedded `Bytes` (`u8[]`) asset inside the importing package |

- Only declarations prefixed with `export` (or listed in `export { ... }`) are visible to importing modules.
- Re-exports use `export { a, b as c } from "./mod";`.
- Conditional imports and exports use `@target(...)`; see [Attributes & Modifiers](attributes.md).

### Namespaces

A `namespace` groups related functions, classes, interfaces, type aliases, enums, compile-time constants, and nested namespaces under a single dotted name with zero runtime overhead:

```ts
export namespace Tls {
  const DEFAULT_PORT: u16 = 443; // private to Tls

  export interface ConnectOptions {
    host: string;
    port: u16?;
  }

  export class Stream {
    host: string;
    port: u16;
    constructor(host: string, port: u16) {
      this.host = host;
      this.port = port;
    }
  }

  export function connect(opts: ConnectOptions): Stream {
    return new Stream(opts.host, opts.port ?? DEFAULT_PORT);
  }
}

// Nested shorthand: equivalent to `export namespace Net { export namespace Quic { ... } }`
export namespace Net.Quic {
  export const VERSION: i32 = 1;
}
```

Callers import the namespace with a regular named import and access both values and types through it:

```ts
import { Tls } from "./tls";

const opts: Tls.ConnectOptions = { host: "example.com", port: null };
const stream: Tls.Stream = Tls.connect(opts);
```

- Namespaces may only be declared at module top level or inside another namespace (not inside function blocks).
- Only members marked `export` are visible via `Name.Member`; unexported declarations stay private to the namespace body.
- Module-level rules apply inside a namespace: `const` is compile-time evaluated, `let` is disallowed, and `import` / `export { ... }` belong at module top level.
- Namespaces are compile-time groupings only: they cannot be used directly as runtime values, called as functions, or used directly as types.

### Program entry point

Executable programs start in `main`, declared in the entry module:

- Signature: `function main(): void`, `function main(): Result<void, E>`, `async function main(): Promise<void>`, or `async function main(): Promise<Result<void, E>>`.
- `main` takes no parameters; read command-line arguments via `Os.args()` in [`std/os`](std/os.md).
- Returning `Err(e)` from `main` prints the error to stderr and exits with status `1`.
