# Types in Jolt

Jolt is statically typed. Every expression has a known type at compile time so the compiler can compute exact memory layouts and verify memory safety before generating native code.

## Primitive types

| Type                          | Description |
| ----------------------------- | ----------- |
| `string`                      | Immutable UTF-8 text |
| `number`                      | 64-bit IEEE-754 float (alias for `f64`) |
| `boolean`                     | `true` or `false` |
| `i8` `i16` `i32` `i64` `i128` | Signed two's-complement integers |
| `u8` `u16` `u32` `u64` `u128` | Unsigned integers |
| `f32` `f64`                   | 32-bit and 64-bit IEEE-754 floats |
| `isize`                       | Pointer-sized signed integer (64-bit), used for lengths and indices |
| `usize`                       | Pointer-sized unsigned integer (64-bit), used for sizes and addresses |
| `null`                        | The single absent value, used with optional types (`T?`) |
| `void`                        | Return type of a function that returns no value |
| `never`                       | Type of an expression that never completes (such as `panic` or `exit`) |

```ts
const name: string = "ada";
const price: number = 9.99;
const count: i32 = 42;
const big: u64 = 18_000_000_000;
const huge: u128 = 340_282_366_920_938_463_463_374_607_431_768_211_455;
```

For arbitrary-precision integers beyond 128 bits, use `BigInt` from [`std/math`](../std/math.md#arbitrary-precision-integers-bigint).

## Numbers

### Floats and integers

- **`number` is an alias for `f64`.** The two names are interchangeable.
- **Floating-point division (`/`).** `/` produces a `number` for all operands except `f32 / f32`, which produces an `f32`. Floating-point division by zero never stops the program and produces `Infinity`, `-Infinity`, or `NaN`.
- **Integer division (`.div`) and remainder (`%`).** Whole-number division uses `.div`:

```ts
const ratio = done.length / all.length;
const mid = (lo + hi).div(2);
const rest = count % 10;
```

`.div` rounds toward zero and `%` keeps the sign of the left operand. Both stop the program if the divisor is zero. `.div` is defined on integers only (calling it on a `number` is a compile error). Compound division (`count /= 2`) on an integer is a compile error because `/` produces a `number`; write `count = count.div(2)`.

- **Signed lengths and indices.** `items.length` has type `isize`. This means `items.length - 1` on an empty array is `-1`, countdown loops can check `i >= 0`, and `a.length - b.length` can be negative. Indexing with a negative value stops the program as out of range.
- **Floating-point `%` and `**`.** On `number`, `-7 % 3` is `-1` and `1 ** Number.NaN` is `NaN`. On two integers, `**` produces an integer and stops the program on a negative exponent.
- **Integer overflow.** In debug and test builds, `+`, `-`, `*`, `++`, `--`, `**`, and `.div` stop the program on overflow. Release builds (`--release`) omit `+`, `-`, `*`, `++`, and `--` overflow traps. Unary `-` on an unsigned integer is a compile error. For explicit wrapping, saturating, or checked overflow in all build modes, use `wrap`, `clamp`, and `safe` from `std/math`; see [low-level programming](low-level.md#integer-arithmetic).
- **32-bit floats (`f32`).** `+`, `-`, `*`, `/`, `%`, and `**` on two `f32` values produce an `f32`. Mixing `f32` with `number` widens `f32` to `number` automatically. Converting `number` to `f32` with `as f32` rounds to the nearest `f32`.

```ts
const gain: f32 = 0.1;
const louder = gain * 2;
const exact: number = gain;
const back = (exact * 3) as f32;
console.log(gain);
```

### Conversions and literals

- **Automatic widening.** An integer widens to `number` automatically when mixed with one (exact up to 2^53), and a smaller integer widens to a larger integer of the same signedness (`u8` to `u32`, `i16` to `i64`). `isize` and `i64` are distinct types, as are `usize` and `u64`; convert between them with `as`.
- **Explicit casts (`as`).** Converting between signed and unsigned integers, narrowing to a smaller type, or converting a float to an integer requires `as`. `as` converts between numeric types only. Converting to an integer with `as` checks at run time that the value is a whole number within the target range; round floats first when needed (`Math.floor(x) as i32`).

```ts
const small: u8 = 200;
const count: i32 = 7;
const wide: u32 = small;
const ratio = count * 0.5;
const sum = small + count;        // error: a u8 and an i32. Write `small as i32 + count`
```

- **Precedence of `as`.** `x as T ? a : b` parses as `(x as T) ? a : b`; wrap optional target types in parentheses (`x as (T?)`). `x as T < y` parses as a comparison unless a type argument list with a matching `>` follows.
- **Indexing with `number`.** `items[n]`, `items.at(n)`, and `items.slice(0, n)` accept `number` in addition to integers. A non-whole `number` stops the program at run time.
- **Literal typing.** Whole-number literals (`5`, `1_000`, `0xff`, `-128`) adopt the expected numeric type and fail to compile if out of range (`const high: i8 = 128` is a compile error). Literals with a decimal point or exponent (`5.0`, `1e3`) are `number`, or `f32` when expected.
- **Inferred numeric variables.** A local variable initialized with a whole-number literal and no type annotation adopts the integer type required by its first typed use (or `isize` if an integer method like `.div` is called without a specific width, or `number` if nothing constrains it):

```ts
for (let i = 0; i < items.length; i++) {
  sum += items[i];
}

let total = 0;
```

- **Module-level constants.** A module-level constant never infers its type from call sites. `const LIMIT = 10` at module level has type `number`; write `const LIMIT: u8 = 10` for a sized integer.

### Parsing, formatting, and `Math`

- **Parsing from text.** `number.parse(text)` returns `number?` (`null` if `text` is not a valid number). Every sized numeric type has the same method (`i32.parse`, `u8.parse`, `f32.parse`).
- **Strict parsing rules.** The entire string must be a valid number with no surrounding whitespace or trailing characters. Float types accept an optional sign, digits, an optional decimal fraction with digits on both sides (`".5"` and `"5."` return `null`), and an optional exponent (`e`/`E`). Integer types accept an optional sign and digits in base 10, or in an explicit radix from 2 to 36 (`u8.parse("ff", 16)` returns `255`). Out-of-range values return `null`. An invalid radix outside 2 to 36 stops the program with `invalid-base`.
- **Special float values.** `Number.NaN`, `Number.POSITIVE_INFINITY`, and `Number.NEGATIVE_INFINITY` represent non-finite floats, printed as `NaN`, `Infinity`, and `-Infinity`. `Number.isNaN(n)`, `Number.isFinite(n)`, and `Number.isInteger(n)` test a float value. `Number` also defines `MAX_SAFE_INTEGER`, `MIN_SAFE_INTEGER`, `EPSILON`, `MAX_VALUE`, and `MIN_VALUE`.
- **Formatting numbers.** `console.log(n)`, `String(n)`, `n.toString()`, template interpolation (`${n}`), and string `+` all print the shortest decimal representation that rounds back to the same float (using scientific notation at `1e+21` and above or below `1e-6`), with `-0` printed as `-0`. `n.toString(radix)` formats in bases 2 through 36.
- **Fixed-point formatting.** `n.toFixed(digits)` formats `n` with `digits` places after the decimal point (0 to 100, rounding halfway values away from zero, never using scientific notation). A `digits` argument outside 0 to 100 or not a whole number stops with `invalid-count`.
- **`Math`.** `Math` provides `floor`, `ceil`, `round`, `trunc`, `abs`, `sign`, `sqrt`, `cbrt`, `pow`, `exp`, `log`, `log2`, `log10`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `hypot`, `min`, and `max`, plus constants such as `Math.PI` and `Math.E`. `Math.round` rounds halfway values toward positive infinity (`Math.round(2.5)` is `3`, `Math.round(-2.5)` is `-2`).
- **Random numbers.** `Math` is deterministic and has no `random`. Import `random` from `"std/random"` (or `randomBytes` from `"std/crypto"` for cryptographic randomness).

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

- **Search results return `null`.** `indexOf`, `lastIndexOf`, and `findIndex` return `isize?` (`null` when not found).
- **Negative indices in `at` and `slice`.** `at(-1)` and `slice(-2)` count backward from the end.

## Strings

`string` is immutable, valid UTF-8 text. Assigning or passing a string copies its handle without invalidating the original variable:

```ts
const a = "hello";
const b = a;
console.log(a, b);
```

Internally, a string is three words: a pointer to the start of its text, its byte length, and a reference to its shared buffer. Copying a string increments an atomic reference count (string literals have no reference count and cost nothing to copy). The buffer is freed when the last reference ends.

### Zero-copy slicing

`slice`, `trim`, `trimStart`, `trimEnd`, `first`, `last`, `charAt`, `split`, and character iteration (`for...of`) return views into the existing UTF-8 buffer without copying or allocating bytes.

Because a slice keeps its backing buffer alive until all references to that buffer end, call `.clone()` when retaining a small slice of a large string:

```ts
const text = try readText(path);
const title = text.slice(text.start, end);
const kept = title.clone();
```

Calling `.clone()` on a string that already spans its full buffer copies nothing.

### UTF-8 characters and `StringPos`

A character in Jolt is one Unicode scalar value (code point). Indexing a string by an integer is not allowed because UTF-8 characters vary in byte width. Positions inside a string have type `StringPos`, produced by `start`, `end`, `next`, `prev`, `indexOf`, and `lastIndexOf`:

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

- **`start`, `end`, `next`, `prev`.** `s.start` and `s.end` are the boundary positions. `s.next(pos)` and `s.prev(pos)` advance or retreat by one character, clamping at `end` and `start`. Positions compare with `<` and `===`.
- **Searching.** `indexOf(text)` and `lastIndexOf(text)` return `StringPos?` (`null` when not found). `indexOf(text, from)` searches starting at `from`.
- **Extracting text.** `slice(from, to)` returns characters from `from` up to `to`; `slice(from)` returns from `from` to the end. `charAt(pos)` returns the single character at `pos`. Empty ranges and `end` return `""`.
- **Position safety.** Using a `StringPos` on a different string where it does not fall on a character boundary stops the program. Arithmetic on a `StringPos` or printing one directly is a compile error.

### Literals, templates, and methods

- **String literals.** Enclosed in `"` or `'`. Supported escapes: `\n`, `\t`, `\r`, `\0`, `\\`, `\"`, `\'`, `\xHH`, `\uHHHH`, `\u{H...}`, surrogate pairs `\uD83D\uDE00`, and `\` before a newline for line continuation. Invalid escapes and unpaired surrogates are compile errors.
- **Concatenation (`+`).** `+` with a string on either side converts a `number` or `boolean` operand to text and returns a new string. `+` associates left to right: `"n: " + 1 + 2` is `"n: 12"` and `1 + 2 + " is n"` is `"3 is n"`. `text += more` appends and reassigns.
- **Ordering (`<`, `>`, `<=`, `>=`).** Strings compare lexicographically by Unicode code point (`"Zoo" < "apple"`, `"app" < "apple"`).
- **Template strings.** Enclosed in backticks (`` `...` ``). `${expr}` interpolates strings, numbers, and booleans. Multi-line templates normalize line endings to `\n`. Escape backticks and dollar signs with `` \` `` and `\$`.

```ts
const count = 3;
console.log("count: " + count);
console.log(`twice: ${count * 2}`);
```

- **String methods.** `includes`, `startsWith`, `endsWith`, `trim`, `trimStart`, `trimEnd`, `toUpperCase`, `toLowerCase`, `repeat`, `padStart`, `padEnd`, `replace`, `replaceAll`, `split`, `first(n)`, and `last(n)`. Methods that count characters (`padStart`, `padEnd`, `first`, `last`, `split("")`) count Unicode characters, not bytes.
- **Counts.** The numeric argument to `repeat`, `first`, `last`, `padStart`, `padEnd`, and `toFixed` must be a non-negative whole number; negative, fractional, `NaN`, or `Infinity` values stop the program with `invalid-count`.
- **Literal replacement.** `replace` and `replaceAll` insert the replacement string literally; `$&`, `$$`, `` $` ``, and `$'` are rejected at compile time to prevent accidental pattern expansion.
- **Iteration.** `for (const ch of s)` iterates over each Unicode character in the string value that `s` held when the loop began.

```ts
const line = "  name: Ada Lovelace  ";
const parts = line.trim().split(": ");
console.log(parts[1].toUpperCase());
console.log("7".padStart(3, "0"));
console.log("a-b-c".replaceAll("-", "+"));
console.log("a-b".replace("-", "$&"));                 // error: `$&` is put in as it is
```

## Optional: `T?`

`T?` is shorthand for `T | null`. `null` is the only absent value in Jolt, and every variable must be initialized before it is read.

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

`?` and `[]` bind left to right. `?` binds tighter than `|` and `=>`, so `A | B?` is `A | (B?)`, and an optional function type is `(() => void)?`. A tuple `[string, number?]` always has two elements, with the second optional.

- **Omitting optional fields and arguments.** An optional field (`T?`) may be omitted from an object literal, and a trailing optional parameter may be omitted from a call. Both default to `null`.
- **Spread and defaults.** Because absent and `null` are identical, spreading `{ ...defaults, ...user }` preserves `defaults.retries` when `user.retries` is `null`. Parameter defaults (`function f(x = 3)`) trigger when the argument is omitted or `null`.
- **No nested optionals.** `T??` is a compile error, as is passing an optional type to a generic that wraps its value in `?` (such as `Map<string, User?>` or `Channel<Job?>`), so a stored value is never ambiguous with an absent entry or a closed channel.
- **Narrowing before use.** A `T?` value cannot be used as `T` until narrowed:

```ts
const user = find(42);

user.name;                        // error: `user` may be null
if (user !== null) user.name;
if (user) user.name;
user?.name;
user?.nickname ?? "anonymous";
user!.name;
```

Narrowing persists until the binding could change; see [rule 5](ownership.md#rule-5-while-a-borrow-is-in-use-its-source-is-protected). Assigning a non-null value, comparing with a non-null value (`count === 3`), handling `case null:` in a `switch`, or testing an assignment (`while ((line = next()) !== null)`) all narrow the variable.

- **Optional chaining (`?.`).** `user?.address.city` short-circuits to `null` if `user` is `null`, and evaluates `.address.city` otherwise. Chain `?.` at each optional step (`user?.work?.city`).
- **Optional cloning (`?.clone()`).** `value?.clone()` returns `T?`, cloning the inner value if present or returning `null`. Calling `.clone()` directly on `T?` is a compile error.
- **Nullish coalescing (`??` and `??=`).** `a ?? b` evaluates to `a` if non-null, or `b` otherwise. `x ??= value` assigns `value` only when `x` is `null` and narrows `x` afterward if `value` is non-null:

```ts
let name: string? = find(42)?.name;
name ??= "guest";
name.byteLength;
```

- **No redundant optional operators.** Using `!`, `?.`, `??`, `??=`, or comparing with `null` on a non-optional value is a compile error.
- **Widening and equality.** `T?` widens to `U?` whenever `T` widens to `U` (for example `i32?` to `number?`). `===` compares two `T?` values (or `T?` with `T`), returning `true` if both are `null` or both hold equal values.
- **Initializing to `null`.** Write an explicit type when initializing a variable to `null`: `let best: Point? = null;`.
- **Formatting.** `console.log` prints `null`. String concatenation (`+`) and template interpolation (`${...}`) reject `T?` so `null` cannot slip into text silently; write `name ?? "nobody"`.
- **Representation.** `T?` on a string, array, recursive box, or handle adds zero extra bytes. On numbers and inline objects, it adds a one-byte tag.

Standard lookups return `T?` whenever an item may be absent:

| Expression        | Result |
| ----------------- | ------ |
| `items[i]`        | Element `T`; stops the program if out of range |
| `items.at(i)`     | `T?` (`null` if out of range) |
| `map.get(key)`    | `V?` |
| `items.find(fn)`  | `T?` |

## Conditions

A condition in `if`, `while`, `for`, `? :`, `&&`, `||`, or `!` must be a `boolean`, or an optional object, array, or class value (testing `!== null`). Numbers and strings are never implicitly converted to booleans:

```ts
if (user) { ... }
if (items.length > 0) { ... }

if (count) { ... }                // error: write `count !== 0`
if (name) { ... }                 // error: write `name !== ""`
if (maybeCount) { ... }
const label = name || "none";     // error: use `??` for optionals, or compare
```

## Union types

A union type `A | B` holds a value of one of its member types, stored with a compact tag plus space for the largest member:

```ts
function show(x: string | number): string {
  if (typeof x === "string") return x;
  return x.toFixed(2);
}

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

- **Assignment into a union.** A value of any member type (or a narrower union of the same members) fits the union. Reading a specific member requires narrowing first.
- **Narrowing with `typeof`.** `typeof` returns `"number"`, `"boolean"`, `"string"`, or `"object"` (including for `null`). Its static type is the exact [string literal union](#a-fixed-set-of-strings) of possible results for that expression, so testing an impossible type is a compile error.
- **Narrowing flow.** `===`, `!==`, `if`/`else`, `!`, `&&`, `||`, `? :`, `switch`, and early `return` all narrow union types. Reassigning a union variable updates its narrowed type to the assigned value's type.
- **One numeric member per union.** Because `typeof` returns `"number"` for every numeric type, a union may hold at most one numeric type (`i32 | number` is a compile error).
- **Operations before narrowing.** A union supports `===`, `!==`, and `console.log` without narrowing. String concatenation works when none of the union's members is an object.
- **Discriminated object unions.** When a union contains multiple plain object types, they must share a discriminant field whose type in each variant is a distinct string literal, `true`/`false`, or whole-number literal (0 to 4294967295):

```ts
type Loaded =
  | { ok: true; text: string }
  | { ok: false; reason: string };

function show(result: Loaded): string {
  if (result.ok) {
    return result.text;
  }
  return result.reason;
}
```

```ts
type Reply =
  | { code: 200; body: string }
  | { code: 404 }
  | { code: 301; to: string };

function describe(reply: Reply): string {
  switch (reply.code) {
    case 200: return reply.body;
    case 301: return "moved to " + reply.to;
    case 404: return "not found";
  }
}
```

- **Reading discriminant and shared fields.** Discriminant fields and fields present with the same type in every variant can be read before narrowing. On an optional union (`s: Shape?`), `s?.kind === "circle"` narrows `s` to the circle variant and non-null at once.
- **Discriminant fields are read-only.** Assigning `s.kind = "square"` is a compile error because it would mismatch the stored payload; replace the whole value instead (`s = { kind: "square", side: 2 }`).
- **Exhaustive `switch`.** A `switch` over a union's discriminant must handle every variant (or include `default`).
- **Class unions (`instanceof`).** Class types in a union are narrowed with `e instanceof ParseError` and do not need a discriminant field. Checking `instanceof` against a class not in the union is a compile error.
- **Mixing objects and primitives.** A union like `Point | string` narrows with `typeof v === "object"`. If multiple object variants are present (`Shape | string`), narrow with `typeof v === "object"` first and then check the discriminant field.

```ts
type Point = { x: number; y: number };

function show(v: Point | string): string {
  if (typeof v === "object") {
    return v.x + "," + v.y;
  }
  return v;
}
```

### A fixed set of strings

A string literal can be used as a type, and a union of string literals defines a closed set of allowed strings:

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

- **Assignment.** Only matching literals or subsets fit the type; an arbitrary `string` does not. An unannotated `const order = "asc"` has type `string`; write `const order: Order = "asc"` to keep the literal union type.
- **Using as a string.** A string literal union can be passed anywhere a `string` is expected, supports all string methods, and can be printed and concatenated.
- **Exhaustiveness and narrowing.** `===` against a string outside the set is a compile error. A `switch` must cover every member (or include `default`). Checking `order === "asc"` narrows the `else` branch to `"desc"`.
- **Representation.** Stored as a compact integer index rather than copying string bytes.
- **Combining with other types.** String literals combine freely in unions like `type Size = "auto" | number;`:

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

An `enum` defines a named set of numeric or string constants:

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

function show(level: Level): string {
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

- **Member values.** Numeric enum members start at `0` and increment by `1` unless assigned an explicit number (`Level.Middle` is `1`, `Level.Top` is `11`). String enum members must each specify a string value. An enum cannot mix numbers and strings.
- **Nominal type safety.** A parameter or variable of type `Level` accepts only `Level` members, never a raw number or string. `level === 1` is a compile error; write `level === Level.Middle`.
- **Using the underlying value.** A numeric enum value converts to `number` (or its backing integer type) when passed to numeric operations or printed; a string enum converts to `string`. `typeof` returns `"number"` or `"string"`.
- **Exhaustive `switch`.** A `switch` over an enum must handle every member or provide a `default`.
- **Sized integer enums.** An integer enum may specify its backing integer type (`i8` to `i64`, `u8` to `u64`, `isize`, `usize`) after `:`:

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

Every member must fit the backing integer type, values are stored at that exact width, and arithmetic uses that integer type.

## Arrays, `Map` and `Set`

### Growable arrays (`T[]`)

`T[]` is a heap-allocated growable array.

- **Literals and pre-sizing.** `[1, 2, 3]` infers its element type from its first element; an empty array `[]` requires a type from context (`const names: string[] = []`). Pre-allocate a filled array in one allocation with `new Array(n).fill(value)` (or `new Array<T>(n).fill(value)`), or compute elements with `Array.from({ length: n }, (_, i) => expr)` or `Array.from(source, (x, i) => expr)`. Bare `new Array(n)` without `.fill(...)` is a compile error because uninitialized slots are not allowed. Negative or fractional counts stop with `invalid-count`.
- **Indexing and bounds checking.** `a[i]` reads or writes element `i` and stops the program if `i` is out of range. Arrays grow with `push` and `unshift`, never by writing past `length`. `at(i)` returns `T?` (`null` if out of range, negative indices count from the end). `pop()` and `shift()` remove and return the last or first element as `T?`.
- **Ownership.** An array owns its elements. Placing an owned variable into an array literal (`[user]`) moves it; write `[user.clone()]` to copy it. Calling `.clone()` on an array deep-clones its elements. Borrowing an element (`const first = a[0]`) borrows the array until that binding's last use.
- **In-place mutation (`sort` and `reverse`).** `sort` and `reverse` modify the array in place. Called on a named variable, they return `void` (so `const sorted = names.sort()` is a compile error). Called on a temporary expression such as `names.clone().sort()`, they return that array for chaining. `sort()` without a comparator works on `string[]`; for other types, pass a comparator (`sort((a, b) => a - b)`, or `(a, b) => a < b ? -1 : a > b ? 1 : 0` for unsigned integers). `sort` is stable and allocates at most one temporary working buffer for the call.
- **Spread and `concat`.** `[0, ...nums, 9]` and `a.concat(b)` copy elements of copied types (`number`, `string`, `boolean`) and move elements of owned types (`[...users.clone()]` keeps `users`). `[...text]` splits a string into its characters.
- **Borrowed lookups.** `at`, `find`, and `Map.get` return `T?`. For object elements, the returned value borrows from the collection (see [rule 3](ownership.md#rule-3-functions-can-return-a-borrow)):

```ts
const ada = users.find((u) => u.name === "ada");
if (ada !== null) ada.age += 1;
users.at(-1)!.seen = true;
const kept = users.find((u) => u.age > 40)?.clone();
```

While that borrow is active, resizing or modifying the collection structure (`push`, `set`, `delete`) is a compile error, and moving the borrowed element out requires `.clone()`.

- **Searching.** `includes`, `indexOf`, and `lastIndexOf` compare by value (`===`), and `includes` matches `NaN`.
- **Higher-order methods.** `forEach`, `map`, `some`, `every`, `findIndex`, and `reduce` pass each element by borrow (and optionally its index). `filter` returns a [lazy view](#filter-gives-a-lazy-view). `join(sep)` joins `string[]`, `number[]`, or `boolean[]` into one string (default separator `","`).
- **Iteration.** `for (const u of users)` borrows each element in place (`u.age += 1` modifies the element in the array).
- **Fixed-size inline arrays.** For stack-allocated, fixed-length arrays without heap allocation, use `Array<T, N>`; see [low-level programming](low-level.md#fixed-size-arrays).

### `Map<K, V>` and `Set<T>`

`Map` and `Set` are built in and preserve insertion order:

```ts
const counts = new Map<string, number>();
counts.set("ada", 1);
const seen: Set<string> = new Set();
seen.add("ada");
```

- **`Map` methods:** `size`, `has`, `get`, `set`, `delete`, `clear`, `forEach`, `keys`, `values`, `getOrInsert`.
- **`Set` methods:** `size`, `has`, `add`, `delete`, `clear`, `forEach`, `values`.
- **Grouping with `getOrInsert`.** `map.getOrInsert(key, initialValue)` inserts `initialValue` if `key` is absent and returns a borrow of the stored value (`groups.getOrInsert(k, []).push(x)`).
- **Zero-copy `keys()` and `values()`.** Both return [views](#a-part-of-an-array-is-a-view) into the collection in insertion order without copying. Call `.clone()` to copy into an owned array.
- **Iteration.** Iterate a `Set` with one variable and a `Map` with `[key, value]`:

```ts
for (const word of seen) console.log(word);
for (const [word, count] of counts) console.log(word, count);
```

- **Immutable keys.** Keys in a `Map` and elements in a `Set` cannot be mutated in place while stored in the collection (`key-changed` compile error). Values in a `Map` can be mutated freely.
- **Value-based hashing.** Keys are hashed and compared by contents (`===`), with `NaN` matching itself. Two distinct `{ x: 1, y: 2 }` objects map to the same key.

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

- **Slicing.** `slice(from, to)` covers `[from, to)`; `slice(from)` runs to the end. Negative indices count from the end; out-of-bounds endpoints clamp to the array boundaries.
- **Read-only operations.** A `View<T>` supports `length`, `[i]`, `for...of`, `slice`, `clone()` (producing an owned `T[]`), `at`, `includes`, `indexOf`, `lastIndexOf`, `join`, `forEach`, `map`, `some`, `every`, `findIndex`, `reduce`, `filter`, and `find`. Methods that change length (`push`, `pop`, `shift`, `unshift`) do not exist on `View<T>`.
- **Borrowing rules.** While a view is in use, the underlying array cannot be resized, replaced, or moved (`borrowed-while-changed`). A `View<T>` may live in a `const`, a parameter, or a return value, but cannot be stored in a field, a collection, a `let`, or an unawaited task (use `.clone()` to own a copy).
- **Returning a view.** A function returning `View<T>` borrows from its input parameter(s):

```ts
function tail(numbers: number[]): View<number> {
  return numbers.slice(1);
}
const rest = tail(numbers);
```

Returning a view of a local array created inside the function is a compile error (`view-outlives-array`). Keeping a view of a temporary unnamed array past its statement (`const top = load().slice(0, 3)`) is also a compile error (`view-of-unnamed-array`); bind the array to a variable first or call `.clone()`.

- **Implicit conversion from `T[]`.** Passing `T[]` (or `Array<T, N>`) where `View<T>` is expected passes a view of the whole array.
- **Generics.** A generic type parameter `T` cannot be instantiated as `View<U>` because generic code may store `T`; pass `.clone()` or declare the parameter as `View<T>`.

#### A `mut` view writes to the array

Prefixing an array or `slice(...)` with `mut` creates a mutable view (`mut View<T>`) that can overwrite elements in place:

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

- **Capabilities.** A `mut` view supports everything a `View<T>` does plus element assignment (`part[i] = v`), `reverse()`, and `sort(...)`, while still prohibiting length changes.
- **Exclusivity.** Only one `mut` view of an array can be active at a time, and the underlying array cannot be read or written through another name while it is active.
- **Parameters.** A function that writes through a view declares `mut part: View<T>`. A `mut` view can also be passed where a read-only `View<T>` is expected.

#### `filter` gives a lazy view

`filter` returns a lazy view holding the source array (or view) and the predicate function without allocating a new array:

```ts
const adults = users.filter((u) => u.age >= 18);
for (const u of adults) u.verified = true;
console.log(adults.count());
const names = users.filter((u) => u.age >= 18).map((u) => u.name);
const kept = adults.clone();
```

- **Consuming a lazy view.** Iterate with `for...of`, or call `forEach`, `map`, `find`, `some`, `every`, `reduce`, `count()`, or `clone()` (which materializes a `T[]`).
- **No `length` or `[i]`.** Because matching elements are not computed in advance, use `count()` or `clone()`.
- **Borrowing.** A lazy view borrows its source array and cannot be stored, returned, passed to a function, or chained with a second `.filter(...)` (combine predicates with `&&` instead).

## Objects, classes, and generics

See [Objects, interfaces, classes and generics](objects.md).
