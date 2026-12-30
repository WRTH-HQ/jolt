# Names, variables, functions and operators

Every Jolt program is made of modules containing top-level declarations, with execution starting in `main`. This chapter explains how names are scoped, how variables and functions are declared, how operators behave, and how control flow statements work.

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

Jolt uses lexical block scoping. Every name belongs to the block (`{ ... }`) or module where it is declared and stays in scope until that block ends.

### Declaration order

Variables declared with `const` or `let` must appear above the line that first reads them. Using a variable before its declaration is a compile error.

Functions and types follow a different rule: they are visible anywhere in the block or module that declares them. This lets helper functions sit below `main`, and lets mutually recursive functions call each other. A function body may also reference a variable declared below the function in the same scope, because the body runs only when the function is called.

```ts
function main() {
  console.log(total);         // error: `total` is used before it is declared
  const total = add(1, 2);
  console.log(total);
}

function add(a: number, b: number): number {
  return a + b;
}
```

### Shadowing and namespaces

Declaring the same name twice in the same block is a compile error (function parameters belong to the function body's block). The single underscore `_` is a discard binding: it cannot be read, and it can be repeated in the same scope (including parameter lists and destructuring patterns). An inner block may declare a name that already exists in an outer block; inside the inner block, the name refers to the inner declaration.

```ts
function main() {
  const total = 10;
  {
    const total = "inner";
    console.log(total);
  }
  console.log(total);
}
```

Types and values live in separate namespaces, so a type and a function or variable may share the same name. Built-in type names (`number`, `string`, `boolean`, `void`, `never`, `f32`, `f64`, and all sized integer names) are reserved and cannot be used as the name of a `type`, `interface`, `class`, or `enum`.

Built-in globals such as `console` and `Math` are [available without an import](projects.md#the-program-entry). A declaration with the same name shadows them in its scope.

## Variables

Variables are declared with `const` or `let`. Every variable has a single static type for its entire lifetime, either written explicitly (`const limit: i32 = 10;`) or inferred from its initial value.

### `const` and `let`

Use `const` for bindings that are never reassigned. A `const` declaration always requires an initial value. For objects and arrays, `const` prevents reassigning the variable itself; fields and elements can still be modified unless the binding is a module-level constant or a `readonly` field.

Use `let` when a variable needs to be reassigned:

```ts
const limit = 10;
limit = 20;                   // error: `limit` is a constant

let count = 0;
count = count + 1;
count += 1;
count++;
count = "many";               // error: expected a `number`, found a `string`
```

### Definite initialization

A `let` with an explicit type annotation may be declared without an initial value, provided every control-flow path assigns a value before the variable is read:

```ts
let label: string;
if (count > 1) {
  label = "many";
} else {
  label = "one";
}
console.log(label);

let size: number;
if (count > 1) {
  size = 2;
}
console.log(size);            // error: `size` may have no value here
```

Because a `while` or `for` loop body may execute zero times, assigning inside such a loop does not guarantee initialization after the loop. A `do...while` loop always runs its body at least once, and an infinite loop exited only through `break` is verified at every `break`.

### Assignment targets

Only a variable, an object field, or an array element may appear on the left side of an assignment. A function parameter holding an owned or borrowed object cannot be reassigned to a different object; see [ownership](ownership.md).

## Functions

A function starts with `function`, followed by its name, parameter list, optional return type, and body.

### Parameters and defaults

Every parameter requires either a type annotation or a literal default value (`number`, `string`, `true`, or `false`) that establishes its type. When a caller omits a defaulted argument or passes `null`, the default expression is evaluated on that call (left to right, with access to earlier parameters). Inside the function body, a defaulted parameter is non-null:

```ts
function span(from: number, to: number = from + 1, unit = "px"): string {
  return (to - from) + unit;
}

span(2);
span(2, 10);
span(2, null, "em");
```

Calls must pass one argument of the expected type for every required parameter. Trailing parameters of type `T?` and parameters with defaults may be omitted; see [optional types](types.md#optional-t).

### Return types and recursion

If the return type is omitted, the compiler infers it from the function's `return` statements (`void` when there are none), and every `return` must agree with that type. In a non-`void` function, every reachable path must end with `return` (or diverge with `panic` or `Os.exit`).

A recursive function (or group of mutually recursive functions) must declare an explicit return type whenever the recursive call's return value is used. A recursive call whose result is discarded, such as `walk(node.next);`, does not require one.

```ts
function double(n: number) {
  return n * 2;
}

function countdown(n: number): number {
  if (n === 0) return 0;
  return countdown(n - 1);
}

function sign(n: number): number {
  if (n > 0) return 1;
  if (n < 0) return -1;
}                                         // error: the end can be reached without a `return`
```

A `void` function produces no value: its call cannot be stored in a variable, passed as an argument, or compared. It may appear directly after `return` inside another `void` function:

```ts
function log(text: string): void {
  return console.log(text);
}

const nothing = log("x");                 // error: this call returns nothing
```

## Operators

| Operators | Operands | Result |
| --------- | -------- | ------ |
| `+` `-` `*` `/` `%` `**` | Two numbers | A number; see [Numbers](types.md#numbers) |
| `+` | A string and a string, number, or `boolean` | A concatenated string; see [Strings](types.md#strings) |
| `<` `>` `<=` `>=` | Two numbers or two strings | A `boolean`; see [Strings](types.md#strings) |
| `===` `!==` | Two values of one type | A `boolean` comparing contents; see [Equality](objects.md#equality) |
| `&&` `\|\|` `!` | [Conditions](types.md#conditions) | A `boolean` |
| `? :` | A condition and two values of one type | That type |
| `=` `+=` `-=` `*=` `/=` `%=` `**=` `&=` `\|=` `^=` `<<=` `>>=` `>>>=` `++` `--` | A variable, field, or element | The assigned or previous value |
| `&` `\|` `^` `~` `<<` `>>` `>>>` | Sized integers | The same sized integer type |

### Evaluation and strictness

- **Short-circuiting.** `&&` and `||` evaluate their right operand only when the left operand does not decide the result.
- **Increment and decrement.** `count++` evaluates to the value before incrementing; `++count` evaluates to the value after incrementing. The same rule applies to `--`.
- **No implicit conversions.** Strings are never converted to numbers, and numbers or strings are never treated as booleans. `"5" * 2`, `1 === "1"`, and `if (count)` are compile errors. Values convert to text automatically only in string concatenation (`+`) and template interpolation (`${...}`).
- **Bitwise operators require a sized integer.** Because `number` is a 64-bit float (`f64`), bitwise operators work only on sized integer types (`u8` to `u128`, `i8` to `i128`, `isize`, `usize`). Write `(flags as u32) | 1` when converting from `number`.
- **Value equality only.** Jolt provides `===` and `!==`; `==` and `!=` do not exist. See [Equality](objects.md#equality).

## Conditionals

`if` and `else if` branch on a condition. A condition must have type `boolean`, or be an optional object, array, or class value (where the check tests for `!== null`). See [Conditions](types.md#conditions).

```ts
function classify(temp: number): string {
  if (temp < 0) {
    return "freezing";
  } else if (temp < 20) {
    return "cool";
  } else {
    return "warm";
  }
}
```

## Loops

Jolt provides four loop statements: `while`, `do...while`, `for`, and `for...of`.

### `while` and `do...while`

`while` checks its condition before each iteration. `do...while` runs its body once before checking the condition:

```ts
let n = 3;
while (n > 0) {
  console.log(n);
  n -= 1;
}

let attempts = 0;
do {
  attempts += 1;
} while (attempts < 3);
```

### `for` and `for...of`

A `for` loop runs an initializer once, checks its condition before each iteration, and runs its step expression after each iteration. A `for...of` loop iterates over elements of an array, view, `Set`, `Map` (`for (const [k, v] of map)`), or the Unicode characters of a `string`:

```ts
for (let i = 0; i < 5; i++) {
  if (i === 2) continue;
  if (i === 4) break;
  console.log(i);
}

const names = ["ada", "grace", "alan"];
for (const name of names) {
  console.log(name);
}
```

`break` exits the innermost enclosing loop or [`switch`](#switch). `continue` advances the innermost enclosing loop to its next iteration. Jolt does not have labeled loops.

## Switch

`switch` compares an expression against a list of `case` values using `===` equality and jumps to the first matching `case`, or to `default` if none match:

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

### Fallthrough and scope

Execution continues from a matching `case` into subsequent cases until `break`, `return`, or the end of the `switch`. `continue` inside a `switch` applies to an enclosing loop.

Each `case` clause has its own lexical block scope: a `const` or `let` declared inside one `case` is not visible in the next `case`.

### Exhaustiveness and case checking

Every `case` expression must match the type of the switched value, and duplicate `case` literals or multiple `default` clauses are compile errors.

The compiler checks exhaustiveness for closed types. A `switch` is exhaustive when it has a `default`, handles both `true` and `false` on a `boolean`, covers every string in a [fixed string union](types.md#a-fixed-set-of-strings), covers every variant of a tagged union, or covers every member of an `enum`. When every branch of an exhaustive `switch` returns, no trailing `return` is needed after the `switch`.
