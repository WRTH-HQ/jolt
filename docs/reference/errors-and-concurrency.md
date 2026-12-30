# Errors & Concurrency

Jolt uses explicit `Result<T, E>` values for recoverable errors (no exceptions or stack unwinding) and structured, race-free lightweight tasks for multi-core concurrency.

## Recoverable errors: `Result<T, E>`

### `Result<T, E>`, `Ok`, `Err`, and `Error`

| Symbol | Type / Structure | Purpose |
| --- | --- | --- |
| `Result<T, E>` | Discriminated union `{ ok: true; value: T } \| { ok: false; error: E }` | Explicit return type for fallible operations |
| `Ok(value)` | Constructs `Result<T, E>` | Success variant (`Ok()` for `Result<void, E>`); full type inferred from context |
| `Err(error)` | Constructs `Result<T, E>` | Failure variant; full type inferred from context |
| `Error` | `interface Error { readonly message: string; }` | Built-in prelude interface implemented by all stdlib error classes |

- Ignoring a `Result<T, E>` return value is a compile error. Every `Result` must be unwrapped with `try`, handled with `catch`, returned, or inspected via `.ok`.
- Writing `const r = Ok(1)` without an expected `Result<T, E>` type from context is a compile error.
- `main` may return `Result<void, E>` (or `Promise<Result<void, E>>`). Returning `Err(e)` prints `error: ...` to stderr and exits with code `1`.

### Error propagation: `try`

`try expr` unwraps `Ok(v)` to `v` or immediately returns `Err(e)` from the enclosing function (running scope-exit cleanups `[Symbol.dispose]()` in reverse order).

- **Error compatibility:** The error type of `expr` must fit the enclosing function's return error type (exact match, union member, or interface such as `Error`). The enclosing function must declare an explicit return type.
- **Precedence:** Binds like `await`, covering the expression and chained calls/fields to its right, stopping at binary operators (`try a() + b()` means `(try a()) + b()`).
- **Combined with `await`:** Write `try await expr` (`await` resolves `Promise<Result<T, E>>` first; `try` then unwraps `Result`).
- **On optionals (`T?`):** Inside a function returning `U?` or `Promise<U?>`, `try expr` unwraps `T?` or returns `null` early. `Result` and `T?` propagation never mix in the same function.
- **Scope:** `try` always returns from the immediately enclosing function or closure.

### Error handling: `catch`

`expr catch ...` unwraps `Ok(v)` to `v` and runs the handler only on `Err(e)`. Using both `try` and `catch` on the same call is a compile error.

| Form | Syntax | Behavior |
| --- | --- | --- |
| Fallback value | `expr catch defaultVal` | Substitutes a single value expression of type `T`; parenthesize binary expressions, empty objects `({})`, or closures `((x) => x)` |
| Early-exit block | `expr catch (e) { ... return; }` | Handles `e` and exits enclosing scope via `return`, `break`, `continue`, or `panic(...)` |
| Void ignore block | `voidRes() catch {}` | Explicitly discards `Result<void, E>` failure (block need not diverge) |
| Fallback arrow | `expr catch (e) => { ... return fallback; }` | Computes a fallback value of type `T` (`return` yields the fallback value); may also diverge (`panic`) |

Inside a `catch` block or arrow, `e` has the exact error type `E` and is owned by the handler. Narrow class error unions with `instanceof` and literal unions with `switch`.

```ts
function parsePort(text: string): Result<u16, string> {
  const n = u16.parse(text);
  if (n === null) {
    return Err(`invalid port: ${text}`);
  }
  return Ok(n);
}

function loadPort(raw: string): u16 {
  return parsePort(raw) catch (e) => {
    console.warn(e);
    return 8080;
  };
}
```

### Runtime bugs vs errors

| Category | Triggers | Behavior |
| --- | --- | --- |
| Recoverable error | `Err(e)` from fallible functions | Checked at compile time; handled via `try`, `catch`, or `.ok` |
| Programming bug | Out-of-bounds index, integer overflow (debug/test), `!` on `null`, `panic(...)`, shift `>=` bit width, deadlock (`stuck`), re-entrant `Shared` lock (`shared-in-use`) | Aborts task or terminates process with diagnostic and exit code `70` (set `JOLT_BACKTRACE=1` for stack trace); cannot be caught with `catch` |

### Isolated tasks (`isolate`)

`isolate(fn)` executes a synchronous or `async` closure inside an isolated task and converts any runtime bug into a `Result<T, CrashError>` (returning `Err(e)` instead of terminating the process).

```ts
async function handleSafe(req: string): Promise<void> {
  const res = await isolate(() => req.byteLength);
  if (!res.ok) {
    console.error(`task crashed: ${res.error.message}`);
  }
}
```

- When an isolated task hits a bug, all values it owns are freed and disposed (`[Symbol.dispose]()` runs).
- An isolated closure may own values or read borrowed values, but cannot mutate borrowed values. Shared mutable state must go through `Shared<T>`, which marks the cell poisoned if a task fails mid-`update`.

## Tasks, `async`/`await`, `spawn`, and `blocking`

Tasks are stackless state machines scheduled across all CPU cores by the runtime (worker threads launch lazily on the first suspension point in `main`).

### `async`, `await`, and `Promise<T>`

- Calling an `async` function or `async` closure starts a task eagerly up to its first `await` and returns `Promise<T>`.
- `await` suspends the current task until the `Promise<T>` completes and consumes the promise. `await` is valid only inside `async` functions/closures. There is no `.then()`.
- Inside an `async` function returning `Promise<T>`, `return` returns `T` (delegate to another async call with `return await other()`).
- An `async` function always returns an owned value (never a borrow).
- `Promise<T>` is single-owner, cannot be printed or compared with `===`, and **must be used** (awaited, returned, or stored) on every path. Discarding a `Promise<T>` is a compile error.
- Dropping an owned `Promise<T>` cancels its task at its next `await`, cleans up all owned resources in reverse declaration order, and waits until cancellation completes before continuing (except when a task drops its own promise).

