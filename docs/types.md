[← Chapter 1: Basics](basics.md) · [Contents](README.md) · [Chapter 3: Objects & Generics →](objects.md)

# Types in Jolt

## Primitive types

| Type                          | Notes                                              |
| ----------------------------- | -------------------------------------------------- |
| `string`                      | Immutable UTF-8 text. Behaves as a value, as in TS |
| `number`                      | An alias for `f64`                                 |
| `boolean`                     |                                                    |
| `i8` `i16` `i32` `i64`        | Signed integers                                    |
| `u8` `u16` `u32` `u64`        | Unsigned integers                                  |
| `f32` `f64`                   | Floats                                             |
| `isize`                       | Lengths and indices. Signed, as wide as a pointer  |
| `usize`                       | Sizes and addresses in low-level code              |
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
  its operands, and never stops the program: dividing by zero gives
  `Infinity` or `NaN`. Only an `f32` divided by an `f32` gives an `f32`.
  Whole-number division is a method:

```ts
const ratio = done.length / all.length;     // 0.5: a number, as in TypeScript
const mid = (lo + hi).div(2);               // integer division: isize
const rest = count % 10;                    // remainder stays an integer
```

  `.div` and `%` on integers stop the program when the divisor is zero.
  `.div` rounds toward zero and `%` takes the sign of its left side, as
  `Math.trunc(a / b)` and `%` do in JavaScript. `.div` is for integers
  only; on a `number` it is a compile error. `count /= 2` on an integer is
  a compile error too, because the result is a `number`: write
  `count = count.div(2)`.

- **Lengths and indices are signed.** `items.length` is an `isize`, so
  `items.length - 1` on an empty array is `-1`, a loop can count down to
  `i >= 0`, and `a.length - b.length` can be negative, all as in TypeScript.
  A negative index is out of range like any other.
- **An integer becomes a `number` automatically** when mixed with one, and a
  smaller integer becomes a larger one of the same kind (`u8` to `u32`,
  `i16` to `i64`). Integer to `number` is exact up to 2^53, the limit every
  TypeScript number has. Every other conversion is written with `as`:
  between signed and unsigned, to a smaller integer, and from a `number`
  to an integer. This holds wherever a value meets a type: on the two
  sides of an operator, in an assignment, an argument and a `return`.

```ts
const small: u8 = 200;
const count: i32 = 7;
const wide: u32 = small;          // u8 to u32: nothing to write
const ratio = count * 0.5;        // i32 with a number: a number
const sum = small + count;        // error: a u8 and an i32. Write `small as i32 + count`
```

- **`isize` and `usize` are 64 bits wide.** A smaller integer of the same
  kind becomes one automatically. `isize` and `i64` are still two types,
  and so are `usize` and `u64`: between them, write `as`.
- **A `number` may be used as an index.** `items[n]`, `items.at(n)` and
  `items.slice(0, n)` accept a `number`, so signatures ported from
  TypeScript keep working. It must be a whole number; one that is not stops
  the program, like an index out of range.
- **`as` is checked.** Converting to an integer type stops the program if
  the value is out of range or is not a whole number. Round first when that
  is what you mean: `Math.floor(x) as i32`. `as` converts between number
  types only.
- **A number literal takes the type the code needs.** `const n: i32 = 5`
  makes it an `i32`. This is for a whole-number literal, one written with
  digits only: `5`, `1_000`, `0xff`. A literal with a `.` or an exponent,
  such as `5.0` or `1e3`, is a `number`, or an `f32` where the code needs
  one. A `-` in front of a literal
  is part of it, and a literal its type cannot hold is a compile error:
  `const low: i8 = -128` is accepted and `const high: i8 = 128` is not.
- **A variable started with a whole-number literal and no type takes its
  type from how the variable is used.** The first use that needs an integer
  type decides it. A use as a `number` decides nothing, because any integer
  can become one, and neither does `as`. It is a `number` if nothing
  decides, and an `isize` if it has to be an integer and nothing says
  which, as in `7.div(2)`. This is what makes the ordinary counting loop
  work:

```ts
for (let i = 0; i < items.length; i++) {    // `i` is an isize: compared with a length,
  sum += items[i];                          // and used as an index
}

let total = 0;                              // a number: nothing asks for an integer
```

- **A module-level constant takes no type from its uses.** Many functions
  read it, and none of them should decide what it is. `const LIMIT = 10` at
  the top of a file is a `number`, and `const LIMIT: u8 = 10` is a `u8`.

- **A number has one text, wherever it is written:** the fewest digits
  that read back as the same number, and an exponent only from `1e+21` up
  and from `1e-7` down. `console.log(0.1 + 0.2)` prints
  `0.30000000000000004`. `console.log(n)`, `String(n)`, `n.toString()`,
  `${n}` and `+` with a string all write that text, in a value and on its
  own. A zero with a minus sign is written `-0` in every one of them.
- **`%` and `**` on a `number` give what they give in JavaScript.** `-7 %
  3` is `-1`, and `1 ** Number.NaN` is `NaN`.
- **`**` on two integers gives an integer.** A power below zero stops the
  program, because the answer is not a whole number.
- **Integer overflow is checked in debug and test builds.** `+`, `-`, `*`,
  `++`, `--`, `**` and `.div` stop the program when the answer does not fit the
  type in debug and test builds; `--release` builds omit `+`, `-`, `*`, `++`
  and `--` overflow traps for full native speed. `-` in front of an unsigned
  integer is a compile error. See [low-level programming](low-level.md) for
  explicit `wrap`, `clamp`, and `safe` arithmetic in all build modes.
- **`f32` is a float of half the size.** `+`, `-`, `*`, `/`, `%` and `**`
  on two `f32` values give an `f32`. An `f32` becomes a `number`
  automatically when mixed with one, which loses nothing. Every other
  conversion is written with `as`: from a `number`, which gives the nearest
  `f32` as `Math.fround` does, and to or from an integer. A number literal
  given to an `f32`, or written beside one, is an `f32`. As text an `f32`
  has the fewest digits that read back as the same `f32`.

```ts
const gain: f32 = 0.1;
const louder = gain * 2;          // f32: the literal is one too
const exact: number = gain;       // 0.10000000149011612
const back = (exact * 3) as f32;  // a number to an f32: written
console.log(gain);                // 0.1
```

