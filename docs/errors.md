# Errors in Jolt

Status: design sketch. Nothing here is implemented yet.

Jolt has no exceptions. A function that can fail says so in its return type
with `Result<T, E>`, and the caller must deal with it. `throw`, `catch` and
`finally` do not exist. `try` is kept as a one-word way to pass an error up.

## `Result<T, E>`

`Result` is an ordinary union from the standard library, in the shape many
TypeScript codebases already use:

```ts
type Result<T, E> =
  | { ok: true; value: T }
  | { ok: false; error: E };
```

`Ok(value)` and `Err(error)` build the two cases.

```ts
class ParseError implements Error {
  constructor(public message: string, public line: number) {}
}

function parseConfig(text: string): Result<Config, ParseError> {
  if (text.length === 0) return Err(new ParseError("empty file", 1));
  ...
  return Ok(config);
}
```

## Handling a result

Narrow on `ok`, exactly as with any other union:

```ts
const r = parseConfig(text);
if (!r.ok) {
  console.error(`line ${r.error.line}: ${r.error.message}`);
  return;
}
start(r.value);         // narrowed: `value` exists only on the ok case
```

`r.value` cannot be read before the check. That is a compile error, not a
run-time surprise.

## Passing an error up: `try`

`try` in front of an expression means: if this is an `Err`, return it from
the current function now; otherwise give me the value.

```ts
function readConfig(path: string): Result<Config, IoError | ParseError> {
  const text = try fs.readFile(path);       // Result<string, IoError>
  const config = try parseConfig(text);     // Result<Config, ParseError>
  return Ok(config);
}
```

- **Only in functions that return `Result`.** The error being passed up must
  fit the function's error type.
- **Errors combine as unions.** `IoError` and `ParseError` both fit
  `IoError | ParseError`, so there is nothing to convert.
- **It applies to the whole expression after it.** `try a.b().c()` checks the
  final result. Write `(try a.b()).c()` to check the middle.
- **With `await`**: `const res = try await client.get(url);`

This is Rust's `?` operator. Jolt spells it `try` because `?` already means
optional (`string?`, `?.`, `??`).

## A result cannot be ignored

Calling a function that returns `Result` and dropping the answer is a compile
error:

```ts
fs.remove(path);              // error: this result is not handled
try fs.remove(path);          // pass the error up
fs.remove(path).ignore();     // say clearly that failure does not matter
```

## Telling errors apart

The error type can be any type. Classes work with `instanceof`:

```ts
function main(): void {
  const r = readConfig("app.conf");
  if (!r.ok) {
    if (r.error instanceof ParseError) {
      console.error(`line ${r.error.line}: ${r.error.message}`);
    } else {
      console.error(`cannot read config: ${r.error.message}`);
    }
    return;
  }
  start(r.value);
}
```

For simple cases a string union is enough, and `switch` checks that every
case is covered:

```ts
type LookupError = "not-found" | "denied";

function lookup(id: u64): Result<User, LookupError> { ... }

const r = lookup(42);
if (!r.ok) {
  switch (r.error) {
    case "not-found": return showSignup();
    case "denied":    return showLogin();
  }
}
```

`main` may itself return a `Result`. An `Err` from `main` prints the error
and exits with a failure code:

```ts
function main(): Result<void, IoError | ParseError> {
  const config = try readConfig("app.conf");
  start(config);
  return Ok();
}
```

## Helpers

The names follow Rust, in camelCase.

| Method                   | Meaning                                              |
| ------------------------ | ---------------------------------------------------- |
| `r.unwrap()`             | The value; an `Err` here is a bug and stops the program |
| `r.expect("why")`        | Same, with your own message in the report            |
| `r.unwrapOr(fallback)`   | The value, or `fallback` on error                    |
| `r.unwrapOrElse(fn)`     | The value, or the result of `fn(error)`              |
| `r.map(fn)`              | Change the value, keep the error                     |
| `r.mapErr(fn)`           | Change the error, keep the value                     |
| `r.andThen(fn)`          | Run another step that can fail, if this one succeeded |
| `r.ok()`                 | The value as `T?`, dropping the error                |
| `r.ignore()`             | Discard the result on purpose                        |
| `Result.all(results)`    | `Ok` with every value, or the first `Err`            |

```ts
const port = parsePort(text).unwrapOr(8080);
const config = readConfig(path).expect("config was validated at startup");
const user = try lookup(id).mapErr((e) => new HttpError(404, e));
```

Optional values have three matching methods. Everything else is already
covered by `??`, `?.` and narrowing.

| Method                   | Meaning                                              |
| ------------------------ | ---------------------------------------------------- |
| `x.unwrap()`             | The value; `null` here is a bug. Same as `x!`        |
| `x.expect("why")`        | Same, with your own message in the report            |
| `x.okOr(error)`          | Turn `T?` into `Result<T, E>`, so it works with `try` |

```ts
function loadUser(id: u64): Result<User, LookupError> {
  const user = try find(id).okOr("not-found");     // find returns User?
  return Ok(user);
}
```

Rust has about forty of these methods. Jolt keeps the list short on purpose:
narrowing and `try` handle most cases, and a small set is quicker to learn.

## Callbacks

`try` returns from the function it is written in. Inside a callback that
means the callback, not the function around it. To stop at the first failure
use a loop, or collect with `Result.all`:

```ts
function parseAll(lines: string[]): Result<Line[], ParseError> {
  const out: Line[] = [];
  for (const l of lines) out.push(try parseLine(l));
  return Ok(out);
}

function parseAll(lines: string[]): Result<Line[], ParseError> {
  return Result.all(lines.map((l) => parseLine(l)));
}
```

## Cleanup

Every owned value is freed and every `[Symbol.dispose]()` runs when a scope
is left, including the early return that `try` makes.

```ts
function copy(from: string, to: string): Result<void, IoError> {
  const src = try File.open(from);
  const dst = try File.create(to);     // on Err, `src` is closed
  try dst.write(try src.readAll());    // on Err, both are closed
  return Ok();
}
```

## Errors and bugs are different things

| Kind      | Examples                                             | What happens                        |
| --------- | ---------------------------------------------------- | ----------------------------------- |
| **Error** | File missing, bad input, network down                | Returned as `Err`; the caller decides |
| **Bug**   | Index out of range, integer overflow, `!` or `unwrap()` on `null`, `unwrap()` on `Err`, failed `assert`, `panic("...")` | The program stops with a message and stack trace |

Bugs cannot be caught. A program that has hit one is in a state its author
did not plan for, and carrying on is how memory-safe programs still corrupt
data.

## `T?` or `Result`

- Return `T?` when "nothing there" is a normal answer: `map.get(key)`,
  `items.find(...)`.
- Return `Result` when the operation failed and the caller needs to know why.

## Open questions

- **`try` on `T?`.** Whether `try find(id)` may return `null` early from a
  function that returns an optional, as Rust's `?` does for `Option`.
- **Bug isolation.** Whether a server may confine a bug to one task and keep
  serving, instead of stopping the whole program.
- **Adding context.** A standard way to wrap an error with "while doing X"
  as it passes up.
