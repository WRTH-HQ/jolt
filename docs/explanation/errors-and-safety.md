# Errors and Safety

Every program eventually meets the real world: files go missing, network peers disconnect mid-response, configuration files contain typos, and sometimes the programmer writes a bug such as indexing past the end of an array. How a language separates these situations shapes both reliability and how easy code is to read months later.

Jolt's safety design rests on three connected choices:

1. **Recoverable errors are ordinary return values (`Result<T, E>`), not thrown exceptions.**
2. **Programming bugs stop the offending task instead of limping along with corrupted state.**
3. **Absence has exactly one representation (`null`, written `T?`), never split across `null` and `undefined`.**

## Why Jolt has no exceptions

In languages with exceptions (like JavaScript, TypeScript, Python, and Java), any function call might silently jump out of the current block and unwind the call stack until some distant `try { ... } catch (e)` catches it. That creates three persistent problems in systems software:

- **Invisible control flow.** Looking at `const cfg = loadConfig(path)`, you cannot tell from the type signature whether it can fail or which failures callers are expected to recover from.
- **Forgotten error paths.** Because catching is optional, a missing handler only shows up in production when an unhandled exception tears down the whole process.
- **Runtime unwinding cost.** Supporting exceptions across native frames requires unwind tables and runtime unwinding machinery even in programs that want predictable latency or freestanding binaries with no runtime at all.

Jolt removes `throw` and runtime stack unwinding altogether. A function that can fail declares that fact right in its return type with `Result<T, E>`, returning `Ok(value)` on success or `Err(error)` on failure. Both `Result`, `Ok`, `Err`, and the built-in `Error` interface (`interface Error { readonly message: string; }`) live in the global prelude, so you never have to import them.

## Making error paths visible with `try` and `catch`

Returning error values only stays ergonomic if propagating and handling them takes minimal ceremony. Jolt provides two focused keywords that turn `Result<T, E>` into readable linear code.

### Propagating upward with `try`

Placing `try` in front of a `Result` expression unwraps `Ok(value)` or returns `Err(error)` immediately from the enclosing function:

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

Every standard library error (`IoError`, `JsonError`, `HttpError`, `NetError`, `ProcessError`, `CryptoError`, `RegexError`, `CliError`, `BigIntError`, `DateTimeError`, `Utf8Error`, `TimeoutError`, `CompressError`, and `CrashError`) implements the built-in `Error` interface. That gives you a clean spectrum of precision:

- Use `Result<T, Error>` when a function combines several fallible modules and callers only need a human-readable message.
- Use a concrete union such as `Result<Config, IoError | ParseError>` when callers need to inspect specific fields (`e.line`, `e.kind`) or narrow with `instanceof` or `switch`.

When combining asynchronous code with fallible calls, write `try await client.get(url)`: `await` resolves the `Promise` first, and `try` unwraps the resulting `Result`. Because `try` returns from the immediately enclosing function (and owned values run `[Symbol.dispose]()` on every scope exit), early returns automatically close open files and sockets without nested `finally` blocks.

### Recovering locally with `catch`

When you want to handle an error right where it happens instead of passing it up, attach `catch` to the `Result` expression. It comes in three compact forms:

- **Fallback value** for simple defaults: `const port = parsePort(text) catch 8080;`
- **Early-exit block** when failure leaves the enclosing function or loop:

```ts
function startServer(path: string): void {
  const config = loadConfig(path) catch (e) {
    console.error(`cannot start: ${e.message}`);
    return;
  };
  console.log(`listening on ${config.host}:${config.port}`);
}
```

- **Fallback arrow** when computing a replacement value takes multiple lines (here `return` produces the fallback value rather than exiting the outer function):

```ts
function pickPort(text: string): number {
  return parsePort(text) catch (e) => {
    console.warn(`bad port (${e.message}), falling back to 8080`);
    return 8080;
  };
}
```

Crucially, **ignoring a `Result` is a compile error**. Calling `Fs.remove(path)` without `try` or `catch` does not compile. If you genuinely do not care whether removing a temporary file failed, you say so explicitly with `Fs.remove(path) catch {}`. Even `main()` can return `Result<void, E>`, printing `error:` to standard error and exiting with code 1 on `Err`.

## Recoverable errors vs programming bugs

Not every failure belongs in a `Result`. If `items[i]` returned `Result<T, BoundsError>` and `a + b` returned `Result<i32, OverflowError>`, every arithmetic expression and array lookup would drown in `try` annotations, and callers could rarely do anything sensible with a violated invariant anyway.

Jolt draws a sharp line between **recoverable errors** and **programming bugs**:

| Category | Examples | What happens |
| --- | --- | --- |
| **Recoverable error** | Missing file, bad JSON, refused connection, timeout | Returned as `Err(e)`; compiler forces handling via `try` or `catch` |
| **Programming bug** | Out-of-bounds index, integer overflow in debug/test, `!` on `null`, failed `assert`, `panic(...)`, division by integer zero | Stops the task or program immediately with a diagnostic and exit code 70 |

