# Types in Jolt

Status: design sketch. Nothing here is implemented yet.

## Primitive types

| Type                          | Notes                                              |
| ----------------------------- | -------------------------------------------------- |
| `string`                      | Immutable UTF-8 text. Behaves as a value, as in TS |
| `number`                      | An alias for `f64`                                 |
| `boolean`                     |                                                    |
| `i8` `i16` `i32` `i64`        | Signed integers                                    |
| `u8` `u16` `u32` `u64`        | Unsigned integers                                  |
| `f32` `f64`                   | Floats                                             |
| `usize` `isize`               | Sizes, lengths and indices                         |
| `null`                        | The only "no value"                                |
| `void`, `never`               | As in TypeScript                                   |

```ts
const name: string = "ada";
const price: number = 9.99;     // f64
const count: i32 = 42;
const big: u64 = 18_000_000_000;
```

## Numbers

- **`number` is `f64`.** The two names are interchangeable.
- **`/` always gives a `number`,** as in TypeScript, whatever the types of
  its operands. Whole-number division is a method:

```ts
const ratio = done.length / all.length;     // 0.5: a number, as in TypeScript
const mid = (lo + hi).div(2);               // integer division: usize
const rest = count % 10;                    // remainder stays an integer
```

- **An integer becomes a `number` automatically** when mixed with one, and a
  smaller integer becomes a larger one of the same kind (`u8` to `u32`,
  `i16` to `i64`). Both are exact. Every other conversion is written with
  `as`.
- **`as` is checked.** Converting to an integer type stops the program if
  the value is out of range or is not a whole number. Round first when that
  is what you mean: `Math.floor(x) as i32`.
- **A number literal takes the type the code needs.** `const n: i32 = 5`
  makes it an `i32`. A `let` variable started with a whole-number literal
  takes its type from how the variable is used, and is a `number` if nothing
  decides otherwise. This is what makes the ordinary counting loop work:

```ts
for (let i = 0; i < items.length; i++) {    // `i` is a usize: compared with a length,
  sum += items[i];                          // and used as an index
}

let total = 0;                              // a number: nothing asks for an integer
```

- **Integer overflow is always checked.** See
  [low-level programming](low-level.md) for arithmetic that wraps on purpose.
- **Searches return `null`, not `-1`.** `items.indexOf(x)` is a `usize?`.
  Comparing it with `-1` is a compile error that suggests `=== null`.
- **Negative positions count from the end** in `at(-1)` and `slice(-2)`, as
  in JavaScript.

## Strings

`string` is immutable, so sharing one can never cause a memory bug. Assigning
or passing a string copies it as far as the program can tell, and the old name
stays usable, exactly as in TypeScript:

```ts
const a = "hello";
const b = a;
console.log(a, b);    // fine
```

Under the hood a copy shares the same text buffer and bumps a thread-safe
counter. String literals cost nothing to copy. The buffer is freed when the
last copy goes away. Strings cannot form cycles, so this never leaks.

Strings are UTF-8, where JavaScript's are UTF-16. A position in a string is
therefore not a plain number. It has its own type, `StringPos`, which comes
from searching or stepping and can only be used on the string it came from.

```ts
const s = "héllo";

const at = s.indexOf("l");        // StringPos?
if (at !== null) {
  s.slice(s.start, at);           // "hé"
  s.slice(at);                    // "llo"
}

for (const ch of s) { ... }       // "h", "é", "l", "l", "o": characters, as in JavaScript
[...s].length;                    // 5
s.byteLength;                     // 6

s.length;                         // error: use `byteLength`, or count characters
s[1];                             // error: strings are not indexed
s.slice(0, 3);                    // error: a position must come from the string
s.first(3);                       // "hél": the first three characters
```

The methods that take no positions behave as in JavaScript: `includes`,
`startsWith`, `endsWith`, `split`, `trim`, `replace`, `toUpperCase`,
`padStart` (its width counts characters), template literals.

This is stricter than Rust and Go, which accept byte offsets and stop the
program on a bad one. It follows from the principle that a difference from
TypeScript must be a compile error: `"héllo".slice(0, 3)` would otherwise
compile and return something different.

## Removed: `any`, `unknown`, `undefined`

- **`any`** turns off the type checker. The compiler needs every type to know
  the memory layout, so it cannot exist.
- **`unknown`** needs type information at run time. Use a union or a generic.
- **`undefined`** duplicates `null`. Jolt has one "no value", and it is
  `null`.

Every variable must be initialized before it is read, so there is no
"declared but undefined" state.

## Optional: `T?`

`T?` means `T | null`. It is part of the type and works everywhere a type
does.

```ts
type User = {
  name: string;
  nickname: string?;         // TypeScript: nickname?: string
};

function find(id: u64): User? { ... }
function greet(name: string, title: string?): string { ... }

const ids: u64?[] = [1, null, 3];     // an array of optional numbers
const maybe: u64[]? = null;           // an optional array
```

