# Types & Collections

Jolt is statically typed with inline memory layouts by default and no garbage collector. This page specifies every built-in primitive, composite type, collection, class, interface, and generic rule.

## Primitive types

| Type | Size | Description |
| --- | --- | --- |
| `boolean` | 1 byte | `true` or `false` |
| `number` | 8 bytes | 64-bit IEEE-754 float (alias for `f64`) |
| `f32`, `f64` | 4, 8 bytes | 32-bit and 64-bit IEEE-754 floating-point numbers |
| `i8`, `i16`, `i32`, `i64`, `i128` | 1, 2, 4, 8, 16 bytes | Signed two's-complement integers |
| `u8`, `u16`, `u32`, `u64`, `u128` | 1, 2, 4, 8, 16 bytes | Unsigned integers |
| `isize` | Pointer width (8 bytes on 64-bit) | Signed pointer-sized integer; used for lengths and indices |
| `usize` | Pointer width (8 bytes on 64-bit) | Unsigned pointer-sized integer; used for byte sizes and addresses |
| `string` | 3 words (24 bytes on 64-bit) | Immutable valid UTF-8 text (pointer, byte length, atomic refcounted buffer handle) |
| `null` | 0 bytes (tag in `T?`) | Single absent value used with optional types |
| `void` | 0 bytes | Return type of functions producing no value |
| `never` | 0 bytes | Bottom type for diverging expressions (`panic`, `Os.exit`) |

For arbitrary-precision integers beyond 128 bits, use `BigInt` from [`std/math`](std/math.md).

## Numeric conversions and methods

### Widening and `as` casts

- Any integer widens implicitly to `number` (`f64`).
- `f32` widens implicitly to `number` (`f64`).
- Smaller integers widen implicitly to wider integers of the same signedness (`u8` to `u32`, `i16` to `i64`).
- `isize` and `i64` are distinct types (as are `usize` and `u64`); convert with `as`.
- Signed/unsigned conversions, narrowing casts, and float-to-integer casts require explicit `as`.
- `as` applies only to numeric types. Float-to-integer and narrowing integer casts verify at run time that the value is a whole number within the target range, trapping otherwise.

```ts
const byte: u8 = 200;
const wide: u32 = byte;
const ratio: number = wide * 0.5;
const whole: i32 = Math.floor(ratio) as i32;
```

### Parsing, formatting, `Number`, and `Math`

- Every numeric type has `T.parse(text: string): T?` (strict: rejects leading/trailing whitespace or trailing characters). Integer types also accept an optional radix from `2` to `36` (`u8.parse("ff", 16)` returns `255`); an out-of-range radix traps with `invalid-base`.
- Formatting methods: `n.toString(radix?)` (bases 2 to 36) and `n.toFixed(digits)` (0 to 100 digits, halves away from zero, no scientific notation).
- Built-in `Number` constants and checks: `NaN`, `POSITIVE_INFINITY`, `NEGATIVE_INFINITY`, `MAX_SAFE_INTEGER`, `MIN_SAFE_INTEGER`, `EPSILON`, `MAX_VALUE`, `MIN_VALUE`, `isNaN(n)`, `isFinite(n)`, `isInteger(n)`.
- Built-in `Math` (deterministic, no import needed): constants `PI`, `E`, `LN2`, `LN10`, `LOG2E`, `LOG10E`, `SQRT2`, `SQRT1_2`, and functions `floor`, `ceil`, `round` (halves toward `+Infinity`), `trunc`, `abs`, `sign`, `sqrt`, `cbrt`, `pow`, `exp`, `log`, `log2`, `log10`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `hypot`, `min`, `max`. For extra `Float`/`Int` helpers, `BigInt`, and overflow-mode integer arithmetic, see [`std/math`](std/math.md).

## Strings (`string`) and `StringPos`

Strings are immutable, valid UTF-8, and copied cheaply by incrementing an atomic reference count (literals have zero reference-count overhead).

Because UTF-8 characters occupy 1 to 4 bytes, integer indexing (`s[0]`, `s.length`, `s.slice(0, 3)`) is a compile error. Character positions use the opaque `StringPos` type.

### Properties and methods

