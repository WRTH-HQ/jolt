# Names, variables, functions and operators

This chapter covers lexical scope, variable declarations, functions, operators, loops, and `switch` statements in Jolt.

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

Jolt uses lexical block scoping. Every name belongs to the block (`{ ... }`) or module in which it is declared.

- **Variables are declared before use.** A `const` or `let` is visible from its declaration to the end of its block. Reading it on an earlier line is a compile error.
- **Functions and types are visible throughout their block.** A function or type may be referenced above its declaration in the same scope, and a function body may reference a variable declared later in an enclosing scope because the body runs when called.
- **No duplicate declarations in one block.** Declaring the same name twice in the same block is a compile error. Function parameters belong to the function body block.
- **Inner blocks may shadow outer names.** A declaration inside an inner block hides a declaration with the same name in an outer block until the inner block ends.
- **Types and values occupy separate namespaces.** A type and a function or variable may share the same name.
- **Built-in type names are reserved.** Declaring a `type`, `interface`, `class`, or `enum` named `number`, `string`, `boolean`, `void`, `never`, `f32`, `f64`, or an integer type name is a compile error.

```ts
function main() {
  console.log(total);         // error: `total` is used before it is declared
  const total = add(1, 2);
  {
    const total = "inner";
    console.log(total);
  }
  const total = 3;            // error: `total` is declared twice
  console.log(totl);          // error: `totl` is not declared
}

function add(a: number, b: number): number {
  return a + b;
}
```

