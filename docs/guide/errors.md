# Errors in Jolt

Jolt has no exceptions. A function that can fail says so in its return type
with `Result<T, E>`, and the caller deals with it using one of two words:

- **`try`**: it failed? Pass the error up to my caller.
- **`catch`**: it failed? Do this instead.

Those two words are the whole error syntax.

## Returning a result

```ts
class ParseError implements Error {
  constructor(public message: string, public line: number) {}
}

function parseConfig(text: string): Result<Config, ParseError> {
  if (text === "") return Err(new ParseError("empty file", 1));
  ...
  return Ok(config);
}
```

`Ok(value)` is success and `Err(error)` is failure. Each takes its type from
the place it goes to: the result type of the function, or the type a
variable is written with. Where nothing says which `Result` it is, as in
`const r = Ok(1)`, that is a compile error. A result that holds no value is
a `Result<void, E>`, and is made with `Ok()`.

## `try`: pass the error up

`try` in front of a call means: if it failed, return that error from the
current function now; otherwise give me the value.

```ts
function readConfig(path: string): Result<Config, IoError | ParseError> {
  const text = try fs.readText(path);
  const config = try parseConfig(text);
  return Ok(config);
}
```

- **Only in functions that return `Result`.** The error being passed up must
  fit the function's error type: it is that type, or one of the types of
  that union. The result type of such a function is written out.
- **`try` reads like `await`.** It covers the call to its right with
  everything chained onto it, and stops at the next operator:
  `try f().g()` checks the result of `g()`, and `try a() + b()` is
  `(try a()) + b()`. It checks that one result; a call inside the arguments
  needs its own `try`.
- **Errors combine as unions.** `IoError` and `ParseError` both fit
  `IoError | ParseError`, so there is nothing to convert.
- **With `await`**: `const res = try await client.get(url);` The promise
  is awaited first, and `try` checks the `Result` or optional it gives.
  `try` in front of the promise itself is a compile error that says to add
  `await`.
- **With optionals (`T?`)**: inside a function that returns `U?` (or
  `Promise<U?>`), `try` unwraps a `T?` and returns `null` early if it is
  absent:

  ```ts
  function userEmail(users: Map<string, User>, id: string): string? {
    const user = try users.get(id);
    return user.email;
  }
  ```

  `try` on `T?` only works in functions that return an optional, and `try`
  on `Result` only works in functions that return `Result`, so `null` and
  `Err` never mix silently.

## `catch`: deal with it here

`catch` goes after a call. What follows it is used only if the call failed.

**A fallback value:**

```ts
const port = parsePort(text) catch 8080;
```

**A block that handles the error and leaves:**

```ts
function main(): void {
  const config = readConfig("app.conf") catch (e) {
    console.error(`cannot start: ${e.message}`);
    return;
  };
  start(config);
}
```

**An arrow that works out a fallback:**

```ts
const port = parsePort(text) catch (e) => {
  console.warn(`bad port (${e.message}), using 8080`);
  return 8080;
};
```

In every case the variable holds the plain value afterwards. There is no
`.ok` to check and no `.value` to read.

- **`e` has the exact error type**, here `IoError | ParseError`.
- **A block must leave**: `return`, `break`, `continue` or `panic(...)`.
  Otherwise there would be no value for the variable. The exception is a
  call that returns nothing, where there is no value to supply.
- **An arrow gives the value.** As in any arrow function, `return` inside it
  returns from the arrow, not from the function around it. It is written
  `(e) =>`, with one name and no types: `e` has the error type, and what the
  arrow returns has the type of the value.
- **The error is the handler's own.** A block or an arrow can keep `e` in a
  variable or a field, or return it. An object from around an arrow is only
  borrowed by it, so the arrow returns a copy of one, as in
  `catch (e) => guest.clone()`.
- **An arrow that only stops the program gives no value**:
  `catch (e) => panic(e.message)`.

These rules decide how `catch` is read, so no line has two meanings:

- **`catch` applies to the call on its left**, including its `await`:
  `await fetchUser(id) catch guest` handles the awaited result. Without
  the `await` there is a promise and no `Result` yet, which is a compile
  error that says to add it.
- **`catch {` always starts a block.** For an empty object as the fallback,
  write `catch ({})`.
- **`catch (e) =>` is always the handler.** For a fallback that is itself a
  function, wrap it: `catch ((x) => x)`.
- **The fallback is one value, not a longer expression.** A literal, a name,
  `a.b`, a call, `-1` or `await x` all work. Anything joined with an
  operator needs brackets: `f() catch 0 + 1` is `(f() catch 0) + 1`.
- **`catch (e) { ... }` and `catch (e) => { ... }` differ in what `return`
  does.** In the block it returns from the function around it. In the arrow
  it gives the fallback value.

`try` and `catch` on the same call is a compile error, since `catch` already
handled it.

### The same forms cover the other cases

