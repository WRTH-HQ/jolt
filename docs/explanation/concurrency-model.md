# Concurrency Model

Modern computers have many CPU cores, and network programs spend most of their time waiting on sockets, timers, and disks. Writing concurrent software well means solving two hard problems at once: keeping every CPU core busy without wasting gigabytes of memory on idle threads, and preventing two cores from silently corrupting the same data at the same time.

Jolt gives you one everyday concurrency primitive, the **task**, paired with familiar `async`/`await` syntax, a multi-core work-stealing scheduler, structured cancellation, and compile-time data-race prevention.

## Threads vs tasks

To see why Jolt builds on tasks rather than handing out raw operating system threads for every connection, compare what each one costs:

- **An OS thread** is scheduled by the operating system kernel. Each thread reserves its own call stack (typically 1 to 8 MiB of virtual memory), and switching between threads requires a kernel context switch that flushes registers and CPU caches. Spinning up 10,000 OS threads for 10,000 open network sockets is slow and heavy.
- **A Jolt task** is a stackless coroutine: a compact heap-allocated state machine compiled directly by the compiler. It stores only the local variables that stay alive across `await` points (often just a few dozen bytes), with no dedicated OS stack. Switching between tasks happens entirely in user space as an ordinary function call.

You can comfortably run tens of thousands of tasks on top of a handful of OS worker threads, one per CPU core.

## How the scheduler runs tasks across cores

When your program starts `main()`, Jolt does not even spawn background worker threads yet. Single-threaded programs pay zero threading overhead. Worker threads start lazily the first time a task actually suspends.

Once concurrency is active, Jolt runs a **work-stealing scheduler** across all available CPU cores:

1. **Per-worker local deques.** Each worker thread owns a local double-ended queue (deque) of ready tasks. When a task spawns child work, it pushes onto its own worker's deque and pops from the same end without grabbing a global lock. Running recently spawned work on the same core keeps CPU caches hot.
2. **Work stealing.** When a worker runs out of local tasks, it steals waiting tasks from the opposite end of another busy worker's deque. Load spreads evenly across cores automatically without central lock bottlenecks.
3. **Eager start and fast completion.** Calling an `async` function runs synchronously on the caller's core up to its first `await`. If the function never suspends (for example, returning a cached answer), it finishes immediately before returning its `Promise`, and awaiting an already-finished `Promise` extracts the value with no scheduling round trip.
4. **Symmetric transfer and direct handoff.** When a coroutine finishes and wakes another task waiting on it, calling the next coroutine recursively would risk overflowing the call stack, while pushing it back through a central queue adds latency. Jolt's runtime passes the woken task directly to the worker's run loop (a bounded direct-handoff streak of chained continuations) so back-to-back handoffs stay fast, flat on the stack, and fair to other ready tasks.

Calling an `async` function starts running up to its first `await`. When you want work to run in parallel on another core from its very first line (such as CPU-bound work or a background consumer loop), wrap it in `spawn(...)`:

```ts
const total = await spawn(() => countWords(document));
```

## Non-blocking OS I/O and the `blocking` pool

If a task waits for bytes on a TCP socket or sleeps for 50 milliseconds, blocking the OS worker thread would stall every other task assigned to that core. Instead, Jolt registers I/O and timer waits with the operating system's native asynchronous reactor and immediately returns the worker thread to other ready tasks:

- **Linux:** completion-based `io_uring` (submitting and harvesting I/O operations in batches with minimal syscalls), with automatic fallback to `epoll` on older kernels or restricted containers.
- **Android:** `epoll`.
- **macOS and iOS:** `kqueue`.
- **Windows:** native Win32 (`WSAPoll` and `CreateThread`), with no POSIX compatibility shim.