Built-in names such as `console` and `Math` are [available without an import](projects.md#the-program-entry). A local or module declaration with the same name shadows them in that scope.

## Variables

Variables are declared with `const` or `let`.

- **`const` binds a value that cannot be reassigned.** A `const` declaration must include an initial value. For objects and arrays, `const` prevents reassigning the variable itself; fields and elements remain mutable unless the binding is a module-level constant or a `readonly` field.
- **`let` binds a variable that can be reassigned.**
- **Every variable has one static type.** The type is either written after the name (`const limit: i32 = 10;`) or inferred from the initial value. Assigning a value of a different type is a compile error.
- **Definite initialization.** A `let` with an explicit type may be declared without an initial value, as long as every control-flow path assigns a value before the variable is read. Because a `while` or `for` loop body may run zero times, an assignment inside such a loop does not guarantee initialization after the loop. A `do...while` body runs at least once, and an infinite loop left only via `break` is checked at every `break`.
- **Assignable targets.** Only a variable, a field, or an array element may be assigned. A function parameter holding an owned or borrowed object cannot be reassigned; see [ownership](ownership.md).

```ts
const limit = 10;
limit = 20;                   // error: `limit` is a constant

let count = 0;
count = count + 1;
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
console.log(label);

let size: number;
if (count > 1) {
  size = 2;
}
console.log(size);            // error: `size` may have no value here
```

## Functions

Functions are declared with `function` followed by a name, parameter list, optional return type, and body.

- **Parameter types.** Every parameter requires an explicit type annotation, or a default literal value that determines its type.
- **Return type inference.** If the return type is omitted, the compiler infers it from the function's `return` statements (`void` if the function returns no value). All `return` statements in a function must match that type.
- **Recursive functions require an explicit return type.** A function that calls itself (directly or through a cycle of functions) must declare its return type when the call's return value is used. A recursive call whose result is discarded, such as `walk(node.next);`, does not require one.
- **All paths must return.** In a function that returns a non-`void` value, every reachable path must end in a `return` statement (or diverge via `panic` or `exit`).
- **Arity and optional arguments.** A call must supply one argument of the expected type for each parameter. Only trailing parameters of type `T?` or parameters with default values may be omitted; see [optional types](types.md#optional-t).
- **Default parameter values.** A parameter with a default value uses that default when the caller omits the argument or passes `null`. Inside the function body, the parameter is non-null. Default expressions are evaluated on each call that needs them, left to right, and may reference earlier parameters.

  ```ts
  function span(from: number, to: number = from + 1, unit = "px"): string {
    return (to - from) + unit;
  }

  span(2);
  span(2, 10);
  span(2, null, "em");
  ```

- **Inferred types on defaults.** A literal default (`number`, `string`, `true`, or `false`) sets the parameter type automatically (`count = 3` is `number`, `unit = "px"` is `string`). Any other default expression requires an explicit parameter type.
- **`void` functions produce no value.** Calling a `void` function cannot be stored in a variable, passed as an argument, or compared. It may appear directly after `return` inside another `void` function.

```ts
function double(n: number) {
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
  return console.log(text);
}

const half = double(1, 2);                // error: `double` takes 1 argument
const text: string = double(4);           // error: expected a `string`, found a `number`
const nothing = log("x");                 // error: this call returns nothing
```

## Operators

| Operators | Operands | Result |
| --------- | -------- | ------ |
| `+` `-` `*` `/` `%` `**` | Two numbers | A number; see [Numbers](types.md#numbers) for exact result types |
| `+` | A string and a string, number, or `boolean` | A new concatenated string; see [Strings](types.md#strings) |
| `<` `>` `<=` `>=` | Two numbers or two strings | A `boolean`; see [Strings](types.md#strings) for string ordering |
| `===` `!==` | Two values of the same type | A `boolean` comparing contents; see [Equality](objects.md#equality) |
| `&&` `\|\|` `!` | [Conditions](types.md#conditions) | A `boolean` |
| `? :` | A condition and two expressions of one type | That type |
| `=` `+=` `-=` `*=` `/=` `%=` `**=` `&=` `\|=` `^=` `<<=` `>>=` `>>>=` `++` `--` | A variable, field, or element | The assigned or previous value |
| `&` `\|` `^` `~` `<<` `>>` `>>>` | Sized integers | The same sized integer type |

- **Short-circuit evaluation.** `&&` and `||` evaluate their right operand only when the left operand does not determine the result.
- **Prefix vs postfix increment and decrement.** `count++` evaluates to the value before incrementing; `++count` evaluates to the value after incrementing. The same applies to `--`.
- **No implicit type coercion.** Strings are never converted to numbers and numbers are never treated as booleans. `"5" * 2`, `1 === "1"`, and `if (count)` are compile errors. Values convert to text automatically only in string concatenation with `+` and in template string interpolation (`${...}`).
- **Bitwise operators require a sized integer.** `flags | 1` is a compile error on `number` (`f64`). Use a sized integer type such as `u32` or cast explicitly with `(flags as u32) | 1`.
- **Strict equality only.** Jolt provides `===` and `!==` for value equality; `==` and `!=` do not exist. See [Equality](objects.md#equality).

## Control flow

### Conditionals (`if` / `else`)

`if` executes a branch when its condition is true. Conditions must have type `boolean`, or be an optional object, array, or class value (where the check tests for `!== null`). See [Conditions](types.md#conditions).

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

Jolt provides four loop forms: `while`, `do...while`, `for`, and `for...of`.

```ts
let n = 3;
while (n > 0) {
  console.log(n);
  n -= 1;
}

let tries = 0;
do {
  tries += 1;
} while (tries < 3);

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

- **`while (cond)`** checks `cond` before each iteration.
- **`do { ... } while (cond);`** runs the body once before checking `cond`.
- **`for (init; cond; step)`** runs `init` once, checks `cond` before each iteration, and runs `step` after each iteration.
- **`for (const x of source)`** iterates over an array, view, string (character by character), `Set`, or `Map` (`for (const [k, v] of map)`).
- **`break` and `continue`.** `break` exits the innermost enclosing loop or [`switch`](#switch). `continue` advances the innermost enclosing loop to its next iteration.
- **No loop labels.** Jolt does not have labeled `break` or `continue`.

## Switch

`switch` compares an expression against a list of `case` values using `===` semantics.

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

- **Matching and fallthrough.** Execution jumps to the first matching `case`, or to `default` if none match. Without a `default`, an unmatched `switch` does nothing. Execution continues into following cases until `break`, `return`, or the end of the `switch`. `continue` inside a `switch` applies to an enclosing loop.
- **Type checking on cases.** Every `case` expression must match the type of the switched value, so literals infer that type.
- **No duplicate cases.** Two `case` clauses with the same literal, or more than one `default`, are compile errors.
- **Exhaustiveness.** A `switch` is exhaustive when it has a `default`, covers both `true` and `false` on a `boolean`, covers every string in a [string literal union](types.md#a-fixed-set-of-strings), covers every variant of a tagged union, or covers every member of an `enum`. A function may end with an exhaustive `switch` if every branch returns.
- **Per-case block scope.** Each `case` clause has its own lexical scope. A `let` or `const` declared in one `case` is not visible in the next `case`.
