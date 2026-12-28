# Types in Jolt

Jolt is statically typed. The compiler knows the exact type of every expression at compile time, which lets it compute inline memory layouts, check exhaustiveness, and verify memory safety before generating native machine code.

## Primitive types

| Type | Description |
| --- | --- |
| `string` | Immutable valid UTF-8 text |
| `number` | 64-bit IEEE-754 float (alias for `f64`) |
| `boolean` | `true` or `false` |
| `i8` `i16` `i32` `i64` `i128` | Signed two's-complement integers |
| `u8` `u16` `u32` `u64` `u128` | Unsigned integers |
| `f32` `f64` | 32-bit and 64-bit IEEE-754 floats |
| `isize` | 64-bit signed pointer-sized integer, used for lengths and indices |
| `usize` | 64-bit unsigned pointer-sized integer, used for byte sizes and addresses |
| `null` | The single absent value, used with optional types (`T?`) |
| `void` | Return type of a function that produces no value |
| `never` | Type of an expression that never finishes (such as `panic` or `Os.exit`) |

```ts
const name: string = "ada";
const price: number = 9.99;
const count: i32 = 42;
const big: u64 = 18_000_000_000;
const huge: u128 = 340_282_366_920_938_463_463_374_607_431_768_211_455;
```

For arbitrary-precision integers beyond 128 bits, use `BigInt` from [`std/math`](../std/math.md#arbitrary-precision-integers-bigint).

## Numbers

Jolt separates floating-point numbers from fixed-width integers so everyday math stays convenient while systems code can control exact widths and memory sizes.

### Floating-point vs integer arithmetic

`number` and `f64` are the same type. Floating-point division (`/`) always produces a `number` (or `f32` when both operands are `f32`) and never traps: dividing by zero evaluates to `Infinity`, `-Infinity`, or `NaN`.

Whole-number division uses the `.div` method on integers. Both `.div` (which truncates toward zero) and `%` (which keeps the sign of the left operand) stop the program if the divisor is zero:

```ts
const ratio = done.length / all.length;
const mid = (lo + hi).div(2);
const rest = count % 10;
```

Calling `.div` on a `number` is a compile error, and `count /= 2` on an integer is a compile error because `/` returns a `number`; write `count = count.div(2)`.

On `f32`, all arithmetic operators (`+`, `-`, `*`, `/`, `%`, `**`) produce an `f32`. Mixing `f32` with `number` widens `f32` to `number` losslessly, while narrowing `number` to `f32` requires `as f32`:

```ts
const gain: f32 = 0.1;
const louder = gain * 2;
const exact: number = gain;
const back = (exact * 3) as f32;
```

### Signed lengths and overflow

Collection lengths (`items.length`) have type `isize` rather than `usize`. This avoids unsigned underflow in expressions like `items.length - 1` or `a.length - b.length`, while negative indices still trap as out of range.

In debug and test builds, integer `+`, `-`, `*`, `++`, `--`, `**`, and `.div` stop the program on overflow. Release builds (`--release`) omit `+`, `-`, `*`, `++`, and `--` overflow traps. Unary `-` on an unsigned integer is a compile error, and a negative exponent in integer `**` stops the program. For explicit wrapping, saturating, or checked overflow in all build modes, import `wrap`, `clamp`, or `safe` from `std/math`; see [Integer arithmetic](low-level.md#integer-arithmetic).

### Widening, casts (`as`), and literals

An integer widens to `number` automatically (exact up to 2^53), and a smaller integer widens automatically to a larger integer of the same signedness (`u8` to `u32`, `i16` to `i64`). `isize` and `i64` are distinct types (as are `usize` and `u64`) and convert with `as`.

Converting between signed and unsigned types, narrowing to a smaller width, or converting a float to an integer requires an explicit `as` cast. `as` converts between numeric types only and checks at run time that a float-to-integer or narrowing integer conversion is a whole number within the target range; round floats first when needed (`Math.floor(x) as i32`).

```ts
const small: u8 = 200;
const count: i32 = 7;
const wide: u32 = small;
const ratio = count * 0.5;
const sum = small + count;        // error: a u8 and an i32. Write `small as i32 + count`
```

In expressions, `x as T ? a : b` parses as `(x as T) ? a : b`, so wrap optional target types in parentheses (`x as (T?)`).

Whole-number literals (`5`, `1_000`, `0xff`, `-128`) adopt the expected numeric type and fail to compile if out of range (`const high: i8 = 128` is a compile error). Literals with a decimal point or exponent (`5.0`, `1e3`) are `number`, or `f32` when expected.

A local variable initialized with a whole-number literal and no type annotation takes the integer type of its first typed use (or `isize` if `.div` is called without a specific width, or `number` if unconstrained). A module-level constant never infers its type from uses: `const LIMIT = 10` is always `number`, so write `const LIMIT: u8 = 10` when you want a sized integer.

```ts
for (let i = 0; i < items.length; i++) {
  sum += items[i];
}
```

Array indexing (`items[n]`, `items.at(n)`, `items.slice(0, n)`) accepts `number` as well as integers, stopping at run time if a `number` index is not a whole number.

### Parsing, formatting, and `Math`

Every numeric type provides a strict `.parse(text)` method returning `T?` (`null` if parsing fails). The entire string must be a valid number with no surrounding spaces or trailing text (`text.trim()` first if whitespace is allowed). Integer types also accept an optional base from 2 to 36 (`u8.parse("ff", 16)` returns `255`); a base outside 2 to 36 stops with `invalid-base`.

```ts
const price = number.parse("19.9");
if (price === null) {
  console.log("not a price");
} else {
  console.log(price.toFixed(2));
  console.log(Math.round(price), Math.max(1, price, 7));
}
const port = u16.parse("8080") ?? 80;
const junk = i32.parse("42px");
```

`Number` provides `NaN`, `POSITIVE_INFINITY`, `NEGATIVE_INFINITY`, `MAX_SAFE_INTEGER`, `MIN_SAFE_INTEGER`, `EPSILON`, `MAX_VALUE`, `MIN_VALUE`, `isNaN(n)`, `isFinite(n)`, and `isInteger(n)`.

Numbers format to the shortest decimal string that reads back as the exact same float (using scientific notation at `1e+21` and above or below `1e-6`, with `-0` printed as `-0`). Use `n.toString(radix)` for bases 2 through 36, and `n.toFixed(digits)` (0 to 100 digits, rounding halves away from zero, never using scientific notation).

`Math` provides pure mathematical functions (`floor`, `ceil`, `round`, `trunc`, `abs`, `sign`, `sqrt`, `cbrt`, `pow`, `exp`, `log`, `log2`, `log10`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `hypot`, `min`, `max`) and constants (`PI`, `E`, and others). `Math.round` rounds halves toward positive infinity (`Math.round(-2.5)` is `-2`). Because `Math` is strictly deterministic, random numbers live in `std/random` (`Random.float`) and `std/crypto` (`Crypto.randomBytes`).

## Strings

A `string` is immutable, valid UTF-8 text. Assigning or passing a string copies its handle cheaply so the original variable remains usable:

```ts
const a = "hello";
const b = a;
console.log(a, b);
```

Internally, a string is three words: a start pointer, a byte length, and a reference to its backing buffer. Copying a string increments an atomic reference count (literals have no reference count and cost nothing to copy), and the buffer is freed when the last reference ends.

### Zero-copy slicing

`slice`, `trim`, `trimStart`, `trimEnd`, `first`, `last`, `charAt`, `split`, and `for...of` all return views into the existing buffer without copying bytes. Because a slice retains its parent buffer, call `.clone()` when keeping a small substring from a large document:

```ts
const text = try Fs.readText(path);
const title = text.slice(text.start, end);
const kept = title.clone();
```

Calling `.clone()` on a string that already owns its exact buffer copies nothing.

### UTF-8 characters and `StringPos`

A character in Jolt is one Unicode scalar value. Because UTF-8 characters occupy 1 to 4 bytes, Jolt does not allow integer indexing on strings (`s[1]` and `s.slice(0, 3)` are compile errors). Instead, string positions have a dedicated type, `StringPos`, returned by `start`, `end`, `next`, `prev`, `indexOf`, and `lastIndexOf`:

```ts
const s = "héllo";

const at = s.indexOf("l");
if (at !== null) {
  s.slice(s.start, at);
  s.slice(at);
  s.slice(s.next(at));
  s.charAt(at);
}

for (const ch of s) { ... }
[...s].length;
s.byteLength;

s.length;                         // error: use `byteLength`, or count characters
s[1];                             // error: strings are not indexed
s.slice(0, 3);                    // error: a position is not a number
s.first(3);
s.last(2);
```

- `s.start` and `s.end` mark the bounds of `s`. `s.next(pos)` and `s.prev(pos)` step by one Unicode character, clamping at the bounds. Positions compare with `<` and `===`.
- `indexOf(text)` and `lastIndexOf(text)` return `StringPos?` (`null` when not found). `indexOf(text, from)` starts searching at `from`.
- `slice(from, to)` returns characters in `[from, to)`, `slice(from)` runs to `end`, and `charAt(pos)` returns the single character at `pos`.
- Using a `StringPos` on a different string where it does not align with a UTF-8 character boundary stops the program.

### Literals, templates, and methods

String literals use `"` or `'` and support `\n`, `\t`, `\r`, `\0`, `\\`, `\"`, `\'`, `\xHH`, `\uHHHH`, `\u{H...}`, surrogate pairs (`\uD83D\uDE00`), and `\` before a newline. Template strings use backticks (`` `...` ``), interpolate strings, numbers, and booleans inside `${...}`, and normalize line breaks to `\n`.

`+` concatenates when either operand is a string, converting a `number` or `boolean` operand to text left to right (`"n: " + 1 + 2` is `"n: 12"`). `<`, `>`, `<=`, and `>=` compare strings by Unicode code point.

```ts
const count = 3;
console.log("count: " + count);
console.log(`twice: ${count * 2}`);
```

Built-in string methods include `includes`, `startsWith`, `endsWith`, `trim`, `trimStart`, `trimEnd`, `toUpperCase`, `toLowerCase`, `repeat`, `padStart`, `padEnd`, `replace`, `replaceAll`, `split`, `first(n)`, and `last(n)`. Methods that count (`padStart`, `padEnd`, `first`, `last`, `split("")`) count Unicode characters, and count arguments must be non-negative whole numbers (invalid values stop with `invalid-count`).

`replace` and `replaceAll` treat the replacement argument as literal text; passing `$&`, `$$`, `` $` ``, or `$'` is rejected at compile time to prevent accidental template expansion:

```ts
const line = "  name: Ada Lovelace  ";
const parts = line.trim().split(": ");
console.log(parts[1].toUpperCase());
console.log("7".padStart(3, "0"));
console.log("a-b-c".replaceAll("-", "+"));
console.log("a-b".replace("-", "$&"));                 // error: `$&` is put in as it is
```

## Optional: `T?`

`T?` is shorthand for `T | null`. `null` is Jolt's single absent value, and every variable must be initialized before it is read.

```ts
type User = {
  name: string;
  nickname: string?;
};

function find(id: u64): User? { ... }
function greet(name: string, title: string?): string { ... }

const ids: u64?[] = [1, null, 3];
const maybe: u64[]? = null;
```

### Syntax and defaults

`?` and `[]` apply left to right, and `?` binds tighter than `|` and `=>` (`A | B?` is `A | (B?)`; an optional function is `(() => void)?`). A tuple `[string, number?]` always has two slots, with the second nullable.

An optional field (`T?`) may be omitted from an object literal, and a trailing optional parameter may be omitted from a call; both become `null`. Because omitted and `null` are identical, spreading `{ ...defaults, ...user }` keeps `defaults.retries` when `user.retries` is `null`, and parameter defaults apply when an argument is omitted or `null`.

Nested optionals (`T??`) are compile errors, as is instantiating `Map<K, V?>` or `Channel<T?>`, so a stored value is never confused with a missing key or a closed channel.

### Narrowing and optional operators

A `T?` value must be narrowed before its inner value is used:

```ts
const user = find(42);

user.name;                        // error: `user` may be null
if (user !== null) user.name;
if (user) user.name;
user?.name;
user?.nickname ?? "anonymous";
user!.name;
```

- **Control-flow narrowing.** Checking `!== null`, `if (user)`, `case null:` in a `switch`, comparing with a non-null value (`count === 3`), or testing an assignment (`while ((line = next()) !== null)`) narrows the variable until it might be modified (see [rule 5](ownership.md#rule-5-while-a-borrow-is-in-use-its-source-is-protected)).
- **Optional chaining (`?.`).** `user?.address.city` evaluates to `null` when `user` is `null` and reads `.address.city` otherwise. Add `?.` at each nullable step (`user?.work?.city`). Use `value?.clone()` to clone an optional owned value into `T?`.
- **Nullish coalescing (`??` and `??=`).** `a ?? b` returns `a` if non-null or `b` otherwise. `x ??= value` assigns `value` only when `x` is `null` and narrows `x` afterward:

```ts
let name: string? = find(42)?.name;
name ??= "guest";
name.byteLength;
```

- **Non-null assertion (`!`).** `user!` unwraps a `T?` and stops the program if it is `null`.
- **Early return (`try`).** Inside a function returning `U?`, `try expr` unwraps `T?` or returns `null` early; see [Errors](errors.md).
- **No redundant checks.** Using `?.`, `!`, `??`, `??=`, or comparing with `null` on a non-optional value is a compile error.

### Representation and lookups

`T?` adds zero extra bytes on strings, arrays, heap-boxed values, and handles, and a one-byte tag on numbers and inline objects. `console.log` prints `null`, while `+` and `${...}` reject `T?` so `null` is never silently interpolated (write `name ?? "nobody"`). Write an explicit type when initializing a variable to `null` (`let best: Point? = null;`).

Standard lookups return `T?` whenever an item may be absent (searches like `indexOf` also return `isize?`, never `-1`):

| Expression | Result |
| --- | --- |
| `items[i]` | Element `T`; stops the program if out of range |
| `items.at(i)` | `T?` (`null` if out of range; negative indices count from the end) |
| `map.get(key)` | `V?` |
| `items.find(fn)` | `T?` |

## Conditions

A condition in `if`, `while`, `for`, `? :`, `&&`, `||`, or `!` must have type `boolean`, or be an optional object, array, or class value (testing `!== null`). Numbers and strings are never implicitly coerced to booleans:

```ts
if (user) { ... }
if (items.length > 0) { ... }

if (count) { ... }                // error: write `count !== 0`
if (name) { ... }                 // error: write `name !== ""`
if (maybeCount) { ... }
const label = name || "none";     // error: use `??` for optionals, or compare
```

## Union types

A union `A | B` holds one value from a fixed set of types, stored inline as a compact tag plus space for the largest member.

### Narrowing primitive and mixed unions

A value of any member type fits the union. Before narrowing, a union supports `===`, `!==`, and `console.log`. Use `typeof` to narrow between primitive types (`"number"`, `"boolean"`, `"string"`) and `"object"` (which also includes `null`). Because `typeof` returns `"number"` for every numeric type, a union may hold at most one numeric type.

```ts
function show(x: string | number): string {
  if (typeof x === "string") return x;
  return x.toFixed(2);
}

type Point = { x: number; y: number };

function showPoint(v: Point | string): string {
  if (typeof v === "object") {
    return v.x + "," + v.y;
  }
  return v;
}
```

The static type of `typeof x` is the exact [fixed string union](#a-fixed-set-of-strings) of results possible for `x`, so checking an impossible type string is a compile error.

### Discriminated object unions

When a union combines multiple plain object types, every variant must share a discriminant field whose type in each variant is a unique string literal, `true`/`false`, or whole-number literal (0 to 4294967295). Discriminant fields and fields with identical types in every variant can be read before narrowing, and discriminant fields are read-only so the tag can never get out of sync with the payload:

```ts
type Shape =
  | { kind: "circle"; radius: number }
  | { kind: "square"; side: number };

function area(s: Shape): number {
  switch (s.kind) {
    case "circle": return Math.PI * s.radius ** 2;
    case "square": return s.side ** 2;
  }
}
```

Boolean and numeric discriminants work the same way:

```ts
type Loaded =
  | { ok: true; text: string }
  | { ok: false; reason: string };

function showLoaded(result: Loaded): string {
  if (result.ok) {
    return result.text;
  }
  return result.reason;
}

type Reply =
  | { code: 200; body: string }
  | { code: 404 }
  | { code: 301; to: string };

function describeReply(reply: Reply): string {
  switch (reply.code) {
    case 200: return reply.body;
    case 301: return "moved to " + reply.to;
    case 404: return "not found";
  }
}
```

A `switch` over a discriminant must cover every variant (or include `default`). Class variants in a union do not need a discriminant field; narrow them with `e instanceof ParseError`.

### A fixed set of strings

A string literal can act as a type, and a union of string literals defines a closed set stored as a compact integer index:

```ts
type Order = "asc" | "desc";

function describe(order: Order): string {
  switch (order) {
    case "asc": return "smallest first";
    case "desc": return "largest first";
  }
}

describe("asc");
describe("up");                // error: expected an `Order`, found the string `"up"`
```

Only matching literals or subsets fit the type (`const order = "asc"` infers `string`; annotate `const order: Order = "asc"` to keep the literal union). Values of a string union can be passed anywhere a `string` is expected, support all string methods, and require exhaustive `switch` handling. Comparing against a string outside the set is a compile error.

String literals also combine with other types in unions:

```ts
type Size = "auto" | number;

function pixels(size: Size, whole: number): number {
  if (size === "auto") {
    return whole;
  }
  return size;
}
```

### Enums

An `enum` defines a nominal set of named numeric or string values:

```ts
enum Level {
  Low,
  Middle,
  High = 10,
  Top,
}

enum Side {
  Left = "left",
  Right = "right",
}

function showLevel(level: Level): string {
  switch (level) {
    case Level.Low:
      return "low";
    case Level.Middle:
      return "middle";
    case Level.High:
    case Level.Top:
      return "high";
  }
}
```

Numeric enum members start at `0` and increment by `1` unless assigned a value (`Level.Middle` is `1`, `Level.Top` is `11`). String enum members must each specify a string value. An enum cannot mix numbers and strings.

An enum type accepts only its own members (`level === 1` is a compile error; write `level === Level.Middle`), and `switch` checks exhaustiveness. When passed to numeric operations, string concatenation, or `console.log`, an enum converts to its underlying number or string value.

An integer enum may specify its exact storage width (`i8` to `i64`, `u8` to `u64`, `isize`, `usize`) after `:`:

```ts
enum Heat: i8 {
  Cold = -1,
  Mild,
  Warm = 5,
}

interface Reading {
  heat: Heat;
  at: number;
}
```

Every member must fit the backing integer type, values are stored at that width, and arithmetic uses that integer type.

## Arrays, `Map` and `Set`

### Growable arrays (`T[]`)

`T[]` is a heap-allocated, dynamically resizable array.

#### Creating and sizing arrays

Array literals (`[1, 2, 3]`) infer their element type from the first element; empty arrays (`[]`) require a type from context (`const names: string[] = []`).

To allocate a pre-sized array in one allocation, use `new Array(n).fill(value)` or `Array.from`:

```ts
const zeros = new Array<i32>(1024).fill(0);
const squares = Array.from({ length: 5 }, (_, i) => i * i);
const doubled = Array.from(squares, (x) => x * 2);
```

A bare `new Array(n)` without `.fill(...)` is a compile error because uninitialized slots are not allowed. Negative or non-whole counts stop with `invalid-count`. For stack-allocated fixed-length arrays without heap allocation, use `Array<T, N>`; see [Fixed-size arrays](low-level.md#fixed-size-arrays).

#### Indexing, mutation, and ownership

`a[i]` reads or writes element `i` and stops the program if out of range. Grow arrays with `push` and `unshift`, and remove elements with `pop()` or `shift()` (both returning `T?`). `at(i)` returns `T?` with negative indices counting from the end.

An array owns its elements: putting an owned variable into an array literal (`[user]`) moves it (use `[user.clone()]` to copy), and `a.clone()` deep-clones the array. `[0, ...nums, 9]` and `a.concat(b)` copy copied types and move owned types (`[...text]` splits a string into characters).

`sort` and `reverse` modify an array in place. Called on a named variable, they return `void` (`const sorted = names.sort()` is a compile error); called on a temporary like `names.clone().sort()`, they return that array for chaining. `sort()` without a comparator works on `string[]`; for other types, pass a comparator (`sort((a, b) => a - b)`, or `(a, b) => a < b ? -1 : a > b ? 1 : 0` for unsigned integers). `sort` is stable and allocates at most one temporary working buffer.

#### Searching and iteration

`at`, `find`, and `Map.get` return `T?`. For object elements, the returned value borrows from the collection (see [rule 3](ownership.md#rule-3-functions-can-return-a-borrow)):

```ts
const ada = users.find((u) => u.name === "ada");
if (ada !== null) ada.age += 1;
users.at(-1)!.seen = true;
const kept = users.find((u) => u.age > 40)?.clone();
```

While such a borrow is in use, the collection cannot be structurally modified (`push`, `pop`, `set`, `delete`). `includes`, `indexOf`, and `lastIndexOf` compare by contents (`===`), with `includes` matching `NaN`.

`forEach`, `map`, `some`, `every`, `findIndex`, and `reduce` borrow each element in place, as does `for (const u of users)`. `join(sep)` joins `string[]`, `number[]`, or `boolean[]` with `sep` (default `","`).

### `Map<K, V>` and `Set<T>`

`Map` and `Set` are built in, hash-indexed, and preserve insertion order:

```ts
const counts = new Map<string, number>();
counts.set("ada", 1);
const seen: Set<string> = new Set();
seen.add("ada");

for (const word of seen) console.log(word);
for (const [word, count] of counts) console.log(word, count);
```

- **`Map` methods:** `size`, `has`, `get`, `set`, `delete`, `clear`, `forEach`, `keys`, `values`, `getOrInsert`.
- **`Set` methods:** `size`, `has`, `add`, `delete`, `clear`, `forEach`, `values`.
- **Grouping.** `map.getOrInsert(key, initialValue)` inserts `initialValue` if `key` is absent and returns a borrow of the stored value (`groups.getOrInsert(k, []).push(x)`).
- **Value-based keys.** Keys are hashed and compared by contents (`===`), with `NaN` matching itself, so two separate `{ x: 1, y: 2 }` objects map to the same entry.
- **Zero-copy views and immutable keys.** `keys()` and `values()` return views into the collection without copying (`.clone()` copies them to an array). Keys stored in a `Map` or `Set` cannot be mutated in place (`key-changed` compile error), while `Map` values can be mutated freely.

### A part of an array is a view

`slice` returns a `View<T>`: a non-owning pointer and length into an existing array with zero allocation and zero copying:

```ts
const numbers = [1, 2, 3, 4, 5];
const middle = numbers.slice(1, 4);
console.log(middle.length, middle[0]);
for (const n of middle) console.log(n);
const copy = numbers.slice(1, 4).clone();

function total(part: View<number>): number {
  let sum = 0;
  for (const n of part) sum += n;
  return sum;
}
total(middle);
total(numbers);
```

`slice(from, to)` covers `[from, to)`, clamping out-of-range bounds and counting negative indices from the end. A `View<T>` supports all read-only array operations (`length`, `[i]`, `for...of`, `slice`, `clone`, `at`, `includes`, `indexOf`, `lastIndexOf`, `join`, `forEach`, `map`, `some`, `every`, `findIndex`, `reduce`, `filter`, `find`), and a `T[]` or `Array<T, N>` converts to `View<T>` automatically at call sites.

Because a view borrows its array, the underlying array cannot be resized, replaced, or moved while the view is active. A `View<T>` can live in a `const`, a parameter, or a return value borrowing from a parameter, but cannot be stored in a field, collection, `let`, or unawaited task:

```ts
function tail(numbers: number[]): View<number> {
  return numbers.slice(1);
}
const rest = tail(numbers);
```

Returning a view of a local array (`view-outlives-array`), keeping a view of a temporary unnamed array past its statement (`view-of-unnamed-array`), or instantiating a generic `T` as `View<U>` are compile errors; bind the source array first or call `.clone()`.

#### A `mut` view writes to the array

Prefixing an array or `slice(...)` with `mut` produces a mutable view (`mut View<T>`) that can overwrite elements, `reverse()`, and `sort(...)` in place while still prohibiting length changes:

```ts
const numbers = [1, 2, 3, 4, 5];
const middle = mut numbers.slice(1, 4);
middle[0] = 20;
middle.reverse();
middle.sort((a, b) => a - b);
console.log(numbers);

function clear(mut part: View<number>) {
  for (let i = 0; i < part.length; i += 1) part[i] = 0;
}
clear(mut numbers.slice(0, 2));
clear(mut numbers);
```

A `mut` view is exclusive: while it is active, the underlying array cannot be read or written through any other name. A `mut` view can also be passed where a read-only `View<T>` is expected.

#### `filter` gives a lazy view

`filter` returns a lazy view holding the source array (or view) and the predicate function without allocating a new array:

```ts
const adults = users.filter((u) => u.age >= 18);
for (const u of adults) u.verified = true;
console.log(adults.count());
const names = users.filter((u) => u.age >= 18).map((u) => u.name);
const kept = adults.clone();
```

Consume a lazy view with `for...of`, `forEach`, `map`, `find`, `some`, `every`, `reduce`, `count()`, or `clone()` (which allocates a `T[]`). Because matching elements are evaluated on demand, a lazy view has no `length` or `[i]`, borrows its source array, cannot be stored or passed to a function, and cannot be chained with a second `.filter(...)` (combine predicates with `&&` instead).