### `spawn`

`spawn(fn)` queues a synchronous or `async` zero-argument closure onto the multi-core task scheduler immediately and returns `Promise<T>` (flattening `Promise<T>` if `fn` is `async`).

- A spawned synchronous closure has no `await` points: if dropped before a worker picks it up, it never runs; once started, cancellation waits until it returns.

### `blocking`

`blocking(fn)` runs a synchronous zero-argument closure on a separate bounded OS thread pool (up to 64 threads, grown on demand and retired when idle) so blocking syscalls or C FFI never stall async scheduler workers.

- Passing an `async` function or closure returning a `Promise` to `blocking` is a compile error.
- Follows the same ownership, borrowing, and cancellation rules as `spawn`.

### Task combinators

| Combinator | Signature / Usage | Behavior |
| --- | --- | --- |
| `Promise.all` | `await Promise.all([p1, p2])` or `await Promise.all(arr)` | Awaits all tasks; if elements return `Result`, cancels remaining tasks on first `Err` and returns that `Err` |
| `Promise.allSettled` | `await Promise.allSettled(tasks)` | Awaits every task to completion and returns all results |
| `Promise.race` | `await Promise.race(tasks)` | Returns the first completed result (earliest index wins ties) and cancels all other tasks; empty array traps with `empty-race` |
| `Time.timeout` | `await Time.timeout(ms, task)` (`std/time`) | Returns `Result<T, TimeoutError>`, cancelling `task` if the deadline expires |

Individual promises cannot be indexed out of a `Promise<T>[]` array; pass the whole array to `Promise.all`, `Promise.allSettled`, or `Promise.race`.

## Data-race prevention rules

1. **Scoped task borrows (Rule A):** A task may borrow from its caller only when its `Promise` is a temporary inside the `await` expression that created it (`await f(x)`, `await Promise.all([f(x), g(y)])`, `await Promise.all(items.map((x) => f(x)))`, `await Time.timeout(ms, f(x))`, `await spawn(() => ...)`). Any promise bound to a variable, returned, or stored takes ownership (moves objects and mutable captures).
2. **No concurrent mutation (Rule B):** Tasks executing concurrently (such as within one `Promise.all`, `Promise.allSettled`, or `Promise.race`) may share read-only borrows of the same value, but no task may mutate or move a value borrowed by another concurrent task (`changed-by-tasks` compile error). This applies equally to `mut` closures.

## `Channel<T>`

A bounded, multi-producer multi-consumer (MPMC) typed queue that transfers ownership of sent values between tasks. Handles are `Copy` (atomic refcounted); the channel and any remaining buffered items are freed when the last handle drops.

| Member | Signature / Behavior |
| --- | --- |
| `new Channel<T>(capacity?)` | Creates a bounded channel (default capacity `1`; capacity `< 1` traps with `invalid-count`). `Channel<T?>`, channels of disposables, promises, functions, or views are disallowed |
| `send(own value)` | Returns `Promise<void>`; moves `value` into the channel, suspending if full. Sending on a closed channel traps with `closed-channel` |
| `receive()` | Returns `Promise<T?>`; returns next item or `null` when closed and empty. Cancelling a `receive()` never drops a value (if already dequeued, it is returned to the channel) |
| `sendNow(own value)` | Non-blocking; returns `Result<void, "full" \| "closed">` (drops unsent value on `Err`) |
| `receiveNow()` | Non-blocking; returns `Result<T, "empty" \| "closed">` |
| `close()` | Closes the channel; traps (`closed-channel`) if a sender is currently waiting to send |
| `for await (const v of ch)` | Receives owned values until the channel is closed and drained |

## `Shared<T>` and `Weak<T>`

`Shared<T>` wraps an owned object or array in a single reference-counted, read-write locked cell safe to access from any task. Handles are `Copy`.

| Member | Behavior |
| --- | --- |
| `new Shared(own value)` | Moves an object or array into a shared cell (wrap primitives in an object, e.g. `new Shared({ count: 0 })`) |
| `read(fn)` | Acquires shared read lock for the duration of synchronous inline callback `fn`; callback cannot mutate the value, cannot be `async`, and must return an owned value (e.g. primitive or `.clone()`) |
| `update(fn)` | Acquires exclusive write lock for the duration of synchronous inline callback `fn`; callback cannot be `async` and must return an owned value |
| `weak()` | Returns a `Weak<T>` non-owning handle that does not prevent deallocation (breaks reference cycles) |
| `weak.deref()` | Returns `Shared<T>?` (`null` once all strong `Shared<T>` handles have been dropped) |

- Calling `read` or `update` on a `Shared<T>` while the same task already holds its lock traps with `shared-in-use`.
- If an `isolate` task crashes inside `update`, the cell is marked poisoned.

## `TaskGroup`

`TaskGroup` owns a dynamic set of fire-and-collect tasks (`Promise<void>`), freeing completed tasks incrementally and cancelling all remaining tasks when dropped.

| Member | Behavior |
| --- | --- |
| `new TaskGroup()` | Creates a group bound to a single `const` owner (cannot be moved, passed, stored, or aliased) |
| `add(task: Promise<void>)` | Adds a void task to the group (fallible tasks must handle their own `Result`) |
| `await group.join()` | Waits until all tasks currently in the group complete |

```ts
async function runAll(items: string[]): Promise<void> {
  const group = new TaskGroup();
  for (const item of items) {
    group.add(spawn(() => {
      console.log(item);
    }));
  }
  await group.join();
}
```
