# Concurrency in Jolt

Status: design sketch. Nothing here is implemented yet.

Jolt's concurrency takes one thing from each of three languages:

| From           | What                                                    | In Jolt                         |
| -------------- | ------------------------------------------------------- | ------------------------------- |
| **TypeScript** | The syntax                                              | `async`, `await`, `Promise.all` |
| **Go**         | Cheap tasks on every core, and channels between them    | `spawn`, `Channel<T>`           |
| **Rust**       | The compiler proves there are no data races             | Ownership rules, `Shared<T>`    |

There is one kind of concurrent thing, the **task**. There is no separate
thread API and no worker API. Tasks are cheap enough to start by the
thousand, and the runtime in the standard library spreads them over all CPU
cores.

## Starting tasks

Calling an `async` function starts a task, as in TypeScript. `await` waits
for it.

```ts
type Price = Result<number, HttpError>;

async function fetchPrice(client: HttpClient, sku: string): Promise<Price> {
  const res = try await client.get(`/price/${sku}`);
  const body = try res.json<{ amount: number }>();
  return Ok(body.amount);
}

async function quote(client: HttpClient, a: string, b: string): Promise<Price> {
  const [x, y] = try await Promise.all([
    fetchPrice(client, a),          // both run at the same time,
    fetchPrice(client, b),          // possibly on different cores
  ]);
  return Ok(x + y);
}
```

`spawn` starts a task from any function or block of code, async or not. It is
Jolt's version of Go's `go` statement, and it returns a `Promise`.

```ts
const total = await spawn(() => countWords(hugeText));    // ordinary function, off this task

const worker = spawn(async () => {                        // a block of code as its own task
  for await (const job of jobs) await run(job);
});
```

Waiting for several tasks uses the two names TypeScript already has, with
the meanings they already have:

- **`Promise.all`** stops at the first failure. If a task returns `Err`, the
  rest are cancelled and that error is the result, so `try` and `catch` work
  on it directly. See [errors](errors.md).
- **`Promise.allSettled`** waits for every task and gives back every result,
  failed or not.

## Two ways for tasks to exchange data

### Pass it: `Channel<T>`

A channel is a queue between tasks. Sending a value **moves** it: the sender
gives it up and the receiver becomes its owner, so the two tasks never hold
the same object.

```ts
const jobs = new Channel<Job>(100);     // holds at most 100 waiting jobs

await jobs.send(job);                   // `job` is moved in; waits if the channel is full
const next = await jobs.receive();      // Job?  (null once closed and empty)

for await (const job of jobs) { ... }   // receive until closed
jobs.close();
```

- **Always bounded.** A channel has a fixed capacity (1 if not given). A fast
  sender waits for a slow receiver instead of filling memory.
- **Handles copy like strings**, so many tasks can send to and receive from
  the same channel. Each value goes to exactly one receiver.
- **Sending on a closed channel is a bug** and stops the program.

### Share it: `Shared<T>`

`Shared<T>` is one object with many handles, safe to use from any task. Use
it when tasks must see and change the same data.

```ts
const stats = new Shared({ uploaded: 0, failed: 0 });

await Promise.all(files.map(async (path) => {
  const r = await upload(path);
  stats.update((s) => {
    if (r.ok) s.uploaded += 1;
    else s.failed += 1;
  });
}));       // each task handles its own failure, so none of them returns `Err`

console.log(stats.read((s) => s.uploaded));
```

- **Handles copy like strings.** `const b = a` gives a second handle to the
  same object and `a` stays usable. A closure or task that uses a handle gets
  its own copy.
- **Access goes through a callback.** `read` allows many readers at once.
  `update` allows one writer and nobody else. The lock is held for exactly
  the length of the callback and released on every exit path.
- **No `await` inside the callback.** It is not an `async` function, so a
  lock can never be held while a task is paused.
- **Freed with the last handle.**

The same type lets a stored callback change state:

```ts
const state = new Shared({ clicks: 0 });
button.onClick(() => { state.update((s) => { s.clicks += 1; }); });
```

### Which one

- **Channel** when work flows one way: producers to workers, stages of a
  pipeline, events to a handler.
- **Shared** when several tasks need the same live data: counters, caches,
  configuration, connection pools.
- **Neither** when each task can just return its answer. That is the simplest
  and fastest shape:

```ts
const counts = await Promise.all(files.map((f) => spawn(() => countWords(f))));
```

## The safety rules

These are checked at compile time. They are what Rust contributes.

**Rule A: a task borrows only while it is being awaited.**