Stop the program with a message when a failure is impossible:

```ts
const config = readConfig(path) catch panic("config was validated at startup");
```

Ignore a failure explicitly with an empty block:

```ts
removeFile(tempPath) catch {};
```

### Telling errors apart

Inside the block, narrow `e` the usual way:

```ts
const config = readConfig("app.conf") catch (e) {
  if (e instanceof ParseError) {
    console.error(`line ${e.line}: ${e.message}`);
  } else {
    console.error(`cannot read config: ${e.message}`);
  }
  return;
};
```

The error type can be any type. For simple cases a string union is enough,
and `switch` checks that every case is covered:

```ts
type LookupError = "not-found" | "denied";

function lookup(id: u64): Result<User, LookupError> { ... }

const user = lookup(42) catch (e) {
  switch (e) {
    case "not-found": return showSignup();
    case "denied":    return showLogin();
  }
};
```

## A result cannot be ignored

Calling a function that returns `Result` and doing nothing with it is a
compile error. The fix is always `try` or `catch`:

```ts
fs.remove(path);              // error: this can fail; add `try` or `catch`
try fs.remove(path);
fs.remove(path) catch {};
```

## `main`

`main` may return a `Result<void, E>`. An `Err` from `main` prints `error:`
and the error to the error output, as `console.error` writes it, and the
program ends with exit code 1:

```ts
function main(): Result<void, IoError | ParseError> {
  const config = try readConfig("app.conf");
  start(config);
  return Ok();
}
```

## Callbacks

`try` returns from the function it is written in. Inside a callback that
means the callback, not the function around it. To stop at the first
failure, use a loop:

```ts
function parseAll(lines: string[]): Result<Line[], ParseError> {
  const out: Line[] = [];
  for (const l of lines) out.push(try parseLine(l));
  return Ok(out);
}
```

## Cleanup

Every owned value is freed and every `[Symbol.dispose]()` runs when a scope
is left, including the early return that `try` makes.

```ts
function copy(from: string, to: string): Result<void, IoError> {
  const src = try File.open(from);
  const dst = try File.create(to);
  try dst.write(try src.readAll());
  return Ok();
}
```

## Errors and bugs are different things

| Kind      | Examples                                             | What happens                        |
| --------- | ---------------------------------------------------- | ----------------------------------- |
| **Error** | File missing, bad input, network down                | Returned as `Err`; the caller decides |
| **Bug**   | Index out of range, integer overflow, `!` on `null`, running out of stack, failed `assert`, `panic("...")` | The program stops with a message and stack trace |

Bugs cannot be caught with `catch`. A task that has hit one is in a state its
author did not plan for, and carrying on inside it is how memory-safe
programs still corrupt data.

The message names the bug and the place in the code, in the form the
compiler's own messages have. It goes to the error output, and the program
ends with exit code 70:

```text
bug[integer-overflow]: `+` gave a number that does not fit in a `u8`
 --> src/main.jt:4:3
```

### Containing a bug to one task

A server should not go down because one request hit a bug. `isolate` runs a
function, plain or `async`, as its own task and, if that task hits a bug,
reports it to the caller as an ordinary error. This follows Erlang's "let it
crash".

```ts
async function serveOne(conn: Connection): Promise<void> {
  const r = await isolate(() => handle(conn));
  if (!r.ok) console.error(`request failed: ${r.error.message}`);
}

async function serve(listener: Listener): Promise<void> {
  const requests = new TaskGroup();
  for await (const conn of listener) requests.add(serveOne(conn));
}
```

Each connection gets its own task, so a slow request does not hold up the
others. `TaskGroup` is described in [concurrency](concurrency.md). The
closure gives `conn` to `handle`, so `conn` moves into the isolated task;
`isolate` calls its function once, which is what allows that.

- The failed task is stopped and everything it owned is freed and disposed.
- **The function given to `isolate` may own values and read borrowed ones. It
  may not change a value it borrowed.** If it could, a bug halfway through
  would leave that value half-changed in the hands of the caller. State that
  must be changed from inside goes in a `Shared`, which the next point
  protects.
- A `Shared` value the task was in the middle of updating is marked damaged,
  and later access to it is itself a bug, so half-finished changes are never
  read.
- Without `isolate`, a bug stops the whole program.

## `T?` or `Result`

- Return `T?` when "nothing there" is a normal answer: `map.get(key)`,
  `items.find(...)`. Use `??`, `?.`, `!`, and `try` on it.
- Return `Result` when the operation failed and the caller needs to know why.
  Use `try` and `catch` on it.

## Keeping a result for later

`Result` is an ordinary union with an `ok` field, so a result can be stored
and checked by hand when that is what you need, for example when collecting
the outcome of many tasks:

```ts
const r = await upload(path);
if (r.ok) uploaded += 1;
```

## Open questions

- **Adding context.** A standard way to wrap an error with "while doing X"
  as it passes up.