Not every operation fits a non-blocking reactor. Calling a synchronous C library through `@extern("C")`, running a heavy blocking disk call, or performing long uninterruptible synchronous work would still pin a scheduler worker thread. For those cases, `blocking(...)` runs a synchronous closure on a separate bounded pool of OS threads (growing on demand up to 64 threads and retiring idle threads automatically) while awaiting its `Promise` cleanly inside an `async` task:

```ts
const digest = await blocking(() => computeDigest(path));
```

## Structured concurrency: why tasks cannot leak

In many languages, starting a background task is "fire and forget": if the parent request times out or fails with an error, child tasks keep running in the background, holding open sockets, burning CPU, and logging errors long after the caller moved on.

Jolt enforces **structured concurrency** by making `Promise<T>` a single-owner value with three strict rules:

1. **Every `Promise` must be used.** Calling an `async` function and ignoring the returned `Promise` is a compile error. Every promise must be awaited, returned, or stored on every control-flow path.
2. **Dropping a `Promise` cancels its task.** If a `Promise` leaves scope without being awaited, if one task in `Promise.all` returns `Err`, if a sibling wins `Promise.race`, or if `Time.timeout` expires, Jolt cancels the losing tasks. Cancellation unwinds the task at its current `await` point and runs `[Symbol.dispose]()` on everything it owned (closing files and sockets deterministically).
3. **Cancellation waits until the task truly stops.** A task can only stop at an `await` (or before starting, if it was queued with `spawn` and not yet picked up). Dropping a promise, finishing a race, or hitting a timeout waits until every cancelled child task has finished stopping and cleaned up. Because the parent never moves on while a child is still running, anything the child borrowed from the parent can never be freed underneath it.

```ts
import { Time } from "std/time";

async function fetchWithDeadline(url: string): Promise<Result<string, Error>> {
  const page = try await Time.timeout(1000, download(url));
  return Ok(page);
}
```

When a server needs a dynamic number of concurrent tasks (such as one task per accepted connection), `TaskGroup` owns that set cleanly:

```ts
async function serve(listener: Listener): Promise<void> {
  const tasks = new TaskGroup();
  for await (const conn of listener) {
    tasks.add(handle(conn));
  }
}
```

`TaskGroup` frees each task as soon as it finishes so a long-running server only holds live tasks in memory, requires every added task to handle its own errors (`Promise<void>`), and cancels every remaining task if `serve` itself exits or is cancelled.

## Preventing data races at compile time

A **data race** happens when two tasks running on different CPU cores access the same memory location at the same time, at least one of them writes, and there is no synchronization between them. Data races are among the nastiest bugs in computing: they corrupt structures unpredictably, pass tests on a developer laptop, and fail randomly under production load.

Jolt prevents data races at compile time by combining its ownership model with two concurrency rules.

### Rule A: A task borrows only inside the `await` that creates it

A task may borrow local variables or arguments from its caller only when its `Promise` stays a temporary inside a single `await` expression:

- Direct await: `await save(user)`
- Combinator literals: `await Promise.all([fetchPrice(client, "a"), fetchPrice(client, "b")])`
- Array `map` directly inside a combinator: `await Promise.all(users.map((u) => save(u)))`, where each task borrows a distinct element of `users`
- Immediate `spawn` or `blocking`: `await spawn(() => ...)`

Because the caller is suspended at that `await` until every child task finishes (or stops on cancellation), those borrows can never outlive the caller's stack frame.

The moment you give a `Promise` a name, store it in a field, or return it, the task might outlive the current statement, so it must **own** everything it uses. Values move into the task (and copyable values like numbers or strings are copied if never reassigned):

```ts
const pending = fetchPrice(client, "bolt");
const other = await fetchPrice(client, "nut"); // error: `client` was moved into `pending`
```

### Rule B: Concurrent tasks may share reads, never simultaneous writes

When two tasks run concurrently (for example, inside `Promise.all`, `Promise.allSettled`, or `Promise.race`), they may both read the same borrowed object at the same time, because reading immutable data cannot race. Neither task may mutate or move an object that another concurrent task can also see:

```ts
let done = 0;
await Promise.all(files.map(async (path) => {
  const r = await upload(path);
  if (r.ok) {
    done += 1; // error: `done` is changed by tasks that run at the same time
  }
}));
```

This rule applies to closures too. A closure that mutates a captured variable is itself a `mut` object, so two concurrent tasks cannot both call it. A kept read-only closure never mutates its captures and can be shared freely across any number of tasks.

## Communicating safely: `Channel<T>` and `Shared<T>`

When concurrent tasks genuinely need to exchange data or coordinate mutable state, Jolt provides two explicit primitives that keep ownership and synchronization visible in the type.

### Move values through `Channel<T>`

A `Channel<T>` is a bounded queue between tasks. Sending a value **moves** ownership into the channel; receiving hands ownership to exactly one receiver. Because sender and receiver never hold the same object at once, no lock is needed after transfer.

- Every channel has a fixed capacity (default 1), providing automatic backpressure so a fast producer pauses instead of exhausting memory.
- Channel handles copy cheaply like strings, so multiple producers and consumers can share one channel.
- `send` and `receive` return promises that compose with `await`, `Promise.race`, and `Time.timeout`, while `sendNow` and `receiveNow` return `Result` immediately without suspending.
- If a `receive` loses a `Promise.race` and is cancelled after a value arrived, it hands the value back to the channel so no message is lost.

### Share synchronized state with `Shared<T>` and `Weak<T>`

When multiple tasks must read and update the same live state (counters, caches, connection pools, live configuration), wrap the object in `Shared<T>`:

```ts
const stats = new Shared({ uploaded: 0, failed: 0 });

stats.update((s) => {
  s.uploaded += 1;
});
const count = stats.read((s) => s.uploaded);
```

`Shared<T>` protects its inner value with a reader-writer lock inside one heap allocation and enforces three safety invariants at compile time:

- **Scoped locking:** `read` allows many concurrent readers; `update` grants exclusive access to one writer. The lock is always acquired on entry to the callback and released on every exit.
- **No `await` inside the lock:** The callback cannot be `async`, so a task can never suspend while holding a lock and starve other tasks.
- **No borrowed escapes:** Callbacks may return only owned or copied values (a number, string, or `.clone()`), never a borrow pointing inside the locked object.

To prevent memory leaks when shared objects refer to each other (such as a child pointing back to a parent), use `shared.weak()` to create a `Weak<T>` handle that does not keep the target alive and upgrades via `weak.deref()` (returning `Shared<T>?`).

### Choosing the simplest shape

Reach for the lightest tool that fits:

1. **Return values from `Promise.all`** when tasks work independently and just produce answers. No channel and no shared lock is needed.
2. **`Channel<T>`** when work flows one way through pipelines or worker pools.
3. **`Shared<T>`** when multiple tasks must inspect and update the same live state.

## What the compiler does not prevent

Compile-time ownership eliminates data races and dangling task borrows, but two higher-level concurrency bugs remain logic errors:

- **Deadlocks.** If Task A waits on Task B while Task B waits on Task A, neither makes progress. When every task in the program is blocked and no timer or I/O event can wake any of them, the runtime detects the deadlock and stops with `stuck`. Calling `read` or `update` on a `Shared<T>` that the same task already holds stops immediately with `shared-in-use`.
- **Reference cycles.** Two `Shared<T>` values holding strong handles to each other, or a task stored inside a `Shared<T>` or `Channel<T>` that the task itself holds, will keep each other alive indefinitely. Break cycles with `Weak<T>`.

To build a full concurrent HTTP service step by step, follow [Tutorial 5: Concurrent Web Service](../tutorials/05-concurrent-web-service.md). For complete method signatures and rules, see [Reference: Errors and Concurrency](../reference/errors-and-concurrency.md) and [HTTP and Networking](../how-to/http-and-networking.md).
