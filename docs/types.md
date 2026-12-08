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
- **Literals take their type from context.** `let x = 5` is a `number`, as in
  TypeScript. `const n: i32 = 5` or `arr[5]` makes the same literal an
  integer.
- **Integers become `number` automatically** when mixed with one, so the
  everyday cases work as in TypeScript:

```ts
const average = total / items.length;     // number / usize: fine, gives a number
const ratio = hits / (hits + misses);     // two integers: see the next point
```

- **`/` on two integers gives an integer.** `7 / 2` is `3.5` when the values
  are `number` and `3` when they are `i32`. Write `(hits as number) / total`
  for a fraction.
- **Other conversions are written with `as`, and are checked.** Converting a
  `number` to an integer, or one integer type to a smaller one, stops the
  program if the value does not fit. Nothing is silently cut off.
- **Integer overflow is always checked.** See
  [low-level programming](low-level.md) for arithmetic that wraps on purpose.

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

Strings are UTF-8, where JavaScript's are UTF-16. Most methods behave the
same (`includes`, `startsWith`, `indexOf`, `split`, `trim`, `toUpperCase`,
`padStart`, template literals). Three things differ, and each is a compile
error or a stop, never a different answer:

```ts
const s = "héllo";

s.length;                         // error: use `byteLength`, or count characters
s.byteLength;                     // 6
[...s].length;                    // 5: iterating gives characters, as in JavaScript
for (const ch of s) { ... }       // "h", "é", "l", "l", "o"

s[1];                             // error: strings are not indexed; iterate, or search and slice
s.slice(0, s.indexOf("l"));       // "hé": offsets are bytes, and always come from a search
s.slice(0, 2);                    // stops: byte 2 is in the middle of "é"
```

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

const ids: (u64?)[] = [1, null, 3];
```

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

- A `switch` over a union must cover every case, or the code does not
  compile. Adding a case to `Shape` points out every `switch` that needs
  updating.
- A string literal union such as `"asc" | "desc"` compiles to a small
  integer. `enum` works as in TypeScript.

## Arrays

- `T[]` is the growable array from TypeScript, with the same methods.
- `T[N]` is a fixed-size array stored inline with no heap allocation, for
  buffers and low-level work. See [low-level programming](low-level.md).

## Objects, classes, generics

See [objects, interfaces, classes and generics](objects.md).

## Not supported

These TypeScript features depend on a dynamic runtime:

- adding or deleting properties on an object after it is created
- index signatures on plain objects (`{ [key: string]: T }`); use `Map<string, T>`
- `as` between unrelated types
- `eval`, prototypes, `Proxy`, decorators that rewrite classes at run time

## Open questions

- **Large integers.** Whether to have `i128` / `u128` and a `bigint`.
- **Decimal numbers** for money.
