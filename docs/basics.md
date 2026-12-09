# Names, variables, functions and operators

Status: checked by the compiler for `number`, `boolean` and `string`. See
[where the work stands](roadmap.md#where-the-work-stands).

The everyday parts of Jolt are the everyday parts of TypeScript. This page
lists the rules the compiler holds them to.

```ts
function average(total: number, count: number): number {
  if (count === 0) return 0;
  return total / count;
}

function main() {
  let total = 0;
  for (let i = 1; i <= 10; i++) {
    total += i;
  }
  console.log("average", average(total, 10));
}
```

## Names

- **A variable is declared above the line that uses it.** A `const` or a
  `let` can be used from its declaration to the end of its block.
- **A function can be used above its declaration,** anywhere in the block
  that declares it. So can a type.
- **A function may use a variable that is declared below the function.**
  Its body runs later, when it is called.
- **A block cannot declare one name twice.** A function's parameters belong
  to the block of its body.
- **A block may declare a name that a block around it also has.** Inside,
  the name means the inner one.
- **A type is looked up apart from a value,** so a type and a function may
  share a name.
- **The types of the language keep their names.** A `type`, an `interface`,
  a `class` or an `enum` named `number`, `string`, `boolean`, `void`,
  `never`, `f32`, `f64` or as one of the integer types is a compile error.

```ts
function main() {
  console.log(total);         // error: `total` is used before it is declared
  const total = add(1, 2);    // ok: `add` is a function, declared below
  {
    const total = "inner";    // ok: this block's own `total`
    console.log(total);
  }
  const total = 3;            // error: `total` is declared twice
  console.log(totl);          // error: `totl` is not declared
}

function add(a: number, b: number): number {
  return a + b;
}
```

`console`, `process` and the rest of what is
[available without an import](projects.md#the-program-entry) can be used
anywhere, and a declaration with the same name takes their place.

## Variables

- **`const` and `let` mean what they mean in TypeScript.** A `const` is
  given its value where it is declared and never gets another one.
- **A variable has one type for its whole life.** It is the type written
  after the name, or the type of the first value when none is written.
- **A `let` with a written type may be declared without a value.** It is
  given one before it is read. The compiler follows every way the code can
  reach the read, and one that arrives without a value is a compile error.
  A `while` or a `for` may run no turn at all, so what its body gives does
  not count after it. A `do` runs its body once at least, and a loop that
  is only left by `break` is followed from each `break`.
- **Only a variable, a field or an element can be assigned.** A parameter
  is a variable too. One that holds an object cannot be given another
  object; see [ownership](ownership.md).

```ts
const limit = 10;
limit = 20;                   // error: `limit` is a constant

let count = 0;
count = count + 1;            // ok
count += 1;
count++;
count = "many";               // error: expected a `number`, found a `string`

const size: number = "big";   // error: expected a `number`, found a `string`
const empty;                  // error: the constant `empty` has no value

let label: string;
if (count > 1) {
  label = "many";
} else {
  label = "one";
}
console.log(label);           // ok: both branches give it a value

let size: number;
if (count > 1) {
  size = 2;
}
console.log(size);            // error: `size` may have no value here
```

## Functions

- **Every parameter has a written type**, or a default that gives it one.
- **The result type may be left out.** It is then the type of what the
  function returns, and `void` when it returns nothing. Every `return`
  agrees with the first one.
- **A function that is called while its result type is being worked out
  needs that type written.** That is a function that calls itself, and one
  function of a group that call each other in a circle. A call whose value
  is not used needs no type, so `walk(node.next);` on a line of its own is
  fine.
- **Every path through a function that returns a value ends in a
  `return`.**
- **A call gives one argument of the right type for each parameter.** The
  two ways to leave one out are a parameter of type `T?` and a parameter
  with a default; see [optional](types.md#optional-t).
- **A parameter with a default takes the default when the call leaves the
  argument out or gives `null`.** Inside the function it is never `null`.
  The default is worked out at each call that needs it, after the
  parameters before it, which it may use.

  ```ts
  function span(from: number, to: number = from + 1, unit = "px"): string {
    return (to - from) + unit;
  }

  span(2);              // "1px"
  span(2, 10);          // "8px"
  span(2, null, "em");  // "1em"
  ```

- **A default that is a number, a string, `true` or `false` gives the
  parameter its type.** `count = 3` is a `number` and `unit = "px"` a
  `string`. With any other default the type is written.
- **A function that returns nothing gives no value.** Its call cannot be
  stored, passed on or compared. It can stand after `return` in another
  function that returns nothing.

```ts
function double(n: number) {              // returns a number
  return n * 2;
}

function countdown(n: number) {
  if (n === 0) return 0;
  return countdown(n - 1);                // error: the result type of `countdown` is not known yet
}

function sign(n: number): number {
  if (n > 0) return 1;
  if (n < 0) return -1;
}                                         // error: the end can be reached without a `return`

function log(text: string): void {
  return console.log(text);               // ok: both return nothing
}

const half = double(1, 2);                // error: `double` takes 1 argument
const text: string = double(4);           // error: expected a `string`, found a `number`
const nothing = log("x");                 // error: this call returns nothing
```

## Operators

| Operators | Work on | Give |
| --------- | ------- | ---- |
| `+` `-` `*` `/` `%` `**` | Two numbers | A number. [Numbers](types.md#numbers) says what each sized type gives |
| `+` | A string, with a string, a number or a `boolean` on its other side | A string: the two [joined](types.md#strings) |
| `<` `>` `<=` `>=` | Two numbers, or two strings | A `boolean`. [Strings](types.md#strings) says which string comes first |
| `===` `!==` | Two values of one type | A `boolean`. They compare contents; see [equality](objects.md#equality) |
| `&&` `\|\|` `!` | [Conditions](types.md#conditions) | A `boolean` |
| `? :` | A condition, then two values of one type | That type |
| `=` `+=` `-=` and the rest, `++` `--` | A variable, a field or an element | The new value |
| `&` `\|` `^` `~` `<<` `>>` `>>>` | Sized integers | The same sized integer |

- **The right side of `&&` and `||` runs only when the left side does not
  decide the answer.**
- **`count++` gives the value from before the change, and `++count` the
  value after it.**
- **Nothing is converted without being asked.** A string is never read as
  a number and a number is never used as a `boolean`: `"5" * 2`, `1 ===
  "1"` and `if (count)` are compile errors. The one place a value becomes
  text by itself is beside a string, under `+` and in a template string.
- **Bit operators need a sized integer type.** `flags | 1` is an error on a
  `number`; write `(flags as u32) | 1`. TypeScript does these at 32 bits,
  and Jolt asks which width is meant.
- `==` and `!=` are removed; see [equality](objects.md#equality).

## Loops

`if`, `while`, `do...while`, `for`, `for...of`, `break` and `continue` work
as in TypeScript.

- **`break` and `continue` stand inside a loop.** `break` also ends a
  [`switch`](#switch).
- There are no labels on loops.

## Switch

`switch` works as in TypeScript.

```ts
switch (status) {
  case 200:
    console.log("ok");
    break;
  case 301:
  case 302:
    console.log("moved");
    break;
  default:
    console.log("failed");
}
```

- **The value is compared with each `case` in turn**, the way `===`
  compares, and the program runs on from the first case that is equal.
  When none is, it runs on from `default`, wherever that stands, and
  without a `default` it skips the `switch`.
- **A case runs on into the next one** until a `break` ends the `switch`.
  A `continue` belongs to the loop around the `switch`.
- **A `case` holds a value of the type that is switched on.** It is checked
  the way a value given to a variable of that type is, so a literal takes
  that type.
- **No two cases hold the same literal, and there is one `default`.** A
  second one could never run.
- **A `switch` with a `default` always runs one of its cases.** So does
  one with a case for `true` and one for `false`, and one with a case for
  each string of a [fixed set](types.md#a-fixed-set-of-strings). A function
  may end with such a `switch` when every case returns.
- **Each case is a block of its own.** A `let` or `const` in a case ends
  with that case, and the next case cannot use it. In TypeScript the whole
  `switch` is one block, so a case can read a variable that was never
  given a value.
