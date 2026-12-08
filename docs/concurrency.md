# Shared state, async and threads

Status: design sketch. Nothing here is implemented yet.

Jolt keeps `async`, `await` and `Promise`. Async code runs on a pool of
threads that ships with the standard library, so work passed to `Promise.all`
can run at the same time on different cores. The ownership rules are what
make that safe: two tasks can never change the same memory at once.

## `async` and `await`

```ts
type Price = Result<number, HttpError>;

async function fetchPrice(client: HttpClient, sku: string): Promise<Price> {
  const res = try await client.get(`/price/${sku}`);
  const body = try res.json<{ amount: number }>();
  return Ok(body.amount);
}

async function quote(client: HttpClient, a: string, b: string): Promise<Price> {
  const [x, y] = try await Promise.tryAll([
    fetchPrice(client, a),          // both run at the same time,
    fetchPrice(client, b),          // both borrow `client` read-only
  ]);
  return Ok(x + y);
}
```

Failures are `Result` values, as described in [errors](errors.md).
`Promise.all` waits for every task and returns every result.
`Promise.tryAll` stops at the first `Err`, cancels the rest, and returns
either all the values or that error.

## Rule A: a promise borrows only while it is being awaited

The whole `await` expression is treated as one call.

- **Awaited where it is created**: the promise may borrow its arguments. The
  caller is paused until it finishes, so the borrow cannot be misused.
- **Stored for later**: the promise must own what it uses, so its arguments
  are moved in. This is the same rule as for stored closures.

```ts
const price = await fetchPrice(client, "bolt");   // borrows `client`

const pending = fetchPrice(client, "bolt");       // `client` moves into the promise
const other = await fetchPrice(client, "nut");    // error: `client` was moved into `pending`
```

## Rule B: concurrent work cannot change what it borrows

Everything inside one `await` expression may run at the same time, so rule 4
of [ownership](ownership.md) applies across all of it:

- Any number of tasks may **read** the same value.
- No task may **change** a value another task can see. That includes
  variables captured by an `async` callback or by `spawn`.

```ts
let done = 0;
await Promise.all(files.map(async (path) => {
  const r = await upload(path);
  if (r.ok) done += 1;    // error: `done` is changed by tasks that run at the same time
}));                      // help: wrap it in `Shared`
```

## Shared state: `Shared<T>`

`Shared<T>` is how you get a TypeScript-style object reference: one object,
many handles to it. It is the answer to both callbacks that need to change
state and tasks that need to share it.

```ts
const stats = new Shared({ uploaded: 0, failed: 0 });

await Promise.all(files.map(async (path) => {
  const r = await upload(path);
  stats.update((s) => {
    if (r.ok) s.uploaded += 1;
    else s.failed += 1;
  });
}));

console.log(stats.read((s) => s.uploaded));
```

- **Handles copy like strings.** `const b = a` gives a second handle to the
  same object and `a` stays usable. A closure that uses a handle gets its own
  copy.
- **Access goes through a callback.** `read` allows many readers at once.
  `update` allows one writer and nobody else. The lock is held for exactly
  the length of the callback and released on every exit path.
- **No `await` inside the callback.** It is not an `async` function, so a
  lock can never be held across a pause.
- **Freed with the last handle.** The object is destroyed when no handles
  remain.

The same type fixes the stored-callback problem:

```ts
const state = new Shared({ clicks: 0 });

button.onClick(() => {
  state.update((s) => { s.clicks += 1; });   // the closure holds its own handle
});

console.log(state.read((s) => s.clicks));    // still usable here
```

Two things `Shared` does not prevent, neither of which is a memory bug:

- **Cycles leak.** Two shared objects holding handles to each other are never
  freed. Break the loop with `Weak<T>`, obtained from `handle.weak()`.
- **Deadlock.** Calling `update` on a handle from inside its own `update`
  stops the program with an error. Two tasks each waiting on the other's lock
  will hang.

## Threads: `spawn`

Async functions already run on the thread pool. `spawn` is for ordinary,
non-async work that would otherwise hold a pool thread for a long time. It
runs the function on another thread and returns a `Promise`.

```ts
function countWords(path: string): Result<number, IoError> {
  const text = try fs.readFileSync(path);
  return Ok(text.split(/\s+/).length);
}

async function totalWords(files: string[]): Promise<Result<number, IoError>> {
  const counts = try await Promise.tryAll(
    files.map((path) => spawn(() => countWords(path))),
  );
  return Ok(counts.reduce((a, b) => a + b, 0));
}
```

Each thread returns its own result and nothing is shared, so no `Shared` is
needed. Prefer this shape; reach for `Shared` only when tasks must see each
other's progress.

`spawn` follows rules A and B. Awaited where it is created, the thread may
borrow from the caller. Stored, it owns everything it uses.

## Tasks cannot outlive their owner

A `Promise` owns its task. When a promise is dropped without finishing, its
task is cancelled at its next `await`, and everything the task owned is
freed and disposed.

```ts
// If the timer wins, the download is cancelled and its socket is closed,
// and the result is Err(TimeoutError).
const body = try await timeout(5000, download(url));

// If one upload fails, the others are cancelled before the error is returned.
try await Promise.tryAll(files.map((f) => upload(f)));
```

In JavaScript the losing work carries on in the background. In Jolt it stops,
so no connection, file handle or buffer is left behind.

A long-running background task is kept alive by keeping its promise, usually
in a field of the object that is responsible for it.

## Channels

For passing values between tasks without sharing them:

```ts
const jobs = new Channel<Job>();

const worker = spawn(async () => {
  for await (const job of jobs) run(job);    // ends when the channel is closed
});

jobs.send(makeJob());     // the job is moved to the worker
jobs.close();
await worker;
```

## Differences from TypeScript

- Work in `Promise.all` and `Promise.race` can run on several threads.
- A dropped promise cancels its task.
- `Promise.tryAll` cancels the remaining tasks at the first `Err`.
- There are no `.then()` chains. Use `await`.
- `async` callbacks cannot change captured variables. Use `Shared`.

## Open questions

- **Borrowing promises through helpers.** In
  `await Promise.all(files.map((f) => upload(client, f)))` the promises
  borrow `client` and pass through `map` before being awaited. The compiler
  must prove that `map` does not keep them. This is the hardest part of the
  checker for this design and needs a precise rule before implementation.
- **Cancellation points.** A task stops only at an `await`. Whether code can
  mark a section as "finish this before stopping".
- **Blocking calls.** How the runtime treats a pool thread that blocks in a
  system call without `spawn`.
- **Cost of `Shared`.** Every handle copy is an atomic counter update, and
  every access takes a lock. A single-threaded variant may be worth having.
