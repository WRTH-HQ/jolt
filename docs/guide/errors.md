# Errors in Jolt

Jolt has no exceptions and no runtime stack unwinding. Instead, functions that can fail make failure explicit in their return type using `Result<T, E>`, and callers handle failures with two keywords:

- **`try`**: if the call failed, return the error immediately to the caller.
- **`catch`**: if the call failed, handle the error or substitute a fallback value here.

## Returning a `Result`

`Ok(value)` constructs a successful result and `Err(error)` constructs a failed result. A function that returns no value on success uses `Result<void, E>` and returns `Ok()`:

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

`Ok(...)` and `Err(...)` infer their full `Result<T, E>` type from context (the function return type or a variable type annotation). Writing `const r = Ok(1)` with no expected `Result` type is a compile error.

## The built-in `Error` interface

Every standard library error (`IoError`, `JsonError`, `HttpError`, `ProcessError`, `NetError`, `CryptoError`, `RegexError`, `CliError`, `BigIntError`, `DateTimeError`, `Utf8Error`, `TimeoutError`, `CompressError`, and `CrashError`) satisfies the built-in `Error` interface in the global prelude (`interface Error { readonly message: string; }`).

When a function calls multiple fallible modules and does not need to distinguish concrete error fields, use `Result<T, Error>` so you never have to import or list every error class:

```ts
import { Fs } from "std/fs";
import { Json } from "std/json";

type Config = { host: string; port: number };

function loadConfig(path: string): Result<Config, Error> {
  const raw = try Fs.readText(path);
  const cfg = try Json.parse<Config>(raw);
  return Ok(cfg);
}
```

Use concrete error types (`Result<T, IoError | ParseError>`) whenever callers need to inspect specific fields (`e.kind`, `e.offset`) or narrow with `instanceof`.

## Propagating errors with `try`

Placing `try` in front of a `Result` expression unwraps `Ok(value)` or returns `Err(error)` immediately from the enclosing function:

```ts
function readConfig(path: string): Result<Config, IoError | ParseError> {
  const text = try fs.readText(path);
  const config = try parseConfig(text);
  return Ok(config);
}
```

### Rules for `try`

- **Return type requirement.** Inside a `Result`-returning function, the error type of the `try` expression must fit the function's return error type (the exact type, a member of a union such as `IoError | ParseError`, or an interface such as `Error`). The function's return type must be written explicitly.
- **Precedence.** `try` binds like `await`: it covers the call to its right and any chained property or method accesses, stopping at binary operators (`try f().g()` checks `g()`, while `try a() + b()` means `(try a()) + b()`). A fallible call passed as an argument needs its own `try`.
- **With `await`.** Write `try await client.get(url)`: `await` resolves the `Promise` first, and `try` unwraps the resulting `Result` (or optional). Writing `try` directly on a `Promise` is a compile error.

### Using `try` on optionals (`T?`)

Inside a function that returns an optional (`U?` or `Promise<U?>`), `try` unwraps a `T?` value or returns `null` early if it is `null`:

```ts
function userEmail(users: Map<string, User>, id: string): string? {
  const user = try users.get(id);
  return user.email;
}
```

`try` on `T?` works only in optional-returning functions, and `try` on `Result` works only in `Result`-returning functions, so `null` and `Err` never mix silently.

## Handling errors with `catch`

`catch` follows a `Result` expression and runs only when the result is `Err`. After `catch`, the variable holds the unwrapped value `T` directly.

### Fallback value

Supply a single fallback expression of type `T`:

```ts
const port = parsePort(text) catch 8080;
```

The fallback is a single value expression (a literal, variable, field access, call, `-1`, or `await x`). Binary expressions need parentheses: `f() catch 0 + 1` parses as `(f() catch 0) + 1`. Wrap an empty object literal as `catch ({})` and a fallback function value as `catch ((x) => x)`.

### Early-exit block

Handle the error and leave the enclosing scope with `return`, `break`, `continue`, or `panic(...)`:

```ts
function main(): void {
  const config = readConfig("app.conf") catch (e) {
    console.error(`cannot start: ${e.message}`);
    return;
  };
  start(config);
}
```