- Awaited where it is created, a task may borrow from the caller. The caller
  is paused until it finishes, so the borrow cannot be misused.
- Kept for later, a task must own what it uses, so those values are moved
  into it.

```ts
const price = await fetchPrice(client, "bolt");   // borrows `client`

const pending = fetchPrice(client, "bolt");       // `client` moves into the task
const other = await fetchPrice(client, "nut");    // error: `client` was moved into `pending`
```

**Rule B: tasks running at the same time may read the same value, but not
change it.**

```ts
let done = 0;
await Promise.all(files.map(async (path) => {
  const r = await upload(path);
  if (r.ok) done += 1;    // error: `done` is changed by tasks that run at the same time
}));                      // help: wrap it in `Shared`
```

Together with "sending moves", these two rules mean no two tasks can ever
write the same memory, or read it while another writes.

## Tasks cannot outlive their owner

A `Promise` owns its task. This is what keeps resources from leaking.

- **Dropping a promise cancels its task** at its next `await`. Everything the
  task owned is freed and disposed: sockets closed, files closed, memory
  returned.
- **A promise cannot be ignored.** Calling an async function and doing nothing
  with the promise is a compile error.

```ts
sendMetrics();                    // error: this promise is not used
await sendMetrics();              // wait for it
this.metrics = sendMetrics();     // or keep it: it runs as long as its owner lives
```

```ts
// If the timer wins, the download is cancelled and its socket is closed.
const body = try await timeout(5000, download(url));

// If one upload fails, the others are cancelled before the error is returned.
try await Promise.all(files.map((f) => upload(f)));
```

In JavaScript and Go the losing work carries on in the background. In Jolt it
stops.

## Waiting on several things

Go has a `select` statement. Jolt uses `Promise.race`, which TypeScript
developers already know. The losers are cancelled, and a cancelled `receive`
takes no message.

```ts
const next = await Promise.race([urgent.receive(), normal.receive()]);

const reply = await timeout(1000, inbox.receive()) catch null;
```

## A complete example: a worker pool

```ts
async function resizeAll(paths: string[]): Promise<void> {
  const jobs = new Channel<string>(100);
  const stats = new Shared({ done: 0, failed: 0 });

  // Four workers pull from the same channel.
  const workers = [1, 2, 3, 4].map(() => spawn(async () => {
    for await (const path of jobs) {
      const r = await resize(path);
      stats.update((s) => {
        if (r.ok) s.done += 1;
        else s.failed += 1;
      });
    }
  }));

  for (const path of paths) await jobs.send(path);
  jobs.close();

  await Promise.all(workers);
  console.log(stats.read((s) => `${s.done} done, ${s.failed} failed`));
}
```

What the compiler and runtime guarantee here:

- Each path is resized by exactly one worker.
- The counters are never updated by two workers at once.
- If `resizeAll` is cancelled, all four workers stop and every open image
  file is closed.
- At most 100 paths wait in memory, however long the list is.

## What is not prevented

Neither of these is a memory bug, and Go and Rust do not prevent them either.

- **Deadlock.** Two tasks each waiting on the other will hang. Calling
  `update` on a handle from inside its own `update` is detected and stops the
  program.
- **Leaks through cycles.** Two shared objects holding handles to each other
  are never freed. Break the loop with `Weak<T>`, from `handle.weak()`.

## Differences from TypeScript

- Tasks run on several cores.
- A promise that is dropped cancels its task; a promise cannot be ignored.
- There are no `.then()` chains. Use `await`.
- Tasks cannot change captured variables. Use `Shared`.

## Differences from Go

- `spawn` returns a promise that must be awaited or kept; there is no
  fire-and-forget.
- Channels are always bounded, and sending moves the value.
- Data races are compile errors, not something a race detector finds later.

## Open questions

- **Detached tasks.** Whether to allow `task.detach()` for work that should
  run until the program exits. It is convenient and it is how tasks leak.
- **Borrowing promises through helpers.** In
  `await Promise.all(files.map((f) => upload(client, f)))` the promises
  borrow `client` and pass through `map` before being awaited. The compiler
  must prove that `map` does not keep them. This is the hardest part of the
  checker for this design and needs a precise rule before implementation.
- **Cancellation points.** A task stops only at an `await`. Whether code can
  mark a section as "finish this before stopping".
- **Blocking calls.** Go parks a goroutine that blocks. Jolt needs a rule for
  a task that blocks in a system call without yielding.
- **Closing channels automatically** when the last sending handle is gone.
- **Cost of `Shared`.** Every handle copy is an atomic counter update, and
  every access takes a lock.
