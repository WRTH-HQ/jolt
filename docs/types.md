# Types in Jolt

Status: design sketch. Nothing here is implemented yet.

The goal is that a TypeScript developer can read and write Jolt on day one.
Types keep their TypeScript names and syntax. The changes are a short list of
removals, one new spelling for optional values, and sized number types for
when you need them.

## Unchanged from TypeScript

- `let` and `const`, with the same meaning: `const` stops reassignment of the
  name, not changes to the object's fields.
- `function`, arrow functions, default parameters, rest parameters.
- `type`, `interface`, `class`, `enum`, generics.
- Union types and discriminated unions, with the same narrowing.
- `string`, `number`, `boolean`, `void`, `never`, `null`.
- `T[]` and `Array<T>`, `Map<K, V>`, `Set<T>`, tuples.
- Template strings, destructuring, `import` and `export`.
- `===`, `!==`, `?.`, `??`, `!`, `as`.

## Numbers

`number` is a 64-bit float, exactly as in TypeScript, and is what you get when
you do not say otherwise. Sized types exist for systems work:

| Kind             | Types                               |
| ---------------- | ----------------------------------- |
| Default          | `number` (same as `f64`)            |
| Signed integer   | `i8` `i16` `i32` `i64` `isize`      |
| Unsigned integer | `u8` `u16` `u32` `u64` `usize`      |
| Float            | `f32` `f64`                         |

```ts
const ratio = 0.75;          // number
const port: u16 = 8080;      // u16
let i = 0;                   // usize, because it is used as an index below
while (i < names.length) { print(names[i]); i += 1; }
```

- **Literals take their type from how they are used.** A number literal with
  no other constraint is a `number`.
- **No silent mixing.** `i32 + number` is a compile error. Convert with `as`:
  `count as number`.
- **`as` is checked.** Converting a value that does not fit the target type
  stops the program instead of silently wrapping. Deliberate wrapping or
  truncation uses named methods.
- **Integer overflow stops the program** in every build mode.

## Removed: `any`, `unknown`, `undefined`

| TypeScript       | Jolt                                                        |
| ---------------- | ----------------------------------------------------------- |
| `any`            | Not available. Use a generic or a union.                    |
| `unknown`        | Not available. Use a generic or a union.                    |
| `undefined`      | Not available. `null` is the only "no value".               |
| `arr[99]` missing | Stops the program. `arr.at(99)` returns `T?` instead.      |
| `map.get(k)` missing | Returns `V?`, which is `null` when the key is absent.   |
| Uninitialized `let x: T;` | Must be assigned before it is read; checked at compile time. |

A function with nothing to return is still `void`.

## Optional is part of the type: `T?`

`T?` means `T | null`. It replaces TypeScript's `x?: T` and works everywhere a
type can appear: fields, parameters, return types, locals, and generics.

```ts
// TypeScript                    // Jolt
type User = {                    type User = {
  name: string;                    name: string;
  nick?: string;                   nick: string?;
};                               };

function find(id: u64): User? { ... }
function greet(name: string, title: string? = null): string { ... }
```

- **Omitting is allowed.** A `T?` field left out of an object literal is
  `null`. A trailing `T?` parameter may be left out of a call.
- **Narrowing works as in TypeScript.** `if (user !== null)`, `user?.name`,
  `user.nick ?? user.name`.
- **`x!` is checked.** It stops the program if `x` is `null`. It never
  produces an invalid value.
- **`?` binds like `[]`.** `string?[]` is an array of optional strings;
  `string[]?` is an optional array.
- **Truthiness is narrower.** `if (x)` is allowed when `x` is a `boolean` or
  an optional object. For `string?` and `number?`, write `x !== null`, because
  TypeScript's empty-string and zero rules would otherwise change meaning
  silently.

```ts
const user = find(42);
print(user.name);            // error: `user` may be null
if (user !== null) print(user.name);
print(user?.nick ?? "no nickname");
```

## Strings

`string` is an immutable value, as in TypeScript. Copying one is cheap:
literals are static data, and computed strings share a counted buffer. This
means strings never need `.clone()` and never trigger the ownership errors
described in [ownership.md](ownership.md). Text is UTF-8.

## Open questions

- **Conditional types.** `T extends U ? X : Y` clashes with the postfix `?`.
  Conditional types are left out of the first version.
- **`as T ? a : b`.** The same clash in expressions; it will need parentheses.
- **Structural typing.** TypeScript accepts any object with the right fields.
  Whether Jolt does the same, and how that affects memory layout, is
  undecided.
- **Errors.** Whether `try`/`catch` stays, or errors become return values.
- **`async`/`await`.** Not designed yet.
