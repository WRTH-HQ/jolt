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
| `usize`                       | Array lengths and indices                          |
| `null`                        | The only "no value"                                |
| `void`, `never`               | As in TypeScript                                   |

```ts
const name: string = "ada";
const price: number = 9.99;     // f64
const count: i32 = 42;
const big: u64 = 18_000_000_000;
```

### Numbers

- **`number` is `f64`.** The two names are interchangeable.
- **Literals take their type from context.** `let x = 5` is a `number`, as in
  TypeScript. `const n: i32 = 5` or `arr[5]` makes the same literal an
  integer.
- **No silent conversion between numeric types.** Mixing `i32` and `number`
  is a compile error. Convert with `as`: `count as number`.
- **Integer overflow is always checked.** It stops the program with an error
  instead of wrapping silently.

### Strings

`string` is immutable, so sharing one can never cause a memory bug. Assigning
or passing a string copies it as far as the program can tell, and the old name
stays usable, exactly as in TypeScript:

```ts
const a = "hello";
const b = a;
console.log(a, b);    // fine
```

Under the hood a copy shares the same text buffer and bumps a counter. String
literals cost nothing to copy. The buffer is freed when the last copy goes
away. Strings cannot form cycles, so this never leaks.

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
user?.name;                       // string?
user?.nickname ?? "anonymous";    // string
user!.name;                       // checked at run time; stops if null
```

- **Cost.** `T?` of a heap type (object, array, string) is the same size as
  `T`. For numbers it adds a one-byte tag.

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

A string literal union such as `"asc" | "desc"` compiles to a small integer.

## Objects, classes, generics

- `type` and `interface` describe objects with a fixed set of fields. The
  layout is decided at compile time.
- Classes work as in TypeScript: fields, methods, constructors, `private`,
  `readonly`, `implements`.
- Generics are compiled once per concrete type, so `Array<i32>` stores raw
  integers with no boxing.

## Not supported

These TypeScript features depend on a dynamic runtime:

- adding or deleting properties on an object after it is created
- index signatures on plain objects (`{ [key: string]: T }`); use `Map<string, T>`
- `as` between unrelated types
- `eval`, prototypes, `Proxy`, decorators that rewrite classes at run time

## Open questions

- **Truthiness.** Whether `if (user)` is allowed as shorthand for
  `if (user !== null)`, and whether `if (count)` and `if (name)` are errors.
- **String length and indexing.** TypeScript counts UTF-16 units. Jolt
  strings are UTF-8, so `s.length` and `s[i]` need a defined meaning.
- **Structural typing.** How far an object with extra fields may be passed
  where a smaller `interface` is expected.
- **Errors.** Whether `throw` / `try` / `catch` stay, with the thrown types
  tracked in the function signature.
- **Class inheritance.** Whether `extends` is supported for classes.