Bugs cannot be intercepted by `catch`. If an index is out of bounds or an integer overflowed unexpectedly, an assumption in the program has already broken; continuing past it risks writing corrupt data to disk or leaking memory invariants. Stopping loudly at the exact file, line, and column turns silent corruption into a reproducible defect:

```text
bug[integer-overflow]: `+` gave a number that does not fit in a `u8`
 --> src/main.jt:4:3
```

When overflow or missing indices are expected parts of your algorithm rather than bugs, Jolt provides explicit safe operations: `items.at(i)` returns `T?` instead of trapping, and `safe.add`, `wrap.add`, and `clamp.add` from `std/math` make integer overflow behavior explicit in all build modes.

## Containing crashes with task isolation

Stopping the whole process on a bug is the right default for a CLI tool or batch job, where corrupt output is worse than exiting early. Long-running network servers face a different reality: if one malformed edge case triggers a bug while serving a single HTTP request, crashing the entire server drops thousands of healthy connections at once.

Inspired by Erlang's process isolation, Jolt provides `isolate(...)`. Running a synchronous or `async` closure inside `isolate` places a crash boundary around that task and converts any runtime bug (out-of-bounds index, overflow, assertion failure, `panic`) into a `Result<T, CrashError>` for the supervisor:

```ts
async function serveOne(conn: Connection): Promise<void> {
  const r = await isolate(() => handle(conn));
  if (!r.ok) {
    console.error(`request crashed: ${r.error.message}`);
  }
}
```

Isolation only works safely if a crashing task cannot leave half-written data behind for healthy tasks to read. Jolt's ownership system enforces that boundary at compile time:

- An isolated closure may **own** values moved into it or **read** borrowed values, but it cannot hold a `mut` borrow of anything outside the boundary.
- When the isolated task hits a bug, every resource it owned is deterministically freed and disposed (closing sockets and files cleanly).
- Any shared mutable state across the boundary must go through `Shared<T>`. If a task crashes while holding an `update` lock on a `Shared<T>`, the runtime marks that cell **poisoned** so other tasks do not silently read a half-mutated object.

This lets services keep the fail-fast rigor of bug traps while staying resilient under load.

## Why there is only one absent value: `null`

JavaScript has two ways to mean "nothing here": `null` and `undefined`. That split creates an endless stream of edge cases (`typeof null === "object"`, omitted fields behaving differently from `null` fields, `arr[999]` silently returning `undefined` instead of flagging an out-of-bounds access, and JSON losing `undefined`).

Jolt eliminates `undefined` completely. **`null` is the single absent value**, and every variable must be initialized before it is read. A value that might be absent is written `T?` (shorthand for `T | null`):

- **Safe by construction:** You cannot read a property or call a method on a `T?` until you narrow it (`if (user !== null)`, `if (user)`), chain safely (`user?.name`), supply a default (`user?.name ?? "guest"`), or explicitly assert with `user!` (which traps at run time if `null`).
- **One rule for omission:** Omitting an optional field in an object literal or omitting a trailing optional argument produces `null`. Default parameters and object spreads treat `null` as absent, so there is never a difference between "omitted" and "explicitly absent".
- **No ambiguous nesting:** Nested optionals (`T??`), `Map<K, V?>`, and `Channel<T?>` are compile errors. If `map.get(k)` or `channel.receive()` returns `null`, it unambiguously means "key not found" or "channel closed", never "found a stored `null`".
- **Zero-cost layout:** For strings, arrays, heap boxes, and handles, the compiler reuses the null pointer representation (zero-niche layout), so `T?` adds zero extra bytes. Inline numbers and structs add a single tag byte.
- **No silent stringification:** `null` prints as `null` in `console.log`, but template strings (`${name}`) and `+` reject `T?` at compile time so `"hello null"` never slips into user-facing output by accident.

### Keeping `T?` and `Result<T, E>` distinct

Choosing between `T?` and `Result<T, E>` follows a simple rule of thumb:

- Use **`T?`** when absence is an ordinary outcome and there is only one reason a value might not be there (`map.get(key)`, `items.find(...)`, `i32.parse(text)`).
- Use **`Result<T, E>`** when an operation can fail for reasons the caller may need to report or branch on (`Fs.readText`, `Json.parse`, `Http.fetch`).

Jolt also supports `try` on `T?` inside functions returning `U?` (or `Promise<U?>`):

```ts
function userEmail(users: Map<string, User>, id: string): string? {
  const user = try users.get(id);
  return user.email;
}
```

Because `try` on `T?` only works inside optional-returning functions and `try` on `Result` only works inside `Result`-returning functions, absence and failure never blur together silently.

For the full grammar and API details of `Result`, `try`, `catch`, and `isolate`, see [Reference: Errors and Concurrency](../reference/errors-and-concurrency.md) and [Files, JSON, and CLI](../how-to/files-json-and-cli.md).