- **A number comes from text with `parse`, and the text may not be one.**
  `number.parse(text)` gives a `number?`: the number, or `null` where the
  text is not a number. Each sized type has the same: `i32.parse(text)`
  gives an `i32?`, `u8.parse(text)` a `u8?`, `f32.parse(text)` an `f32?`.
  A program cannot use what it gets before it has checked it, or given a
  value to use in its place with `??`.
- **The whole string must be the number.** For `number` and `f32` that is
  an optional `+` or `-`, digits, then optionally a point with digits
  after it, then optionally `e` or `E` and an exponent, which is digits
  with a sign of their own or none: `"12"`, `"-0.5"`, `"1e3"`, `"2.5E-1"`.
  A point has digits on both sides of it, so `".5"` and `"5."` are no
  numbers. For a whole-number type it is the sign and digits alone, in
  base 10, or in the base given as a second argument, from 2 to 36:
  `u8.parse("ff", 16)` is `255`. Anything else gives `null`: spaces
  around the number, text after it, an empty string, `"Infinity"`, a
  number too large for a `number`, and a whole number that does not fit
  its type. `text.trim()` takes spaces off first where they are allowed.
  A base that is no whole number from 2 to 36 is the bug `invalid-base`.
- **`Number(text)`, `parseInt` and `parseFloat` are compile errors**:
  `not-a-function` for a call of `Number`, and `unknown-name` for the
  other two, each with the `parse` to write in its place. In JavaScript the first gives
  `0` for an empty string and `NaN` for text that is no number, and the
  other two read `"42px"` as `42`: a failure there is a value that looks
  like a number.
- **The numbers that `/` gives for a division by zero have names under
  `Number`**: `Number.NaN`, `Number.POSITIVE_INFINITY` and
  `Number.NEGATIVE_INFINITY`. Printed, they are `NaN`, `Infinity` and
  `-Infinity`. `NaN` and `Infinity` are no names on their own: written so,
  each is the compile error `unknown-name`, whose help gives the name to
  write. `Number.isNaN(n)`, `Number.isFinite(n)` and `Number.isInteger(n)`
  ask about a number what their names say.