`?` and `[]` apply left to right, like `[]` in TypeScript.

The TypeScript form `x?: string` is a compile error with a fix-it that
rewrites it to `x: string?`.

- **Omitting.** A `T?` field may be left out of an object literal, and a
  trailing `T?` parameter may be left out of a call. Both become `null`.
  `greet("ada")` and `{ name: "ada" }` work as they do in TypeScript.
- **Using.** A `T?` value must be narrowed before use. The TypeScript tools
  all work:

```ts
const user = find(42);

user.name;                        // error: `user` may be null
if (user !== null) user.name;     // ok: narrowed to User
if (user) user.name;              // ok: the same check, shorter
user?.name;                       // string?
user?.nickname ?? "anonymous";    // string
user!.name;                       // checked at run time; stops if null
```

- **Cost.** `T?` of a heap type (object, array, string) is the same size as
  `T`. For numbers it adds a one-byte tag.

Where TypeScript returns `undefined` for something missing, Jolt returns
`null` through a method whose type says so:

| Expression        | Result                                              |
| ----------------- | --------------------------------------------------- |
| `items[i]`        | The element; out of range is a bug and stops the program |
| `items.at(i)`     | `T?`: `null` when out of range                      |
| `map.get(key)`    | `V?`                                                |
| `items.find(fn)`  | `T?`                                                |

## Conditions

A condition must be a `boolean`, or an optional object, array or class
instance, where it means "is not null".

```ts
if (user) { ... }                 // ok: User?
if (items.length > 0) { ... }     // ok: boolean

if (count) { ... }                // error: write `count !== 0`
if (name) { ... }                 // error: write `name !== ""`
if (maybeCount) { ... }           // error for number?: is 0 false? write `!== null`
const label = name || "none";     // error: use `??` for optionals, or compare
```

In JavaScript `0`, `""` and `NaN` count as false, which is a frequent source
of bugs. Jolt asks for the comparison to be written out.

## Union types

Unions keep their TypeScript syntax. The compiler stores a hidden tag, so
narrowing is a real run-time check:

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

- Narrowing lasts until the value might have changed. See
  [ownership](ownership.md), rule 5.
- A `switch` over a union must cover every case, or the code does not
  compile. Adding a case to `Shape` points out every `switch` that needs
  updating.
- A string literal union such as `"asc" | "desc"` compiles to a small
  integer. `enum` works as in TypeScript.

## Arrays, `Map` and `Set`

- `T[]` is the growable array from TypeScript, with the same method names.
- `T[N]` is a fixed-size array stored inline with no heap allocation, for
  buffers and low-level work. See [low-level programming](low-level.md).
- `Map` and `Set` keep insertion order, as in JavaScript.
- Keys are compared by contents, like `===`. Two objects with the same
  fields are the same key, where JavaScript would treat them as two.
- `sort()` needs a comparator unless the elements are strings. JavaScript
  sorts numbers as text by default (`[10, 9, 1].sort()` gives `[1, 10, 9]`),
  so Jolt asks for `sort((a, b) => a - b)`.

### Methods that build a new array

In TypeScript `filter`, `slice`, `concat` and spread build a new array whose
elements are the same objects as the old one. Jolt objects have one owner,
so that cannot work the same way for arrays of objects. What happens depends
on the element type and on what is done with the result:

| Elements | Result is only read, in the same expression or loop | Result is kept |
| -------- | ---------------------------------------------------- | -------------- |
| Numbers, strings, other copied types | Nothing is copied | Copied, as in TypeScript |
| Objects | Nothing is copied or moved | The chosen elements are moved out and the original array is consumed |

```ts
for (const u of users.filter((u) => u.age >= 18)) { ... }   // reads: `users` untouched
const names = users.filter((u) => u.active).map((u) => u.name);   // reads: builds only `names`

const adults = users.filter((u) => u.age >= 18);   // kept: takes the adults, `users` is consumed
console.log(users.length);                         // error: `users` was consumed by `filter`
                                                   // help: `users.clone().filter(...)` to keep both
```

A program that compiles never sees two arrays that both contain the same
object, so there is no difference from TypeScript to observe. `map` always
builds new values and leaves its source alone.

## Objects, classes, generics

See [objects, interfaces, classes and generics](objects.md).

## Not supported

`x as T ? a : b` is read as a conditional, as in TypeScript. Write
`x as (T?)` to convert to an optional type.

These TypeScript features depend on a dynamic runtime:

- adding or deleting properties on an object after it is created
- index signatures on plain objects (`{ [key: string]: T }`); use `Map<string, T>`
- `as` between unrelated types
- `eval`, prototypes, `Proxy`, decorators that rewrite classes at run time

## Open questions

- **Large integers.** Whether to have `i128` / `u128` and a `bigint`.
- **Decimal numbers** for money.