When the fallible call returns `Result<void, E>`, no value needs to be supplied, so the block may finish without exiting early. An empty block ignores a void failure explicitly:

```ts
removeFile(tempPath) catch {};
```

### Fallback arrow

Compute a fallback value using an arrow `(e) => ...`, where `return` returns the fallback value rather than leaving the enclosing function:

```ts
const port = parsePort(text) catch (e) => {
  console.warn(`bad port (${e.message}), using 8080`);
  return 8080;
};
```

The error parameter `e` receives the exact error type (`IoError | ParseError`) and is owned by the handler block or arrow. An arrow may also diverge directly (`catch (e) => panic(e.message)`), or a plain fallback may stop the program (`catch panic("validated at startup")`).

`catch` applies to the call on its left including `await` (`await fetchUser(id) catch guest`). Using both `try` and `catch` on the same call is a compile error.

### Telling errors apart

Inside a `catch` block or arrow, narrow `e` with `instanceof` for class errors or `switch` for string/union errors:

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

## Results cannot be ignored

Calling a function that returns `Result` and discarding it is a compile error. Always handle it with `try` or `catch`:

```ts
fs.remove(path);              // error: this can fail; add `try` or `catch`
try fs.remove(path);
fs.remove(path) catch {};
```

## `main`, callbacks, and cleanup

### Returning `Result` from `main`

`main` may return `Result<void, E>`. Returning `Err(e)` prints `error:` and the error to standard error and exits with status 1:

```ts
function main(): Result<void, IoError | ParseError> {
  const config = try readConfig("app.conf");
  start(config);
  return Ok();
}
```

### Callbacks

`try` returns from the immediately enclosing function. Inside a callback, it returns from the callback, not the outer function. When processing a collection and stopping on the first failure, use a loop:

```ts
function parseAll(lines: string[]): Result<Line[], ParseError> {
  const out: Line[] = [];
  for (const l of lines) out.push(try parseLine(l));
  return Ok(out);
}
```

### Automatic cleanup on early return

Owned values are freed and `[Symbol.dispose]()` runs on every scope exit, including early returns from `try`:

```ts
function copy(from: string, to: string): Result<void, IoError> {
  const src = try File.open(from);
  const dst = try File.create(to);
  try dst.write(try src.readAll());
  return Ok();
}
```

## Errors vs bugs

Jolt separates recoverable runtime errors from programming bugs:

| Kind | Examples | Behavior |
| --- | --- | --- |
| **Error** | Missing file, malformed input, network failure | Returned as `Err(e)`; caller handles it with `try` or `catch` |
| **Bug** | Out-of-bounds index, integer overflow, `!` on `null`, failed `assert`, `panic(...)` | Terminates the task or program with a diagnostic and exit code 70 |

Bugs cannot be caught with `catch` because continuing after a broken invariant risks corrupting state:

```text
bug[integer-overflow]: `+` gave a number that does not fit in a `u8`
 --> src/main.jt:4:3
```

### Containing a bug to one task with `isolate`

In a long-running service, a bug while handling one request should not crash unrelated requests. `isolate` runs a synchronous or `async` function inside an isolated task and converts any runtime bug into a `Result` error for the caller:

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

When an isolated task hits a bug, everything it owned is freed and disposed. To prevent half-written state from leaking to the caller, an isolated closure may own values or read borrowed values, but cannot mutate borrowed values; shared mutable state goes through `Shared<T>`, which marks the cell poisoned if a task fails mid-update.

## Choosing between `T?`, `Result`, and inspecting `.ok`

- Return `T?` when absence is a normal outcome (`map.get(key)`, `items.find(...)`), and use `??`, `?.`, `!`, or `try`.
- Return `Result<T, E>` when an operation fails and the caller needs to know why, and use `try` or `catch`.
- Because `Result` is a discriminated union with an `ok` field, you can also store a `Result` and inspect `.ok` directly when collecting results from multiple tasks:

```ts
const r = await upload(path);
if (r.ok) uploaded += 1;
```