| Member | Type / Signature | Behavior |
| --- | --- | --- |
| `byteLength` | `isize` | Length in UTF-8 bytes |
| `start`, `end` | `StringPos` | Start and end cursor positions |
| `next(pos)`, `prev(pos)` | `(StringPos) => StringPos` | Advance or retreat by one Unicode scalar value, clamping at bounds |
| `indexOf(sub, from?)` | `(string, StringPos?) => StringPos?` | First occurrence position, or `null` |
| `lastIndexOf(sub)` | `(string) => StringPos?` | Last occurrence position, or `null` |
| `slice(from, to?)` | `(StringPos, StringPos?) => string` | Zero-copy substring over `[from, to)` (or to `end`) |
| `charAt(pos)` | `(StringPos) => string` | Single Unicode character at `pos` (zero-copy) |
| `first(n)`, `last(n)` | `(isize) => string` | First or last `n` Unicode characters (zero-copy; traps on negative count) |
| `clone()` | `() => string` | Detaches a substring into its own tightly sized buffer (no-op if already tight) |
| `includes(sub)` | `(string) => boolean` | Substring test |
| `startsWith(prefix)` | `(string) => boolean` | Prefix test |
| `endsWith(suffix)` | `(string) => boolean` | Suffix test |
| `trim()`, `trimStart()`, `trimEnd()` | `() => string` | Zero-copy whitespace trimming |
| `toUpperCase()`, `toLowerCase()` | `() => string` | Case conversion |
| `repeat(n)` | `(isize) => string` | Repeat `n` times (traps on negative count) |
| `padStart(n, fill?)`, `padEnd(n, fill?)` | `(isize, string?) => string` | Pad to `n` Unicode characters |
| `replace(from, to)`, `replaceAll(from, to)` | `(string, string) => string` | Literal replacement (`$&`, `$$`, `` $` ``, `$'` rejected at compile time) |
| `split(sep)` | `(string) => string[]` | Split into zero-copy substrings (`split("")` splits Unicode characters) |

`for (const ch of s)` and `[...s]` iterate Unicode scalar values. Using a `StringPos` on a string where it is not a valid UTF-8 boundary traps at run time.

## Bytes

`Bytes` is a built-in type alias for `u8[]`. It supports all `T[]` methods plus UTF-8 conversion via `Utf8` in [`std/io`](std/io.md) and zero-copy views (`bytes.slice(from, to)`, `bytes.view(from, to)`).

## Optional types (`T?`)

`T?` is shorthand for `T | null`.

- **Precedence:** `?` and `[]` apply left to right (`u64?[]` is an array of optional `u64`; `u64[]?` is an optional array). `?` binds tighter than `|` and `=>` (`A | B?` is `A | (B?)`; an optional function is `(() => void)?`).
- **Disallowed nesting:** `T??`, `Map<K, V?>`, and `Channel<T?>` are compile errors.
- **Defaults:** Omitted `T?` object fields and omitted trailing `T?` parameters become `null`. Spreading `{ ...defaults, ...override }` keeps `defaults.k` when `override.k` is `null`.
- **Representation:** Zero extra bytes for `string`, `T[]`, handles, and heap boxes; 1-byte tag for numbers and inline objects.
- **Narrowing:** Must be narrowed before accessing inner members via `!== null`, `if (x)`, `switch` with `case null:`, `?.`, `??`, `??=`, `!`, or `try` (inside an optional-returning function).
- **Formatting:** `console.log` prints `null`, while `+` and `${...}` reject `T?` (write `x ?? "fallback"`).

## Union types and narrowing

A union `A | B` stores one value inline as a compact discriminant tag plus space for the largest variant.

| Union form | Narrowing mechanism | Notes |
| --- | --- | --- |
| Primitive / mixed (`string \| number`, `Point \| string`) | `typeof x === "string" \| "number" \| "boolean" \| "object"` | At most one numeric type per union; `typeof` returns an exact string literal union |
| Discriminated object union | `switch (x.kind)` or `if (x.ok)` | Every variant must share a literal-typed discriminant field (`string` literal, `true`/`false`, or integer literal `0..4294967295`); discriminant fields are read-only |
| Class union (`ParseError \| IoError`) | `x instanceof ParseError` | No discriminant field required |
| String literal union (`"asc" \| "desc"`) | `switch (x)` or `===` | Stored as compact integer index; widens to `string`; exhaustive `switch` checked |

Narrowing holds until the variable or its container is potentially mutated. Narrowing applies to variables and plain fields, not getters or method calls.

## Enums

```ts
enum Priority {
  Low,
  Medium,
  High,
}

enum Status: u16 {
  Ok = 200,
  NotFound = 404,
}

enum Direction {
  North = "north",
  South = "south",
}
```

- Nominal types: an enum accepts only its own members (`status === 200` is a compile error; write `status === Status.Ok`).
- Numeric enums start at `0` and increment by `1` unless explicitly assigned (stored as `number` when no backing type is given). String enums require a string value on every member. Mixing numbers and strings is not allowed.
- Optional backing integer type (`: i8` through `: i128`, `: u8` through `: u128`, `: isize`, `: usize`) controls exact storage width and arithmetic type.
- `switch` over an enum is checked for exhaustiveness.
- Enums widen to their underlying numeric or string value in arithmetic, string concatenation, and `console.log`.

## Arrays, views, and collections

### Fixed-size arrays (`Array<T, N>`)

Inline, stack- or struct-embedded array of exactly `N` elements with zero heap allocation.

- Creation: literal `[1, 2, 3]` with target type `Array<i32, 3>`, or `Array.fill(value)` / `Array.fill<T, N>(value)`.
- Members: `.length` (`isize`), `a[i]` (bounds-checked), `for...of`, `.view(from?, to?)`, `.slice(from?, to?)`, `.pointer()`, `.clone()`.
- Coerces automatically to `View<T>` at call sites.
- Works in freestanding (`"runtime": "none"`) builds.

### Growable arrays (`T[]`)

Heap-allocated, dynamically resizable contiguous array. Lengths and indices use `isize` (indexing also accepts whole-number `number`, trapping if fractional or out of range).

- **Construction:** `[a, b, c]`, typed empty `const xs: T[] = []`, `new Array<T>(n).fill(value)` (bare `new Array(n)` without `.fill(...)` is a compile error), `Array.from({ length: n }, (_, i) => expr)`, `Array.from(src, fn)`.
- **Mutation:** `push(v)`, `pop(): T?`, `unshift(v)`, `shift(): T?`, `a[i] = v`, `swap(i, j)`, `pair(i, j, fn)`, `drain(): T[]` (empties array and returns owned elements), `sort(cmp?)` (stable; returns `void` on named variable, `T[]` on temporary), `reverse()`.
- **Access and search:** `length: isize`, `a[i]: T`, `at(i): T?` (negative indices count from end), `includes(v): boolean` (matches `NaN`), `indexOf(v): isize?`, `lastIndexOf(v): isize?`, `find(fn): T?`, `findIndex(fn): isize?`, `some(fn): boolean`, `every(fn): boolean`.
- **Views and transforms:** `slice(from?, to?): View<T>`, `view(from?, to?): View<T>`, `filter(fn)` (lazy non-allocating view), `map(fn): U[]`, `reduce(fn, init)`, `forEach(fn)`, `join(sep?): string`, `concat(other): T[]`, `clone(): T[]`, `pointer(): Pointer<T>`.

### Views (`View<T>` and `mut View<T>`)

A non-owning `(pointer, length)` slice into a `T[]` or `Array<T, N>` with zero allocation and zero copying.

- Created via `arr.slice(from?, to?)`, `arr.view(from?, to?)`, or automatic coercion of `T[]` / `Array<T, N>` at call sites.
- Prefix with `mut` (`const part = mut arr.slice(1, 4)`, `function fill(mut v: View<u8>)`) for an exclusive mutable view supporting `v[i] = x`, `reverse()`, and `sort(cmp?)` without changing length.
- Cannot be stored in struct fields, collections, `let` bindings, or unawaited tasks, and cannot instantiate a generic type parameter `T`. Call `.clone()` to materialize an owned `T[]`.
- `arr.filter(pred)` returns a lazy view consumed by `for...of`, `forEach`, `map`, `find`, `some`, `every`, `reduce`, `count()`, or `clone()`; it cannot be indexed or chained with another `.filter()`.

### `MultiArray<T>` (`std/collections`)

Structure-of-Arrays (SoA) container storing each field of a plain object type `T` in its own contiguous column buffer for cache-friendly iteration. Import from [`std/collections`](std/collections.md).

### `Map<K, V>` and `Set<T>`

Built-in, insertion-ordered hash collections. Keys must satisfy `Hashable` and are hashed and compared by deep value contents (`===`, with `NaN` matching `NaN`).

| Type | Members |
| --- | --- |
| `Map<K, V>` | `new Map<K, V>()`, `size: isize`, `has(k)`, `get(k): V?`, `set(k, v)`, `delete(k): boolean`, `clear()`, `getOrInsert(k, init): V`, `forEach(fn)`, `keys()` (view), `values()` (view), `for (const [k, v] of map)` |
| `Set<T>` | `new Set<T>()`, `size: isize`, `has(v)`, `add(v)`, `delete(v): boolean`, `clear()`, `forEach(fn)`, `values()` (view), `for (const v of set)` |

Stored keys cannot be mutated in place (`key-changed` compile error). `Map<K, V?>` is disallowed.

### Tuples

Fixed-length heterogeneous product types written `[A, B, ...]`:

- Stored inline; indexed by constant slots `pair[0]`, `pair[1]` or destructured via `const [a, b] = pair`.
- Disjoint tuple slots may be borrowed and mutated independently.

## Objects, interfaces, and classes

### Plain objects (`type` and `interface`)

```ts
type Point = { x: number; y: number };

interface User {
  readonly id: u64;
  name: string;
  nickname: string?;
}
```

- Stored inline with zero heap header.
- Structurally typed: two plain object types with identical field names, types, and `readonly` modifiers are the same type regardless of alias name or field order (unless annotated with a layout attribute; see [Attributes & Modifiers](attributes.md)).
- Every non-optional field is required on construction; `T?` fields default to `null`.
- A function parameter with a smaller plain object shape accepts any object or class having at least those public fields with exact field types, specialized statically at zero runtime cost.
- Optional self-referential fields (`next: Node?`) are heap-boxed automatically (promoted to stack when non-escaping, reused in place on unique overwrite). Direct non-optional self-containment (`type Bad = { next: Bad }`) is a compile error.
- Spread `{ ...a, x: 2 }` and rest destructuring `const { id, ...rest } = u` copy `Copy` fields and move owned fields.

### Interfaces with methods

```ts
interface Reader {
  read(mut this, mut buf: View<u8>): Result<isize, Error>;
}
```

- Satisfied structurally by any class with matching public fields and methods (`implements` is optional and checked at compile time). Interfaces may extend other interfaces (`interface ReadCloser extends Reader`).
- Passing a concrete class to a function taking an interface parameter specializes statically with zero allocation.
- Storing heterogeneous classes in a variable, field, array, optional, or return value creates a `{ data, vtable }` fat pointer (stack-promoted when non-escaping, deterministically freed when heap-boxed).
- Interface method receivers default to read-only `this`; write `mut this` or `own this` to allow mutation or consumption.

### Classes

```ts
class Counter {
  private count: i64 = 0;

  constructor(public readonly label: string) {}

  get value(): i64 {
    return this.count;
  }

  increment(): void {
    this.count += 1;
  }
}
```

- Nominal value types stored inline (no hidden heap allocation on `new`).
- No class inheritance (`extends` between classes is not supported); use interfaces and composition.
- Supports `public` (default), `private`, `readonly`, `static` (compile-time constant fields, normal static methods), `get` / `set` accessors, and constructor parameter properties (`constructor(public x: number)`).
- Definite field initialization: constructors must assign all non-defaulted, non-optional fields before reading or passing `this`.

### Deterministic cleanup (`[Symbol.dispose]`)

A class owning a resource defines `[Symbol.dispose](): void` for automatic deterministic cleanup on scope exit:

```ts
class Guard {
  constructor(public label: string) {}

  [Symbol.dispose](): void {
    console.log(`closing ${this.label}`);
  }
}
```

- Runs automatically at block exit (in reverse declaration order), on early returns (`return`, `break`, `continue`, `try`), on reassignment, and at statement end for temporaries.
- Does not run on `panic` or `Os.exit`.
- Cannot be called directly (`cleanup-called` error); cannot take parameters or return a value; cannot move `this` or fields out of `this`.
- Disposable classes do not receive an automatic `.clone()`, cannot be spread, and cannot be marked `@linear`.

## Value equality (`===` and `!==`)

- Compares primitives, objects, classes, arrays, views, tuples, enums, `Result`, and `T?` recursively by contents.
- `Shared<T>` handles compare equal by shared cell identity.
- Functions and `Promise<T>` cannot be compared with `===`.
- Contextually types empty array literals (`xs === []`) and object literals (`p === { x: 1, y: 2 }`).

## Generics and constraints

```ts
function contains<T extends Equatable>(items: View<T>, target: T): boolean {
  for (const item of items) {
    if (item === target) {
      return true;
    }
  }
  return false;
}
```

- Monomorphized per concrete type argument with exact inline layouts and per-instantiation ownership mode inference.
- Unconstrained `T` is treated as owned (moved or borrowed, never implicitly copied).
- Supports default type arguments and built-in utility types: `Partial<T>`, `Pick<T, K>`, `Omit<T, K>`, `Readonly<T>`.

### Built-in constraint interfaces

| Interface | Capability | Implemented by |
| --- | --- | --- |
| `Copy` | Implicitly copied on assignment | Numbers, `boolean`, `string`, `null`, `Shared<T>`, `Weak<T>`, `Channel<T>`, `Handle<T>`, `StringPos`, `Pointer<T>` |
| `Clone` | `.clone()` | Any type whose fields implement `Clone`, except disposable classes |
| `Equatable` | `===`, `!==` | Any type whose fields implement `Equatable` |
| `Comparable` | `<`, `>`, `<=`, `>=`, `===` | Numbers, `string`, and implementing classes |
| `Hashable` | `Map` / `Set` keys, `===` | Any type whose fields implement `Hashable` |
| `Disposable` | Scope-exit cleanup | Classes defining `[Symbol.dispose]()` |
| `Error` | `{ readonly message: string }` | All stdlib error classes and custom error classes with `message: string` |