- **A value becomes text with `String(value)`, `value.toString()` or a
  template string**, for a number, a `boolean` and a string.
  `n.toFixed(2)` writes a number with two digits after the point. The
  digit it stops at is rounded by the digits the number holds after it,
  and a number exactly halfway goes away from zero: `2.5.toFixed(0)` is
  `3`, `(-2.5).toFixed(0)` is `-3`, and `1.005.toFixed(2)` is `1.00`,
  because the `number` nearest to 1.005 is a little below it. It writes
  every digit however large the number is, and
  never an exponent: `1e21.toFixed(2)` is `1000000000000000000000.00`. The
  digits are those of the number that is held, which for a number too
  large or too fine for a `number` is the nearest one it can hold. A
  number below zero keeps its `-` where every digit written is `0`, and so
  does `-0`: `(-0.001).toFixed(2)` and `(-0).toFixed(2)` are both
  `-0.00`. `NaN` and the infinities are written as they are anywhere. The
  count of digits is a [count](#strings) from 0 to 100, and any other is
  the bug `invalid-count`.

- **`Math` has the functions and the numbers it has in JavaScript.**
  `floor`, `ceil`, `round`, `trunc`, `abs`, `sign`, `sqrt`, `cbrt`, `pow`,
  `exp`, `log`, `log2`, `log10`, `sin`, `cos`, `tan`, `asin`, `acos`,
  `atan`, `atan2`, `hypot`, `min` and `max`, with `PI`, `E` and
  the other numbers `Math` holds. Each takes numbers and gives a `number`.
  `min` and `max` take one number or more. `Number` holds
  `MAX_SAFE_INTEGER`, `EPSILON` and its other numbers.
- **`Math.round` gives the nearest whole number, and the one above for a
  number halfway between two.** That is so below zero as well:
  `Math.round(2.5)` is `3` and `Math.round(-2.5)` is `-2`. A number
  between `-0.5` and `0` gives `-0`. It is Jolt's rule for `round`, and
  the one rounding `Math` has: `floor`, `ceil` and `trunc` go one way
  whatever the number.
- **A random number comes from `std/random`, and `Math` has no `random`.**
  Every function of `Math` gives the same number for the same arguments.
  A random number is a different one at each call, so the file that asks
  for one says so where it imports: `import { random } from "std/random"`.
  `random()` gives a `number` from 0 up to 1, and never 1.
  `Math.random()` is the compile error `unknown-member`, whose help names
  the import.

```ts
const price = number.parse("19.9");
if (price === null) {
  console.log("not a price");
} else {
  console.log(price.toFixed(2));        // 19.90
  console.log(Math.round(price), Math.max(1, price, 7));    // 20 19.9
}
const port = u16.parse("8080") ?? 80;   // 8080
const junk = i32.parse("42px");         // null
console.log(Number("19.9"));            // error: `number.parse` reads a number from text
```

- **Searches return `null`, not `-1`.** `items.indexOf(x)` is an `isize?`.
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

**A part of a string shares its bytes too.** A `string` is three words:
where its text starts, how many bytes it has, and the buffer that holds
them. `slice`, `trim`, `trimStart`, `trimEnd`, `first`, `last` and
`charAt`, the pieces `split` gives and the characters `for...of` goes
through are each a start and a length in the text they were cut from.
None of them copies a byte or allocates.

A part holds the whole buffer it was cut from, which is freed when the
last string in it is gone. To keep a small part of a large text and let
the text go, give the part bytes of its own with `part.clone()`:

```ts
const text = try readText(path);              // a large file
const title = text.slice(text.start, end);    // shares the file's bytes
const kept = title.clone();                   // a few bytes of its own
```

`clone()` of a string that is all of its buffer copies nothing.

Strings are UTF-8, where JavaScript's are UTF-16. A **character** in Jolt
is one Unicode code point. A position in a string is not a plain number. It
has its own type, `StringPos`, which comes from searching or stepping.

```ts
const s = "héllo";

const at = s.indexOf("l");        // StringPos?
if (at !== null) {
  s.slice(s.start, at);           // "hé"
  s.slice(at);                    // "llo"
  s.slice(s.next(at));            // "lo": everything after the match
  s.charAt(at);                   // "l"
}

for (const ch of s) { ... }       // "h", "é", "l", "l", "o": characters, as in JavaScript
[...s].length;                    // 5
s.byteLength;                     // 6

s.length;                         // error: use `byteLength`, or count characters
s[1];                             // error: strings are not indexed
s.slice(0, 3);                    // error: a position is not a number
s.first(3);                       // "hél": the first three characters
s.last(2);                        // "lo": the last two
```

- `s.start` and `s.end` are the two ends. `s.next(pos)` and `s.prev(pos)`
  step by one character. Positions compare with `<` and `===`. `next` at
  the end of the string gives the end, and `prev` at the start gives the
  start, so a loop that walks a string stops by comparing with an end.
- `indexOf(text)` and `lastIndexOf(text)` give the position of the first
  and of the last `text` in the string, or `null` when it has none, where
  JavaScript gives `-1`. `indexOf(text, from)` looks from `from` on.
- `slice(from, to)` gives the characters from `from` up to `to`, and
  `slice(from)` the ones up to the end. `charAt(pos)` gives the character
  at `pos`. Each gives `""` where there is nothing: for a `to` that is not
  after `from`, and for the end of the string.
- A position belongs to the string it came from. Using it on a different
  string where it does not land on a character is a bug and stops the
  program, like an index out of range.
- A position is not a number and has no text. Arithmetic on one, printing
  one and joining one to a string are compile errors. In a printed object
  a position shows as the number of bytes in front of it.

A string literal is written between `"` or `'`, with the escapes of
JavaScript: `\n`, `\t`, `\r`, `\0`, `\\`, `\"`, `\'`, two hex digits after
`\x`, and a code point as `\u00e9` or `\u{1F600}`. The two halves of a
character written the UTF-16 way, `\uD83D\uDE00`, give that one character.
A `\` at the end of a line joins the line to the next. An escape that
stands for no character is a compile error: one half of such a pair
without the other, and a digit after `\` other than a `\0` with no digit
behind it.

`+` joins. With a string on either side it gives a new string. The other
side is a string, a number or a `boolean`, and goes in as its text: what
`console.log` writes for it. `+` works
from the left, as in JavaScript, so `"n: " + 1 + 2` is `"n: 12"` and
`1 + 2 + " is n"` is `"3 is n"`. `text += more` puts the joined string back
in `text`.

`<`, `>`, `<=` and `>=` compare two strings character by character. The
first character that differs decides, the one with the lower code point
coming first, and a string that is the start of another comes before it:
`"Zoo" < "apple"`, `"apple" < "apply"` and `"app" < "apple"` are all true.

A template string is written between backticks, and each `${}` in it holds
a value of those same kinds. It may run over several lines, and a line
break in it is one `\n` however the file ends its lines. It takes the
escapes of a string literal, and `` \` `` and `\$` for the two characters
that mean something in it.

```ts
const count = 3;
console.log("count: " + count);        // count: 3
console.log(`twice: ${count * 2}`);    // twice: 6
```

The methods that take no positions behave as in JavaScript: `includes`,
`startsWith`, `endsWith`, `trim`, `trimStart`, `trimEnd`, `toUpperCase`,
`toLowerCase`, `repeat`, `padStart`, `padEnd`, `replace`, `replaceAll` and
`split`, and so do template literals. Where one of them counts, it counts
characters: `padStart(3)` pads to three characters and `split("")` gives
characters. JavaScript counts UTF-16 units, so the two differ for emoji and
other characters outside the basic plane.

- `first(n)` and `last(n)` give the first and the last `n` characters, or
  the whole string when it has fewer.
- **A count is a whole number from zero up.** The count of `repeat`,
  `first` and `last`, the length of `padStart` and `padEnd`, and the
  digits of `toFixed` are counts. One that is below zero, has a part
  after the point, or is `NaN` or `Infinity` is the bug `invalid-count`,
  which stops the program: `"ab".repeat(2.9)`, `"ab".padStart(3.5)`,
  `"ab".first(-2)` and `n.toFixed(1.5)`. Nothing is rounded to make a
  count of it. A position is no count: `a.at(-1)` and `a.slice(-2)` count
  from the end.
- `replace` and `replaceAll` take the text to look for and the text to put
  in its place, and put that in as it is written. JavaScript reads `$&`,
  `$$`, `` $` `` and `$'` in it as parts of the string, so each of those
  written in the call is a compile error.
- `for (const ch of s)` goes through the characters the string had when
  the loop started, whatever the body gives `s` after that.
- One of a [fixed set of strings](#a-fixed-set-of-strings) has the methods
  of a string, and is gone through like one.

```ts
const line = "  name: Ada Lovelace  ";
const parts = line.trim().split(": ");                 // ["name", "Ada Lovelace"]
console.log(parts[1].toUpperCase());                   // ADA LOVELACE
console.log("7".padStart(3, "0"));                     // 007
console.log("a-b-c".replaceAll("-", "+"));             // a+b+c
console.log("a-b".replace("-", "$&"));                 // error: `$&` is put in as it is
```

A number is never accepted as a position. So TypeScript code that slices by
number fails to compile and is rewritten, instead of compiling and cutting
the string in a different place.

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
does. `T | null` written out is the same type.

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

`?` and `[]` apply left to right, like `[]` in TypeScript. `?` binds tighter
than `|` and `=>`: `A | B?` is `A | (B?)`, and an optional function is
written `(() => void)?`. A tuple `[string, number?]` always has two elements;
the second may be `null`.

The TypeScript form `x?: string` is a compile error with a fix-it that
rewrites it to `x: string?`.

- **Omitting.** A `T?` field may be left out of an object literal, and a
  trailing `T?` parameter may be left out of a call. Both become `null`.
  `greet("ada")` and `{ name: "ada" }` work as they do in TypeScript.
- **A left-out field is a `null` field.** TypeScript tells "absent" from
  "null"; Jolt does not. So a spread never puts a `null` over a value:
  `{ ...defaults, ...user }` keeps `defaults.retries` when `user.retries` is
  `null`, which is what TypeScript does when it is absent. A parameter
  default (`function f(x = 3)`) applies when the argument is left out or
  `null`.
- **There is no optional of an optional.** `T??` is a compile error. So is
  giving an optional type to a generic that adds its own `?`:
  `Map<string, User?>` is rejected because `get` could not tell a stored
  `null` from a missing key, and `Channel<Job?>` because `receive` could not
  tell a `null` message from a closed channel.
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

  A check holds until the value might have changed: see
  [rule 5](ownership.md#rule-5-while-a-borrow-is-in-use-its-source-is-protected).
  Giving a variable a value that is not `null` narrows it as a check does.
  So does finding it equal to a value that is never `null`: `count` is a
  number where `count === 3` is true, and in the `case 3:` of a
  `switch (count)`. After a `case null:`, the `default` has a value that is
  not `null`, and so does the code after the `switch` when that case
  leaves the function. `count += 1` and `count++` leave `count` a number,
  so the check holds after them, in a loop as well. A check on an
  assignment is a check on the variable it gives the value to: in
  `while ((line = next()) !== null)`, `line` is a string inside the loop.
  The same goes for its `typeof` and for a field of it that tells the
  objects of a union apart, as in `(shape = next()).kind === "circle"`.
  After a loop, what was shown on every way out of it holds: at each
  `break`, and where its condition was found false.

  The right side of `??` stands in for the left one, so it is a value the
  left side can hold. A type or a string that a check has ruled out of the
  left side may be written there again: the result is then all that the
  left side is declared to hold.
- **A chain stops at the first `null`.** In `user?.address.city`, the `.`
  after the `?.` reads on only where there was a `user`, and the whole
  chain is `null` where there was none. A field that may itself be `null`
  takes its own `?.`: `user?.work?.city`.
- **`value?.clone()` copies what is there.** It gives a copy of the
  object, or `null` where there is none, so its type is the `T?` of the
  value. Plain `.clone()` on a value that may be `null` is the compile
  error `may-be-null`.
- **Giving a value when there is none.** `x ??= value` gives `x` the value
  only when `x` is `null`, and works the value out only then. After it `x`
  is narrowed, unless the value itself may be `null`.

```ts
let name: string? = find(42)?.name;
name ??= "guest";
name.length;                      // ok: `name` is a string here
```

- **Only on a `T?`.** `x!`, `x?.y`, `x ?? y`, `x ??= y` and a comparison
  with `null` are compile errors when the type of `x` is not a `T?`. Each
  would do nothing. On a `T?` they are always allowed, narrowed or not,
  and so is `if (user)` on an object that may be `null`.
- **Fitting.** A `T?` goes where a `U?` is asked for when a `T` goes where
  a `U` is: an `i32?` becomes a `number?` as an `i32` becomes a `number`.
- **Comparing.** `a === b` on two `T?` values is true when both are `null`,
  or when neither is and the two values are equal. A `T?` is compared with
  a `T` the same way.
- **Starting as `null`.** `null` alone does not say what else a variable
  holds, so its type is written: `let best: Point? = null;`.
- **As text.** `console.log` prints `null` for a `null`. `+` beside a string
  and `${}` do not take a `T?`, so that no `null` gets into a text unseen:
  write `name ?? "nobody"`.
- **Cost.** `T?` of an array, string, `Box` or handle is the same size as
  `T`. For numbers and plain objects it adds a one-byte tag.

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

- **A value of one of the types fits the union.** So does a union of some
  of the same types. Going the other way takes a check first.
- **`typeof` tells which type a value holds.** It gives `"number"` for
  every number type, `"boolean"`, `"string"`, and `"object"` for an object.
  Its own type is the [set of the strings](#a-fixed-set-of-strings) it can
  give for that value, so a misspelt name and a check for a type the union
  does not hold are compile errors.
- **`typeof null` is `"object"`**, as in JavaScript. For a value that may be
  `null`, `"object"` is one of the strings `typeof` can give. Where
  `typeof x === "string"` is true on a `string | number | null`, `x` is a
  `string` and not `null`. Where it is false, `x` is a `number?`: what is
  left of the union, or `null`. A check of one of a set of strings leaves
  `null` in the same way.
- **A check narrows.** Where `typeof x === "string"` is true, `x` is a
  `string`, and where it is false `x` is one of the other types. `!==`,
  `else`, `!`, `&&`, `||`, `? :` and leaving early with `return` all work
  as in TypeScript. Giving the variable a new value makes it the type of
  that value.
- Narrowing lasts until the value might have changed. See
  [ownership](ownership.md), rule 5.
- **A union holds one number type at most.** `typeof` says `"number"` for
  each of them, so `i32 | number` could not be told apart.
- **Before a check, a union can be compared with `===`, printed and joined
  into a string.** Each of those works for every type it can hold.
  Anything else is a compile error that asks for the check. A union that
  holds an object is not joined into a string, as an object is not.
- **It is stored as a small number that says which type it holds, and room
  for the largest of them.**
- **The objects of a union have a field that tells them apart.** Each of
  them has it, with a type of one string, and no two have the same string:
  `kind` in `Shape`. A union of objects with no such field is a compile
  error. An object literal is the object whose string it gives the field.
- **That field is read at any time, and a check on it narrows.** `s.kind
  === "circle"`, `!==` and a `case` of `switch (s.kind)` show which object
  `s` is, and its other fields can be read from there on. A `case` that the
  one above runs on into shows nothing, and `default` shows that it is none
  of the cases. On a value that may be `null`, `s?.kind` reads it, and
  where `s?.kind === "circle"` is true, `s` is that object and not `null`.
- **After a check, that field has the values of the objects that are
  left.** Once `s.kind === "dot"` has been ruled out, `s.kind` is a
  `"circle" | "square"`: a `switch (s.kind)` needs no case for `"dot"`, and
  comparing it with `"dot"` again is the error that a string outside a set
  is.
- **Two objects can be told apart by `true` and `false`.** One has the
  field with the type `true` and the other with the type `false`. The field
  is a `boolean`, so it is a check as it stands: `if (result.ok)`, `!` and
  `=== false` narrow as a check on a string does.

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

- **Objects can be told apart by a whole number.** Each has the field with
  the type of one number, as `code: 200` in one and `code: 404` in another,
  and no two have the same number. The field is a `number`, and
  `r.code === 200`, `!==` and a `case` of `switch (r.code)` narrow as a
  check on a string does. A `switch` on it has a case for each number, or a
  `default`.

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

- **Any such field tells them apart.** Where each object has both `kind`
  with a string of its own and `ok` as `true` or `false`, either one is read
  at any time, and a check on either narrows.
- **Objects of classes are told apart by `instanceof`**, and need no such
  field. `e instanceof ParseError` narrows `e` to a `ParseError` where it
  holds, and to the rest of the union where it does not. Asking about a
  class the value can never be is a compile error. Where a union holds
  objects of classes beside plain ones, the field that tells the plain ones
  apart is read once `instanceof` has shown that the value is of no class.
- **A field that every object has with one type is read and assigned at
  any time too.** Where each object of `Shape` has `id: number`, `s.id` is a
  `number` before any check. A field that only some of them have, or that
  has another type in one of them, is a compile error until a check shows
  which object it is.
- **The field that tells the cases apart cannot be assigned.** `s.kind =
  "square"` would leave a circle's data under a square's label. Assign a
  whole new value instead: `s = { kind: "square", side: 2 }`.
- A `switch` over a union must cover every case, or the code does not
  compile. Adding a case to `Shape` points out every `switch` that needs
  updating.
- **A union of objects is stored as a small number that says which object
  it holds, and room for the largest object.** A function is lent it like
  any object. An object has the same number in every union that holds it,
  so a union is used as it is where another union of its objects is asked
  for.
- **A union can hold objects beside other types**, as in `Point | string`.
  `typeof` says `"object"` for each of its objects. Where
  `typeof v === "object"` is true, `v` is the object, and where it is false
  `v` is one of the other types. A field is read after that check: only an
  object has fields.

  ```ts
  type Point = { x: number; y: number };

  function show(v: Point | string): string {
    if (typeof v === "object") {
      return v.x + "," + v.y;
    }
    return v;
  }
  ```

- **Where such a union holds more than one object, a field tells them
  apart** as in a union of objects alone. Once `typeof v === "object"` is
  true on a `Shape | string`, `v` is a `Shape`, and a check on `v.kind`
  narrows it further. A function is lent a union that holds an object as it
  is lent an object.
- An [`enum`](#enums) gives each value of a type a name.

### A fixed set of strings

A string literal is also a type, whose only value is that string, and a
union of them is a type with exactly those values:

```ts
type Order = "asc" | "desc";

function describe(order: Order): string {
  switch (order) {
    case "asc": return "smallest first";
    case "desc": return "largest first";
  }
}

describe("asc");               // fine
describe("up");                // error: expected an `Order`, found the string `"up"`
```

- **A literal that is one of the strings fits.** So does a value whose
  type has some of the same strings and no others. A `string` does not,
  whatever it holds when the program runs, and neither does a variable
  that got a literal without a type: `const order = "asc"` is a `string`,
  and `const order: Order = "asc"` is an `Order`.
- **It is a `string` wherever one is asked for.** It can be printed,
  joined, put in order and given to a `string` variable or parameter.
- **`===` with a literal that is not one of the strings is a compile
  error.** The two could never be equal.
- **A `switch` on it has a case for each string, or a `default`.** Adding
  a string to `Order` then points out every `switch` that needs a case.
  When each string has a case, nothing runs on past the `switch` unless a
  case leaves it with `break` or reaches its end.
- **`===` with one of the strings is a check.** Where `order === "asc"` is
  true, `order` is an `"asc"`, and where it is false, `order` is one of the
  other strings: a `"desc"` here. The same holds in the cases of a `switch`
  and after it. What a check leaves is a set of strings like any other, so
  comparing it with a string that was ruled out is the error above.
- **It is stored as a small integer.** Comparing two is comparing two
  numbers, and no text is copied or counted.
- **It can be one of the types of a union.** A `"auto" | number` holds the
  string `"auto"` or a number, and `typeof` says `"string"` for the first.
  `===` with one of the strings is a check here too: where
  `size === "auto"` is true, `size` is an `"auto"`, and where it is false,
  `size` is one of the other strings or one of the other types. Beside
  `string` the set adds nothing: `"auto" | string` is `string`.

  ```ts
  type Size = "auto" | number;

  function pixels(size: Size, whole: number): number {
    if (size === "auto") {
      return whole;
    }
    return size;                 // a number here
  }
  ```

### Enums

An `enum` is a type whose values have names. Each member stands for a
number or for a string.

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

- **A member with no value is one more than the member before it**, and
  the first is 0: `Level.Middle` is 1 and `Level.Top` is 11. A value is
  written as a number or as a string.
- **The members of an `enum` are all numbers or all strings.** In an
  `enum` of strings each member has its value written.
- **`Level.Low` is a `Level`.** A variable, a parameter or a field of type
  `Level` takes a member of `Level` and nothing else. A number is not a
  `Level`, though TypeScript lets one through.
- **A `Level` is used as a `number` where one is asked for**, and a `Side`
  as a `string`: it is given to a variable of that type, passed, returned,
  and used with the operators of numbers, `+=` and `as` among them. It is printed and joined into a
  string as that value, so `console.log(Level.High)` writes `10`. `typeof`
  says `"number"` for a `Level` and `"string"` for a `Side`.
- **Two values of one `enum` are compared with `===`**, and two of an
  `enum` of numbers with `<` and the like. `===` does not compare a value
  of an `enum` with a number or a string, written out or held by a
  variable: `level === 1` is a compile error that names the member,
  `Level.Middle`.
- **A `switch` on it has a case for each member, or a `default`.** Adding
  a member points out every `switch` that needs a case for it.
- **A value of an `enum` of numbers is stored as a `number`**, and one of an
  `enum` of strings as a small integer, like a string of a fixed set.

An `enum` may name the integer type its values are stored as, after a `:`.
TypeScript has no such form.

```ts
enum Heat: i8 {
  Cold = -1,
  Mild,
  Warm = 5,
}

interface Reading {
  heat: Heat;                    // one byte
  at: number;
}
```

- **The type is one of the integer types**: `i8` to `i64`, `u8` to `u64`,
  `isize` and `usize`. An `enum` of strings, or of numbers that are not
  whole, has no type written, so `enum Side: string` and `enum Level: number`
  are compile errors.
- **Each member is a whole number that fits the type.** In an `enum` of
  `u8`, a member written as `-1` or as `300`, and a member with no value
  after one that is 255, are compile errors. So is a member that is a
  string.
- **A `Heat` is stored as an `i8`**, in a variable and in a field, **and
  used as an `i8` where a number is asked for**: `Heat.Warm + 1` is the
  arithmetic of an `i8` and `Heat.Warm.div(2)` its division, and a `Heat`
  is given to an `i8`, and to whatever an `i8` is given to without an `as`.
  `Heat.Warm as u8` converts it as it does an `i8`.
- **Everything else is as for an `enum` with no type written.** A number is
  not a `Heat`, two of them are compared with `===` and with `<` and the
  like, and a `switch` on one has a case for each member.

## Arrays, `Map` and `Set`

- `T[]` is the growable array from TypeScript, with the same method names.
  `[1, 2, 3]` is an array of what its first element is, and every element
  has that type. An array with no elements takes its type from where it
  goes: `const names: string[] = []`.
- **Pre-sized arrays allocate once with `new Array(n).fill(value)` or
  `Array.from({ length: n }, (_, i) => ...)`.** `new Array(n).fill(value)`
  (or `new Array<T>(n).fill(value)`) allocates an array of `n` elements and
  fills every slot with `value`. A bare `new Array(n)` without `.fill(...)`
  is a compile error because an array cannot have uninitialized slots.
  `Array.from({ length: n }, (_, i) => expr)` builds an array of `n`
  elements in one allocation by running the callback for each index `0` to
  `n - 1`; `Array.from(source, (x, i) => expr)` maps an existing array or
  view into a new one. A negative or non-whole length stops with
  `invalid-count`.
- **An element is read and given a value by its number**, `a[i]`. A number
  the array has no element for is a bug that stops the program, for a read
  and for a write: an array grows with `push`, never by writing past its
  end. `pop()` gives the last element, or `null` for an array with none.
- **An array is owned like an object.** It moves when it is stored or
  given to a `let`, it is lent to a function that reads or changes it, and
  `clone()` copies it with every array inside it. An array owns its
  elements: an object or an array with a name that is written between
  `[` and `]` moves into the new array, as it moves into a field, and
  using the name afterwards is `used-after-move`. `[user.clone()]` puts
  a copy in and leaves `user` alone. For the ownership rules
  all the elements of an array are one place: taking one object out of an
  array uses the array up, and a `const` declared with `a[i]` borrows from
  the array, which cannot change while that name is in use.
- **The start of an array changes as its end does.** `shift()` takes the
  first element off and gives it, or `null` for an array with none, and
  `unshift(a, b)` puts elements in front and gives the new length.
  `reverse()` turns the order of the elements around, and `sort` puts
  them in order: an array of strings with no argument, and any array
  with a function that compares two elements. Both change the array
  itself.
- **`sort` and `reverse` make no new array.** Called on an array with a
  name they give nothing back: `const sorted = names.sort()` is the
  compile error `no-value`, for `sorted` would be a second name for
  `names`. The help is to sort in a statement of its own, or to sort a
  copy. Called on an array with no name they give that array on, so
  `names.clone().sort()` is a sorted copy and
  `line.split(",").sort().reverse()` is one array all the way.
- **`...` in an array puts the elements of another array in**, as in
  `[0, ...numbers, 9]`. Numbers and strings are copied, from an array or
  from a view, and what they come from stays as it is. Objects move, so
  the array they come from is used up, and a view of objects is not
  spread: `[...users.clone()]` keeps `users`. `concat` follows the same
  rule: `a.concat(b)` on arrays of objects uses up `a` and `b`.
  `[...text]` has the characters of a string, as `text.split("")` does.
- **`at(i)` gives the element with that number, or `null`** where the
  array has none. A number below zero counts back from the end, so
  `a.at(-1)` is the last element.
- **`at`, `find` and `Map.get` give the element where it is.** What they
  give is a `T?`. A number or a string in it is a value, as anywhere. An
  object in it is not copied: it is borrowed from the array or the `Map`,
  by [the rule for a function that returns a
  borrow](ownership.md#rule-3-functions-can-return-a-borrow).

  ```ts
  const ada = users.find((u) => u.name === "ada");   // User?: borrows `users`
  if (ada !== null) ada.age += 1;                    // changes the user in `users`
  users.at(-1)!.seen = true;                         // the last user, where it is
  const kept = users.find((u) => u.age > 40)?.clone();   // User?: an object of its own
  ```

  While a name for such an element is in use, the array or the `Map`
  cannot change: `push`, `set` and the like are the compile error
  `borrowed-while-changed`. The element cannot be kept: storing it or
  returning it from a function that owns the array is
  `moved-out-of-borrow`, and `clone()` gives an object to keep.
- **`includes`, `indexOf` and `lastIndexOf` compare by contents**, as
  `===` does, so an object equal to the one looked for is found.
  `includes` finds a `NaN` as well, as in JavaScript.
- **`forEach`, `map`, `some`, `every`, `findIndex` and `reduce` take a
  function**, which is called with each element and, when it asks for it,
  the number of the element. The function is lent the element where it is
  in the array: `users.forEach((u) => u.age += 1)` changes the users in
  the array, and a function that keeps what it is lent is a compile
  error. The array cannot change in length while a method goes through
  it. `findIndex` gives a number that may be `null`, as `indexOf` does,
  and `reduce` takes the value to start from after the function.
- **`filter` and `find` give the elements a function picks.** `find`
  gives the first one, or `null`. `filter` gives all of them as [a lazy
  view](#filter-gives-a-lazy-view), which copies nothing.
- **`join(between)` gives the elements as one string**, with `between`
  or a comma between them. The elements are strings, numbers or
  `boolean`s. An array of anything else has no text to join, and
  `join` on it is a compile error.
- **`for...of` goes through the elements in order.** The loop variable is
  each element where it is, so `for (const u of users) u.age += 1` changes
  the users in the array. An array of objects cannot change while a loop
  goes through it. A loop through numbers or strings also goes through the
  ones its body adds.
- `T[N]` is a fixed-size array stored inline with no heap allocation, for
  buffers and low-level work. See [low-level programming](low-level.md).
- **`Map<K, V>` and `Set<T>` are there without an import**, made with
  `new Map<string, number>()`, or with `new Map()` where the place the
  map goes to says its types, as in `const seen: Set<string> = new Set()`.
  A `Map` has `size`, `has`, `get`, `set`, `delete`, `clear`, `forEach`,
  `keys` and `values`, and a `Set` has `size`, `has`, `add`, `delete`,
  `clear`, `forEach` and `values`. `get` gives the value or `null`.
- **`keys()` and `values()` give [views](#a-part-of-an-array-is-a-view)**
  of the keys and the values where the `Map` or the `Set` keeps them, in
  the order they were added. Nothing is copied. While such a view is in
  use, the collection cannot be changed: `set`, `add`, `delete` and
  `clear` on it are the compile error `borrowed-while-changed`.
  `map.keys().clone()` gives an array to keep.
- `Map` and `Set` keep insertion order, as in JavaScript.
- **`for...of` goes through a `Set` with one name and through a `Map`
  with two**, in the order the entries were added:

  ```ts
  for (const word of seen) console.log(word);
  for (const [word, count] of counts) console.log(word, count);
  ```

  No pair is made for an entry of a `Map`: the two names stand for the
  key and the value where the `Map` keeps them, so `count.times += 1`
  changes the value in the `Map`. The loop borrows the collection,
  whatever it holds: `set`, `add`, `delete` and `clear` on it inside the
  loop are `borrowed-while-changed`. A `Map` has no `entries()`: a pair
  would be a value to build for each entry.
- **A key is not changed while its `Map` or `Set` holds it.** A
  collection finds a key by what it holds, so a key that changed where
  it is kept would be lost in it. Changing a key of a `Map` or a value
  of a `Set` through `keys()`, `values()` of a `Set`, a loop or the
  function passed to `forEach` is the compile error `key-changed`. The
  values of a `Map` are changed freely. To change a key, take it out
  with `delete` and put the changed one in.
- **A key is found through a hash table.** `has`, `get`, `set` and `add`
  look at a few entries, however many the collection holds. The entries
  stay in the order they were added, in arrays of their own, which
  `keys()` and `values()` are views of; the table holds the number of
  each entry at the place its hash leads to. `delete` closes the gap it
  leaves, so it goes through the entries once. The hash of a key is made
  from what `===` compares, so keys that are equal are found as one. One
  function makes it, the same in every run, and no key for it is kept
  where the program cannot see it: keys picked to share a hash make a
  collection slow, and never wrong.
- Keys are compared by contents, like `===`. Two objects with the same
  fields are the same key, where JavaScript would treat them as two. `NaN`
  as a key matches itself, as in JavaScript, though `===` says it equals
  nothing.
- `sort()` needs a comparator unless the elements are strings. JavaScript
  sorts numbers as text by default (`[10, 9, 1].sort()` gives `[1, 10, 9]`),
  so Jolt asks for `sort((a, b) => a - b)`. For unsigned integers write
  `(a, b) => a < b ? -1 : a > b ? 1 : 0`, since `a - b` cannot go below
  zero. `sort` is stable: elements that compare the same keep the order
  they had.
- **`sort` works in one buffer.** Putting elements in order while equal
  ones keep their places needs room to work in. The runtime makes one
  buffer for the call and frees it before the call returns, and nothing
  else is allocated. With a function it holds two numbers for each
  element: the elements are compared where they are, and moved once at
  the end, inside the array. `reverse()` needs no buffer.
- `map.getOrInsert(key, value)` gives the entry for `key`, adding `value`
  first if there is none. It is the JavaScript method of the same name, and
  it is how grouping is written: `groups.getOrInsert(k, []).push(x)`.
  What it gives is the value where the `Map` keeps it, as `get` does.

### A part of an array is a view

`slice` gives a part of an array without copying it. What it gives is a
`View<T>`: where the part starts in the array, and how many elements it
has. Nothing is allocated, whatever the elements are.

```ts
const numbers = [1, 2, 3, 4, 5];
const middle = numbers.slice(1, 4);          // View<number>: 2, 3, 4, where they are in `numbers`
console.log(middle.length, middle[0]);       // 3 2
for (const n of middle) console.log(n);      // 2, 3, 4
const copy = numbers.slice(1, 4).clone();    // number[]: a new array of the three

function total(part: View<number>): number {
  let sum = 0;
  for (const n of part) sum += n;
  return sum;
}
total(middle);                               // 9
total(numbers);                              // 15: an array is given as a view of all of it
```

- **`slice(from, to)` gives the elements from `from` up to `to`**, and
  `slice(from)` the ones up to the end. A number below zero counts back
  from the end, and a number past an end is that end. Where `to` is not
  after `from`, the view has no elements.
- **A view has `length`, `[i]`, `for...of`, `slice` and `clone()`.**
  `[i]` and `for...of` give each element where it is in the array.
  `slice` gives a smaller view of the same array. `clone()` gives a `T[]`
  that holds copies and has nothing to do with the array any more.
- **A view has the methods of an array that only read**, and each does
  on a view what it does on an array: `at`, `includes`, `indexOf`,
  `lastIndexOf`, `join`, `forEach`, `map`, `some`, `every`, `findIndex`
  and `reduce`, with `filter` and `find` as an array has them. A number
  they give or take counts from the start of the view. The methods that
  change an array, such as `push`, `pop` and `sort`, are no methods of a
  view: a call of one is the compile error `unknown-member`.
- **A view borrows the array.** While the view is in use, the array
  cannot change in length, be given a new value or be moved: `push`,
  `pop`, `shift` and `unshift` on it are the compile error
  `borrowed-while-changed`, and so is passing it to a function that
  can change its length. An element of the array can be given a new
  value, and the view shows it: `numbers[0] = 9`, `numbers.reverse()`,
  `numbers.sort(compare)`, and a call that takes the array as a `mut`
  view, which cannot change how many elements there are. A view made and
  used in one expression is in use until all of the expression is worked
  out.
- **What a view protects is the array it is of.** With a view of `grid`
  in use, an array that is an element of it can grow, as in
  `grid[1].push(4)`, and be replaced, as in `grid[1] = []`: the view
  shows the element as it is now. A view of the element itself, as in
  `grid[1].slice(0)`, is a view of that array, so `grid[1].push(4)` and
  `grid[1] = []` are both `borrowed-while-changed` while it is in use,
  and so is any other change that would let go of the array, such as
  `user.tags = []` with a view of `user.tags` in use.
- **A view does not write.** `part[0] = 99` is the compile error
  `not-assignable`, whose help gives the two ways on: `.clone()` for an
  array of its own, or a [`mut` view](#a-mut-view-writes-to-the-array),
  which writes to the array. A field of an object reached through a view
  is changed as through any second name:
  `for (const u of users.slice(0, 3)) u.seen = true`.
- **A view is held by a `const` or a parameter, or used where it is
  made.** It cannot be stored: giving one to a `let`, a field or an
  element is the compile error `moved-out-of-borrow`, whose help offers
  `.clone()`. So is a view given where a `T[]` is asked for: returned
  from a function whose result is a `T[]`, or passed to a parameter that
  is one, and a view passed to a
  [task that goes on without its caller](concurrency.md#starting-tasks):
  with `await` before the call the task borrows the view. A function
  that uses a view from around it is not kept, and does not go with such
  a task, for the same reason: it would outlast the array. `View<T>` is
  written as the type of a parameter, of a `const`
  or of a result, and anywhere else is the same error.
- **A function gives back a view of what it was passed.** Its result
  type is written `View<T>`, and each `return` gives a view of a
  parameter or of a part of one:

  ```ts
  function tail(numbers: number[]): View<number> {
    return numbers.slice(1);
  }
  const rest = tail(numbers);     // borrows `numbers`, as `numbers.slice(1)` does
  ```

  The result borrows from the arguments it can be a view of, by [the
  rule for a function that returns a borrow](ownership.md#rule-3-functions-can-return-a-borrow),
  so `numbers` cannot change in length while `rest` is in use. A view of
  an array the function made itself is the compile error
  `view-outlives-array`: the array is freed when the function returns.
  Its help is to return the array, or a copy of the part with
  `.clone()`, as a `T[]`. A result is a view that does not write.
- **A view of an array with no name cannot be kept past its statement.**
  In `const top = load().slice(0, 3)` the array that `load()` gives is
  freed when the statement ends, so nothing would be left to view: the
  compile error `view-of-unnamed-array`, with the two fixes, to name the
  array first or to add `.clone()`. Used in the statement that makes it, as in
  `total(load().slice(0, 3))`, such a view is fine. The same holds for
  a view that a function gives back of an array with no name, as in
  `const rest = tail(load())`.
- **Where a `View<T>` is asked for, a `T[]` is given as it is**: a view
  of all of it.
- **A view is printed as an array of its elements.**
- **A type parameter cannot stand for a view.** A value of the type `T`
  can be kept, and a view cannot, so a call of a function with type
  parameters that would make `T` a `View<number>`, as
  `expect(numbers.slice(1))` would, is the compile error
  `type-arguments`. Its help is `.clone()`, which gives an array to
  pass. A parameter written `View<T>` takes a view as ever: there `T`
  is the type of the elements.

#### A `mut` view writes to the array

A view that gives elements of the array new values is a `mut` view. It is
made with `mut` in front of the expression that makes the view, and its
type is written `mut View<T>` in a message:

```ts
const numbers = [1, 2, 3, 4, 5];
const middle = mut numbers.slice(1, 4);    // mut View<number>
middle[0] = 20;                            // writes `numbers[1]`
middle.reverse();                          // 4, 3, 20, where they are in `numbers`
middle.sort((a, b) => a - b);              // 3, 4, 20
console.log(numbers);                      // [1, 3, 4, 20, 5]

function clear(mut part: View<number>) {
  for (let i = 0; i < part.length; i += 1) part[i] = 0;
}
clear(mut numbers.slice(0, 2));            // [0, 0, 4, 20, 5]
clear(mut numbers);                        // all of it
```

- **`mut` goes in front of what makes the view**: a call of `slice`, or
  an array, which gives a `mut` view of all of it. A view that was made
  without `mut` stays a view: `mut` in front of one is a compile error.
- **A `mut` view has what a view has, and `[i] = value`, `reverse` and
  `sort`.** They change the elements of the array where they are. It has
  no method that changes how many elements there are.
- **A `mut` view is exclusive.** While it is in use, the array is neither
  read nor written through another name: `used-while-borrowed` for a
  read, and `borrowed-while-changed` for a change. A view only stops the
  array changing in length, so any number of views of one array are in
  use together, and one `mut` view is in use alone.
- **A parameter that writes through a view is written `mut`**, as in
  `mut part: View<number>`. It is given a `mut` view, and a view made
  without `mut` is the compile error `type-mismatch`, whose help is to
  put `mut` where the view is made.
- **A `mut` view is given where a view is asked for**, and reads as one
  there. `slice` on a `mut` view gives a view, and `mut part.slice(1)`
  gives a smaller `mut` view.

#### `filter` gives a lazy view

`filter` picks elements with a function and copies none of them. What it
gives is a lazy view: the array or the view it was called on, and the
function. Nothing is allocated, and the function runs when the elements
are gone through.

```ts
const adults = users.filter((u) => u.age >= 18);    // nothing runs yet
for (const u of adults) u.verified = true;          // changes the users in `users`
console.log(adults.count());                        // how many the function picks now
const names = users.filter((u) => u.age >= 18).map((u) => u.name);   // string[]
const kept = adults.clone();                        // User[]: copies, to keep
```

- **A lazy view is gone through**: with `for...of`, and with `forEach`,
  `map`, `find`, `some`, `every` and `reduce`, which go through the
  elements the function picks, each where it is in the array. A number
  these give their own function counts the elements picked. `count()`
  gives how many are picked, and `clone()` gives a `T[]` with a copy of
  each.
- **It has no `length` and no `[i]`.** Neither is known before the
  elements are gone through. Both are the compile error
  `unknown-member`, whose help names `count()` and `clone()`.
- **The function runs each time the lazy view is gone through**, on the
  elements as they are then. After `adults` above is made, a user who
  turns 18 is in it the next time it is gone through.
- **A lazy view borrows as a view does.** While it is in use the array
  cannot change in length. It is held by a `const` or used where it is
  made. It is not stored, returned, passed to a function or printed:
  each is a compile error whose help offers `.clone()`.
- **A lazy view is not filtered again.** `xs.filter(a).filter(b)` is a
  compile error, whose help is to put both tests in one function:
  `xs.filter((x) => a(x) && b(x))`.
- **A `const` holds a lazy view of an array or a view that has a name.**
  The function is one written in the call, a declared function or a
  parameter.

A view is the same thing `buffer.view(a, b)` gives (see
[low-level programming](low-level.md)).

`[...a, ...b]` and `a.concat(b)` build a real array, so for arrays of
objects they take the elements and use up `a` and `b`. See "moving out of
what you own" in [ownership](ownership.md). `map` always builds new values
and leaves its source alone.

## Objects, classes, generics

See [objects, interfaces, classes and generics](objects.md).

## Not supported

`x as T ? a : b` is read as a conditional, as in TypeScript. After `as`, an
optional type is always written in brackets: `x as (T?)`. `x as T < y` is
read as a comparison; the `<` starts type arguments only when a list of
types and a `>` follow it, as in `x as Map<string, number>`.

These TypeScript features depend on a dynamic runtime:

- adding or deleting properties on an object after it is created
- index signatures on plain objects (`{ [key: string]: T }`); use `Map<string, T>`
- `as` between unrelated types
- indexed access types such as `Config["port"]`; `T[4]` with a number is a
  fixed-size array
- `eval`, prototypes, `Proxy`, decorators that rewrite classes at run time

## Open questions

- **Large integers.** Whether to have `i128` / `u128` and a `bigint`.
- **Decimal numbers** for money.
