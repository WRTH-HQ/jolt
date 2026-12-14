# Concurrency in Jolt

Status: built. A program with tasks is built and run: a call of
an `async` function or closure starts a task, `spawn` starts one from any
function, `await` waits for it, `Promise.all`, `Promise.allSettled`,
`Promise.race` and `timeout` wait for several at once, a promise is
named, passed and returned, and letting go of one ends its task. Tasks
run on every core. A `Channel<T>` passes values between tasks, a
`Shared<T>` is one object that many handles reach, a `TaskGroup` keeps
a changing set of tasks, and an object with `[Symbol.dispose]()` that a
task or kept closure takes along runs its cleanup once when the task or
closure finishes or is ended early. See
[where the work stands](roadmap.md#where-the-work-stands).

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
for it. As in TypeScript, the function runs on the caller's task until its
first `await`; from there it may continue on any core.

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

The result type of an `async` function is written `Promise<T>`, where `T` is
what the task gives: the type of the values its `return`s give. Left out,
it is read from the body. A `return` gives a value and never a promise, so
a task that hands on what another task gives waits for it first. `await`
stands inside an `async` function, before a promise and before nothing
else.

```ts
async function double(n: number): Promise<number> {
  return n * 2;
}

async function quadruple(n: number): Promise<number> {
  return await double(await double(n));     // `return double(...)` is an error
}
```

A closure can be `async` as well: `const job = async () => { ... }`. A call
of it by its name starts a task as a call of an `async` function does.

- **A task is one block of memory, and has no stack of its own.** The
  block holds the variables of the `async` function between the places
  it waits at. Starting a task makes that block, and that is all
  starting one allocates; the block is freed when the promise is waited
  for or let go of. So a task costs what its variables take, and a
  program starts them by the thousand.
- **A call runs the function up to the first place it waits at**, on the
  task that called it, and returns the promise there. An `async`
  function that never waits has run to its end when the call returns.
- **`await` on a promise whose task is done takes the value at once.**
  Otherwise the task that waits stops, other tasks go on, and it goes on
  once the value is there, on the first core that is free.
- **`sleep(milliseconds)` from `std/time` gives a promise that is done
  once that time has passed.** `await sleep(0)` gives the core to the
  tasks that were ready before it, and goes on after them.
- **Tasks run on every core.** The thread the program started on and one
  thread for each other core take the task that has waited longest from
  one line, and run it until it waits or ends. Two tasks that run at the
  same time print their lines in any order; a line is never mixed with
  another. The threads for the other cores start when `main` first waits.

```ts
import { sleep } from "std/time";

async function report(name: string, wait: number): Promise<string> {
  console.log(name, "starts");          // runs as soon as `report` is called
  await sleep(wait);
  return `${name} is done`;
}

async function main() {
  const slow = report("slow", 20);      // prints "slow starts", then goes on here
  console.log(await report("quick", 1));
  console.log(await slow);
}
```

What a task gives is delivered after its call has ended, so it is never a
borrow. A parameter that an `async` function returns moves into the
function: the caller gives the object up, also where it awaits the call,
and gets it back as the result.

A `Promise<T>`, or a `Promise<T>?`, is the type of a parameter, a result or a
variable. A promise has no text and nothing to compare, so printing one,
joining it into a string and `===` are compile errors.

`spawn` starts a task from any function or block of code, async or not. It is
Jolt's version of Go's `go` statement, and it returns a `Promise`.

```ts
const total = await spawn(() => countWords(hugeText));    // ordinary function, off this task

const worker = spawn(async () => {                        // a block of code as its own task
  for await (const job of jobs) await run(job);
});
```

- **A task that `spawn` starts is a task of its own from its first
  line.** The function does not run on the task that called `spawn`, as
  an `async` function does up to its first wait: it waits in the line
  for a core, and runs beside the task that started it.
- **A function that is not `async` is run by a task made for it.** That
  task is one block, as every task is: it holds the variables the
  function uses from around it, or the function where a variable held
  it. `spawn` allocates that block and nothing else.
- **A task that is let go of before its turn never starts.**

```ts
const worker = spawn(() => {
  console.log("in the task");           // on another core, before or after the next line
  return 1;
});
console.log("after spawn");
console.log(await worker);              // 1
```

`spawn` takes one function, and that function takes nothing: the task works
with what the function uses of the code around it. The result is a
`Promise<T>`, where `T` is what the function returns. A function that gives
a promise itself, an `async` one included, has that promise's `T`: there is
no promise of a promise.

Waiting for several tasks uses the two names TypeScript already has, with
the meanings they already have:

- **`Promise.all`** stops at the first failure. If a task returns `Err`, the
  rest are cancelled and that error is the result, so `try` and `catch` work
  on it directly. See [errors](errors.md).
- **`Promise.allSettled`** waits for every task and gives back every result,
  failed or not.
- **`Promise.race`** waits for the first task that is done and gives what
  it gave. The others are ended. Where two are done at the same moment,
  the one written first wins.
- **`timeout(milliseconds, task)`** from `std/time` waits for one task,
  and no longer than the time it is given. It gives a
  `Result<T, TimeoutError>`: `Ok` with what the task gave, or `Err` where
  the time ran out, and then the task is ended. A task that gives a
  `Result` itself keeps it inside: the two failures stay apart.

The tasks are written in the call, as the elements of an array, and are
promises of one type: `Promise.all([load(a), load(b)])`. A promise that a
variable holds is an element like any other. `Promise.all` and
`Promise.allSettled` give an array of what each task gave, in the order
the tasks are written, or nothing where the tasks give nothing. Where the
tasks give a `Result<T, E>`, `Promise.all` gives a `Result<T[], E>`.

```ts
import { sleep, timeout } from "std/time";

async function double(n: number, wait: number): Promise<number> {
  await sleep(wait);
  return n * 2;
}

async function main() {
  const both = await Promise.all([double(1, 5), double(2, 1)]);
  console.log(both);                                              // [2, 4]
  console.log(await Promise.race([double(1, 50), double(2, 1)])); // 4
  const late = await timeout(5, double(1, 1000));
  console.log(late.ok);                                           // false
}
```

- **Waiting for several tasks makes one more task, in one block.** That
  task owns the ones it waits for, so letting go of its promise ends
  them all. The array in the call is how the tasks are written, and is
  not made when the program runs.

Where the number of tasks is known only when the program runs, they are
in an array of promises, a `Promise<T>[]`: one that the `map` of an array
gives, or one a variable holds. Such an array is declared, grown with
`push`, asked its `length`, and handed whole to `Promise.all`,
`Promise.allSettled` or `Promise.race`, which takes the promises out of
it. No promise is read out of it in any other way, since a promise has
one owner, and like a promise it has to be waited for on every way
through the code. `Promise.race` of an array with no promise in it is the
bug `empty-race`.

```ts
const sizes = await Promise.all(paths.map((path) => measure(path)));

const tasks: Promise<number>[] = [];
for (const path of paths) {
  tasks.push(measure(path.clone()));    // named, so each task owns its path
}
const all = await Promise.all(tasks);
```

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
  sender waits for a slow receiver instead of filling memory. The capacity
  is a whole number from 1 up, and any other stops the program with the
  bug `invalid-count`.
- **Handles copy like strings**, so many tasks can send to and receive from
  the same channel. Each value goes to exactly one receiver. The channel
  is one block that its handles count, and is freed with the last one:
  the values still in it are let go of then.
- **Sending on a closed channel is a bug** and stops the program:
  `closed-channel`. So is closing a channel while a task waits to send
  on it.
- **`send` and `receive` each give a promise**, so both are waited for
  with `await`, raced and given a `timeout` like any task. `receive`
  gives a `T?`, so a `Channel<T?>` is a compile error: its `null` could
  not be told from the end.
- **A `receive` that is let go of takes no value.** One that waited is
  out of the line. One that already had its value, as the loser of a
  `Promise.race` can, gives it back: the value is the next one received.
- **`for await (const value of channel)`** receives until the channel is
  closed and empty. Each value is the round's own.

A channel of objects with a cleanup, of promises, of functions and of
views is not built.

```ts
type Job = { name: string; size: number };

async function produce(jobs: Channel<Job>): Promise<void> {
  for (const name of ["a", "b", "c"]) {
    await jobs.send({ name, size: 1 });   // waits while two jobs are in the queue
  }
  jobs.close();
}

async function main() {
  const jobs = new Channel<Job>(2);
  const producer = produce(jobs);
  let total = 0;
  for await (const job of jobs) {
    total += job.size;
  }
  await producer;
  console.log(total);                     // 3
}
```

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
- **Nothing borrowed leaves the callback.** `read` and `update` return owned
  values only: a number, a string, or a `.clone()`. A pointer into the shared
  object would outlive the lock.

```ts
const n = stats.read((s) => s.uploaded);        // ok: a number is copied out
const tags = cfg.read((c) => c.tags);           // error: `c.tags` is borrowed from inside the lock
const tags = cfg.read((c) => c.tags.clone());   // ok
```

- **Freed with the last handle.**
- **`read` lets the function change nothing.** A function passed to
  `read` that changes the object is a compile error; `update` is the one
  that changes it.
- **A `Shared` holds an object or an array**, which `new Shared(value)`
  moves into it. A number or a string goes in an object:
  `new Shared({ count: 0 })`.
- **The function is written in the call**, takes the object and nothing
  else, and is not `async`.
- **A handle is one block.** It holds the object, how many handles and
  weak handles there are, and the lock. Making a `Shared` is that one
  allocation, and `read` and `update` allocate nothing.
- **A lock that another task holds is waited for.** The function that
  holds it cannot wait, so the lock is given back soon.
- **A lock that the same task already holds stops the program** with the
  bug `shared-in-use`: an `update` inside a `read` or an `update` of the
  same object, or a `read` inside its `update`. Waiting for it would never
  end.

A `Weak<T>` is a handle that does not keep the object. `shared.weak()`
gives one, and `weak.deref()` gives a `Shared<T>`, or `null` once the
last handle is gone. A back link from a child to its parent is a `Weak`,
so the two do not keep each other alive.

```ts
type Leaf = { name: string; parent: Weak<Config>? };

const root = new Shared({ name: "root" });
const leaf = new Shared({ name: "leaf", parent: root.weak() });
const up = leaf.read((l) => l.parent);
const parent = up === null ? null : up.deref();   // `Shared<Config>?`
```

Neither a handle nor a weak handle has text, a field or anything to
compare.

The same type lets a stored callback change state:

```ts
const state = new Shared({ clicks: 0 });
button.onClick = () => { state.update((s) => { s.clicks += 1; }); };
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

**Rule A: a task borrows only inside the `await` that creates it.**

A promise whose task borrows from the caller may exist only as a temporary
inside one `await` expression. The caller is paused until the whole
expression finishes, so the borrows cannot be misused. Inside that
expression the promise may be:

- written directly: `await save(user)`;
- placed in an array literal handed to `Promise.all`, `Promise.allSettled`
  or `Promise.race`, or handed to `timeout`;
- produced by the callback of an array's own `map`, when the `map` call is
  itself the argument: `await Promise.all(users.map((u) => save(u)))`. This
  is the one place a callback may return something that holds a borrow, and
  it applies to the built-in `map` only, where every call gets a different
  element.

The loan lasts until the task is done or is ended, which is later than
the moment its call returns. An object with no name that is made for the
call, as in `await send(new Conn(host))`, lasts as long, and is cleaned
up then.

Through `map`, the borrowing shape is `array.map((x) => start(x))`
written as what the function of `Promise` is passed, under the `await`:
a function written there whose value is one call, which starts a task.
What that call lends is a name: the element, or a variable of the code
around. An object made for the call, one lent as a wider type, an
`async` function as what `map` calls, and `spawn` there, are not built in
this shape. Each task is lent a different element, which it may change.
What every task is lent of the code around, none changes or keeps, and
where they are all lent an object from there, none changes its element
either, which can be a part of that object: `changed-by-tasks`.

A closure written inside the `await` expression borrows too, like any
closure passed as an argument. So `await spawn(() => ...)` runs its function
with the variables around it where they are, and the function may change
them.

A promise that is given a name, stored, returned or passed anywhere else
must own what its task uses, so those values are moved into it. As
everywhere, an object moves and a number, a string or a boolean is copied.
A function that starts such a task with one of its parameters keeps that
parameter, so its own caller gives the object up.

A task started with `spawn` and no `await` keeps its function. A function
that a variable holds moves into the task as an object does, and a kept
function takes its variables with it ([ownership](ownership.md), rule 6).
What the function returns of them moves out with the result, so the
`await` gives it back.
An object moves into the task. A number or a string that neither side ever
gives a new value is the same in both, so it is copied. One that either
side gives a new value is the task's own from there: reading it afterwards
is an error, and so is giving it a new value, which in TypeScript the task
would see. The variable of a `for` loop is a new one each time round, so a
task started in the loop has that round's value. A call of an `async`
closure with no `await` before it is such a task too: it takes the
closure's variables, so the closure starts one task that way and no more.

```ts
const price = await fetchPrice(client, "bolt");            // borrows `client`
const [a, b] = await Promise.all([                         // both borrow `client`
  fetchPrice(client, "bolt"), fetchPrice(client, "nut"),
]);

const pending = fetchPrice(client, "bolt");       // named: `client` moves into the task
const other = await fetchPrice(client, "nut");    // error: `client` was moved into `pending`

let done = 0;
await spawn(() => { done += 1; });                // awaited here: `done` is changed in place
const counting = spawn(() => { done += 1; });     // named: `done` is the task's own from here
console.log(done);                                // error: `done` moved into the task
                                                  // help: have the task return the value
```

**Rule B: tasks running at the same time may read the same value, but not
change it.** This covers closures as it covers every other object: a closure
that changes what it captured is itself changed by each call, so tasks
running at the same time cannot all call it. See [ownership](ownership.md),
rule 6.

```ts
let done = 0;
await Promise.all(files.map(async (path) => {
  const r = await upload(path);
  if (r.ok) done += 1;    // error: `done` is changed by tasks that run at the same time
}));                      // help: wrap it in `Shared`
```

The tasks of one `Promise.all`, `Promise.allSettled` or `Promise.race`
run at the same time. What two of them are lent, whole or in part, none
of them changes or keeps, and a variable that the functions of two of
them use is given a new value by none. It is the compile error
`changed-by-tasks`. Two elements of one array count as one object here,
as they do wherever a call is passed two of them.

```ts
const got = await Promise.all([rename(user), show(user)]);
// error[changed-by-tasks]: `user` is changed by a task while another task
//                          that runs at the same time uses it
```

Together with "sending moves", these two rules mean no two tasks can ever
write the same memory, or read it while another writes.

## Tasks cannot outlive their owner

A `Promise` owns its task. This is what keeps resources from leaking. A
promise has one owner, as an object has: `const b = a` moves it to `b`,
and a function that awaits a promise it is passed takes it over.

- **Dropping a promise cancels its task.** Everything the task owned is
  freed and disposed: sockets closed, files closed, memory returned. The
  task ends at the `await` it is waiting at, as if it returned there: the
  promise it waits for is let go of first, which ends that task the same
  way, then what the expression around the `await` had worked out, then
  its variables, the last one declared first.
- **A promise must be used.** Calling an async function and doing nothing
  with the promise is a compile error. So is giving it a name and then
  neither awaiting it, returning it nor storing it on every path. The same
  holds for a promise that a function takes over as a parameter, and for
  one that is only lent to a call and has no name: `log(audit(req.id))`
  lets go of the promise as soon as `log` is done. Giving a variable a new
  promise lets go of the one it held, which cancels that task. A
  `Promise<T>?` is asked the same, except where it holds `null`: where it
  was given `null`, or an `if` compared it with `null` and found it so.

```ts
sendMetrics();                    // error: this promise is not used
await sendMetrics();              // wait for it
this.metrics = sendMetrics();     // or keep it: it runs as long as its owner lives

const logged = audit(req.id);     // error: `logged` is never awaited or kept,
return respond(req);              //        so `audit` would be cancelled here

items.forEach(async (x) => { await save(x); });
// error: `forEach` throws away what its callback returns, so these tasks
//        would be cancelled as soon as they start
// help: `for (const x of items) await save(x);`
//       or `await Promise.all(items.map((x) => save(x)));`
```

- **`await` uses up the promise.** A result is delivered once. A promise
  kept in a field is there to keep its task alive; to wait for it, make the
  field optional and write `await this.job.take()!`.

```ts
// If the timer wins, the download is cancelled and its socket is closed.
const body = try await timeout(5000, download(url));

// If one upload fails, the others are cancelled before the error is returned.
try await Promise.all(files.map((f) => upload(f)));
```

In JavaScript and Go the losing work carries on in the background. In Jolt it
stops.

### When a cancelled task actually stops

A task can only stop at an `await`. This matters for safety: a task that
borrows from its caller must be completely finished before the caller moves
on and frees what was borrowed.

- **Cancelling always waits.** `Promise.all`, `Promise.race`, `timeout`, and
  dropping a promise do not continue until every cancelled task has really
  stopped. No task is ever left running behind its owner. The one exception
  is a task that drops its own promise, for example by removing itself from
  a table of running jobs: it cannot wait for itself, so it is marked
  cancelled and stops at its next `await`.
- **An `async` task** stops at its next `await`, which is normally at once.
- **A plain function run with `spawn` has no `await`, so it runs to its
  end.** A `timeout` around it answers only when the function has finished.
  One that has not had its turn yet is not started.

```ts
// Gives `Err(TimeoutError)` after one second: `download` stops at its next `await`.
const page = await timeout(1000, download(url));

// `resize` is a plain function. The answer comes when it finishes, however long that is.
const small = await timeout(1000, spawn(() => resize(image)));
```

Go and Rust have the same limit: neither can stop a running function from
outside. They let the caller walk away and leave it running; Jolt waits, so
that nothing a task uses is ever freed under it.

### Keeping a changing set of tasks

A server has one task per connection and no fixed list of them. `TaskGroup`
owns such a set. Adding a task starts it; finished tasks are removed; when
the group is dropped, every task still in it is cancelled.

```ts
async function serve(listener: Listener): Promise<void> {
  const tasks = new TaskGroup();
  for await (const conn of listener) {
    tasks.add(handle(conn));          // `conn` moves into the task
  }
}                                     // leaving `serve` stops every connection
```

- `add` accepts tasks that return nothing, so a task that can fail has to
  deal with its own error. A `Result` cannot be dropped here either.
- `await tasks.join()` waits for every task still in the group.
- **A group has one owner**, the `const` it is declared with, and is used
  through that name only: `add` and `join`. Passing it, returning it,
  storing it or giving it a second name is not built.
- **A group is one block.** It owns the tasks added to it, and frees each
  one as soon as it is done, so a server that runs for days holds only the
  tasks that are still going.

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

- **Deadlock.** Two tasks each waiting on the other never go on. When
  every task of the program waits and no timer is left to wake one, the
  program stops with the bug `stuck`. Because
  cancelling waits, dropping a promise inside `update` hangs if that task is
  itself waiting for the same lock. Calling `update` or `read` on a handle
  from inside its own `update` is detected and stops the program.
- **Leaks through cycles.** Two shared objects holding handles to each other
  are never freed. The same happens with any loop of ownership that passes
  through a handle: a task stored inside a `Shared` that the task itself
  holds, or a promise sent into a channel that its own task holds. Neither
  is ever dropped, so the task never stops. Break the loop with `Weak<T>`,
  from `handle.weak()`.

## Differences from TypeScript

- Tasks run on several cores.
- A promise that is dropped cancels its task; a promise must be awaited,
  returned or stored.
- The losers of `Promise.race`, and the rest of a failed `Promise.all`, are
  cancelled. In TypeScript they keep running.
- A cancelled task is waited for before the caller continues.
- A promise can be awaited once.
- `await` takes a promise only: `await 5` is a compile error.
- An `async` function does not unwrap a promise that it returns:
  `return load()` is a compile error, and `return await load()` is how it
  is written.
- `await` stands inside an `async` function only, not at the top of a module.
- A promise cannot be printed or compared.
- There are no `.then()` chains. Use `await`.
- A task that is not awaited where it starts takes the variables its
  function uses. In TypeScript the task and the code around it share them;
  in Jolt the code around it cannot read them or give them a new value
  afterwards, unless neither side ever changes them.
- Tasks running at the same time cannot change the same captured variable.
  Use `Shared`.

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
  borrow `client` and pass through `map` before being awaited. Rule A allows
  exactly this shape and no other helper. Whether that is enough for real
  programs is not known.
- **Cancellation points.** A task stops only at an `await`. Whether code can
  mark a section as "finish this before stopping", and whether a long plain
  function can ask "have I been cancelled?" so that it can stop early.
- **Blocking calls.** Go parks a goroutine that blocks. Jolt needs a rule for
  a task that blocks in a system call without yielding.
- **Closing channels automatically** when the last sending handle is gone.
- **Cost of `Shared`.** Every handle copy is an atomic counter update, and
  every access takes a lock.
- **Cleanup that needs to wait.** `[Symbol.dispose]` cannot `await`, so a
  connection cannot flush its last bytes when it is dropped. Whether to add
  an asynchronous form.
