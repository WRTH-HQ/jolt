# 4. Ownership in Practice

If you are coming from JavaScript, Python, or Java, you are used to a **garbage collector**: a background runtime system that periodically pauses or scans memory to find objects nobody is using anymore and free them. Garbage collectors are convenient, and they also come with trade-offs: unpredictable latency spikes, higher memory overhead, and no guarantee about *when* an open file or network socket gets closed.

Older systems languages like C avoid garbage collection by making you call `malloc` and `free` by hand. That gives you predictable speed, and one mistake causes a memory leak (forgetting `free`), a double-free crash, or a use-after-free security bug.

Jolt takes a third path: **compiler-inferred ownership**. Every value has one clear owner, and the compiler inserts the exact cleanup code when that owner's scope ends. You get deterministic memory freeing with zero garbage-collector pauses, and without writing lifetime annotations.

In this lesson, you will run small examples to practice every ownership rule in Jolt.

## Step 1: Copied values vs owned values

Small fixed-size values (`number`, sized integers, `boolean`, `null`) and immutable `string` handles are **copied** when you assign them to a new variable. Both names stay usable.

Objects, arrays, classes, `Map`, and `Set` are **owned** values. Assigning one owned variable to another (`const b = a`) **moves** ownership to `b`. After the move, `a` is empty and can no longer be used. When you actually want two independent copies, call `.clone()`.

Create `move_vs_copy.jt`:

```ts
type Book = {
  title: string;
  pages: i32;
};

function main(): void {
  // Numbers and strings are copied cheaply.
  const price = 19.99;
  const discounted = price;
  console.log(`price=${price}, discounted=${discounted}`);

  // Assigning an object variable moves ownership to the new name.
  const first: Book = { title: "Compilers", pages: 420 };
  const moved = first;
  // `first` can no longer be used here because `moved` owns the book now.
  console.log(`moved: ${moved.title} (${moved.pages} pages)`);

  // Call .clone() when you explicitly want a second independent copy.
  const copy = moved.clone();
  copy.pages += 10;
  console.log(`original=${moved.pages}, copy=${copy.pages}`);
}
```

Run `jolt run move_vs_copy.jt`:

```text
price=19.99, discounted=19.99
moved: Compilers (420 pages)
original=420, copy=430
```

Try adding `console.log(first.title);` right after `const moved = first;` and running `jolt check move_vs_copy.jt`. The compiler rejects it immediately because `first` already gave up ownership, preventing a use-after-free bug before the program ever runs.

## Step 2: Borrowing by default (reading without copying)

If passing an object to a function always moved it, calling `printBook(book)` would destroy your ability to use `book` afterward. Instead, Jolt looks at what a function body actually does with each parameter:

- If the function only **reads** the parameter, the compiler automatically passes a **read borrow** (a zero-cost pointer to where the object already lives).
- The caller keeps ownership and keeps using the variable right after the call.

Create `borrow_read.jt`:

```ts
type Account = {
  owner: string;
  balance: number;
};

function describe(acct: Account): string {
  return `${acct.owner}: $${acct.balance.toFixed(2)}`;
}

function hasEnough(acct: Account, needed: number): boolean {
  return acct.balance >= needed;
}

function main(): void {
  const checking: Account = { owner: "Ada", balance: 120.5 };
  console.log(describe(checking));
  console.log("can buy:", hasEnough(checking, 50));
  console.log("still usable:", checking.owner);
}
```

Run `jolt run borrow_read.jt`:

```text
Ada: $120.50
can buy: true
still usable: Ada
```

Nothing was copied or heap-allocated for either call. `checking` stays owned by `main` and is freed when `main` returns.

## Step 3: Mutating in place (`mut`)

When a function modifies a field of its parameter, Jolt infers a **mutable borrow** (`mut`). Changes happen directly in place on the caller's object, and the caller still owns the object afterward.

You can also write `mut` explicitly before a parameter name to document and enforce that contract (library authors do this on exported functions, and interface signatures require it because interfaces have no body to inspect).

Create `borrow_mut.jt`:

```ts
type Account = {
  owner: string;
  balance: number;
};

function deposit(mut acct: Account, amount: number): void {
  acct.balance += amount;
}

function transfer(mut from: Account, mut to: Account, amount: number): void {
  from.balance -= amount;
  to.balance += amount;
}

function main(): void {
  const checking: Account = { owner: "Ada", balance: 100 };
  const savings: Account = { owner: "Ada", balance: 250 };

  deposit(checking, 40);
  transfer(checking, savings, 30);

  console.log(`checking=${checking.balance}, savings=${savings.balance}`);
}
```

Run `jolt run borrow_mut.jt`:

```text
checking=110, savings=280
```

### Why Jolt protects active borrows

While a borrow is in use, its source is protected:

- A read borrow freezes its source (it can be read, not modified or moved).
- A `mut` borrow is exclusive (nobody else can read or write the same object at the same time).

For example, passing the same account twice in `transfer(checking, checking, 30)` is a compile error. Similarly, if you take a borrow of an array element (`const first = items[0]`), you cannot call `items.push(...)` until you finish using `first`, because pushing might reallocate the array buffer and leave `first` pointing to freed memory.

## Step 4: Moving ownership with `own` and explicit `.clone()`

When a function **stores** a parameter into a field or an array (or declares `own` on the parameter), ownership moves into the function. The caller's variable is consumed and can no longer be used.

If the caller still needs its own copy afterward, pass `.clone()` explicitly so the cost of copying is always visible in the code.

Create `own_and_clone.jt`:

```ts
type Ticket = {
  id: i32;
  subject: string;
};

function enqueue(mut queue: Ticket[], own ticket: Ticket): void {
  queue.push(ticket);
}

function renameTicket(own ticket: Ticket, subject: string): Ticket {
  ticket.subject = subject;
  return ticket;
}

function main(): void {
  const queue: Ticket[] = [];

  const first: Ticket = { id: 1, subject: "Fix login timeout" };
  enqueue(queue, first);
  // `first` moved into `queue` and is owned by the array now.

  const second: Ticket = { id: 2, subject: "Update docs" };
  // Pass a clone so `second` stays usable in `main`.
  enqueue(queue, second.clone());
  const updated = renameTicket(second, "Update tutorials");

  console.log(`queued=${queue.length}, updated=${updated.subject}`);
  for (const t of queue) {
    console.log(`  #${t.id}: ${t.subject}`);
  }
}
```

Run `jolt run own_and_clone.jt`:

```text
queued=2, updated=Update tutorials
  #1: Fix login timeout
  #2: Update docs
```

Notice `renameTicket(own ticket: Ticket, ...)`: writing `own` tells Jolt that the function takes ownership of `ticket` and returns an owned `Ticket` back to the caller (without `own`, returning a parameter would return a borrow instead).

## Step 5: Deterministic cleanup with `[Symbol.dispose]()`

Because every owned value has one owner, Jolt knows the exact line where a value's life ends. A class managing a resource (like an open file, lock, or temporary directory) can define `[Symbol.dispose](): void`. Jolt calls it automatically in reverse declaration order whenever the owner exits its scope, including on early `return` or `try` exits.

Create `dispose_demo.jt`:

```ts
class ScopedTask {
  constructor(public readonly name: string) {
    console.log(`start: ${this.name}`);
  }

  [Symbol.dispose](): void {
    console.log(`cleanup: ${this.name}`);
  }
}

function runWork(failEarly: boolean): Result<void, string> {
  const outer = new ScopedTask("outer");
  const inner = new ScopedTask("inner");

  if (failEarly) {
    console.log(`aborting inside ${inner.name} / ${outer.name}`);
    return Err("stopped early");
  }

  console.log("finished normally");
  return Ok();
}

function main(): void {
  const r = runWork(true);
  console.log("result ok:", r.ok);
}
```

Run `jolt run dispose_demo.jt`:

```text
start: outer
start: inner
aborting inside inner / outer
cleanup: inner
cleanup: outer
result ok: false
```

Even when `runWork` returned early with `Err`, `inner` and then `outer` were cleaned up deterministically before `main` printed the next line. You never call `[Symbol.dispose]()` manually; the compiler guarantees it runs once.

## Step 6: Catching forgotten values with `@mustUse` and `@linear`

Automatic scope-exit cleanup works well when a resource has one obvious teardown action (like closing a file). Two attributes give you even stronger compile-time checks:

- **`@mustUse`** (or `@mustUse("reason")`) warns if a caller ignores a return value (such as a boolean status flag or a computed result). If you intentionally want to discard a `@mustUse` value, bind it to `_` (`const _ = ...`) or any `_`-prefixed name like `const _ok = ...`.
- **`@linear`** marks a class whose values **must be consumed explicitly** by an `own this` method on every code path. Leaving a `@linear` value unused at scope exit, ignoring it with `const _`, or consuming it on only one side of an `if` is a compile error (`unused-linear`). A `@linear` class cannot define `[Symbol.dispose]()` because silently dropping it is forbidden.

This is ideal for a database transaction that must be either committed or rolled back, never silently abandoned.

Create `must_use_linear.jt`:

```ts
@mustUse("check whether the cache entry was written")
function tryWriteCache(key: string): boolean {
  return key !== "";
}

@linear
class Transaction {
  constructor(public readonly id: i32) {
    console.log(`tx #${this.id}: begin`);
  }

  commit(own this): void {
    console.log(`tx #${this.id}: commit`);
  }

  rollback(own this): void {
    console.log(`tx #${this.id}: rollback`);
  }
}

function processOrder(id: i32, valid: boolean): void {
  // Normal use of a @mustUse return value:
  if (!tryWriteCache(`order-${id}`)) {
    console.log("cache skipped");
  }

  // Explicitly discard a @mustUse result with `_` or a `_`-prefixed name:
  const _ok = tryWriteCache("warmup");
  const _ = tryWriteCache("prefetch");

  // Every path must consume `tx` via commit() or rollback().
  const tx = new Transaction(id);
  if (valid) {
    tx.commit();
  } else {
    tx.rollback();
  }
}

function main(): void {
  processOrder(101, true);
  processOrder(102, false);
}
```

Run `jolt check must_use_linear.jt` and `jolt run must_use_linear.jt`:

```text
tx #101: begin
tx #101: commit
tx #102: begin
tx #102: rollback
```

Try two quick experiments with `jolt check must_use_linear.jt`:

1. Call `tryWriteCache("ignored");` as a bare statement without storing it. The compiler prints a `must-use` warning with your custom message.
2. Delete the `else { tx.rollback(); }` branch. The compiler stops with an `unused-linear` error because `tx` would be dropped unconsumed when `valid` is `false`.

## What you learned

You saw how Jolt manages memory without a garbage collector: copied primitives vs single-owner objects, automatic read borrows, exclusive `mut` borrows, ownership transfers with `own` and `.clone()`, deterministic scope-exit cleanup via `[Symbol.dispose]()`, and strict consumption checks with `@mustUse` and `@linear`.

## Next steps

- Continue to [5. Build a Concurrent Web Service](05-concurrent-web-service.md) to put ownership, errors, and multi-core concurrency together in a complete HTTP JSON project with automated memory-checked tests.
- For the full set of ownership rules (including closures, views, and `Pool<T>`/`Handle<T>`), read [Memory and Ownership](../explanation/memory-and-ownership.md).
- For every attribute supported by the compiler, see [Attributes Reference](../reference/attributes.md).
