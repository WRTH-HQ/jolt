# Memory and Ownership

Every running program stores its data in memory, and every piece of memory has to be reserved before use and released when the program no longer needs it. In a language with a tracing garbage collector (such as JavaScript, Python, or Go), a background runtime periodically scans live memory to discover what is still reachable and sweeps up the rest. That convenience comes with real trade-offs for systems software: extra memory overhead, unpredictable collection pauses, and delayed release of non-memory resources such as open files and sockets.

In C and C++, you avoid the garbage collector by freeing memory by hand, which opens the door to use-after-free bugs, double frees, and memory leaks. Rust solves both problems at compile time with single ownership and borrowing, but asks programmers to write explicit lifetime parameters whenever borrows cross type or function boundaries.

Jolt takes a deliberate middle path. It manages memory deterministically at compile time with **no tracing garbage collector** and **no lifetime annotations**. Every owned value has one owner, and code that reads or updates a value without taking ownership holds a **borrow**: a zero-cost pointer to the value where it already lives. Two design choices keep this system quiet in everyday code:

- **Inferred modes.** The compiler inspects how each variable or parameter is used and works out whether it reads, mutates, or takes ownership.
- **Scoped borrows.** Borrows live only inside function bodies (parameters, locals, and return values) and can never be stored inside struct fields or collections, so lifetime annotations are never needed.

## Stack and heap from first principles

To understand why ownership matters, it helps to know the two regions where a program keeps its data:

- **The stack** is a small, contiguous scratchpad owned by the currently running function. When a function is called, space for its local variables is reserved by moving a single pointer; when the function returns, that space disappears in one instruction. Stack allocation is essentially free, and data on the stack sits next to itself in CPU cache. The catch is that the compiler must know the size of every stack value up front, and the value cannot outlive the function call that created it.
- **The heap** is a large pool of memory managed by an allocator. Values whose size changes at run time (like a growable array `T[]` or a `Map`), or values that need to live longer than one function call, store their contents on the heap. Heap memory stays alive until something explicitly frees it.

In Jolt, plain objects, classes, fixed-size arrays (`Array<T, N>`), and primitive numbers live **inline** on the stack or directly inside their parent object, with no hidden heap header. Heap allocation appears only where a type genuinely requires it: growable collections (`T[]`, `Map`, `Set`), strings created at run time, recursive optional fields (`Tree?`), stored interface values (`Shape`), kept closures, `Promise`, `Channel`, and `Shared`. When an owner leaves scope, Jolt frees any heap memory it owns right away.

## Where a borrow can live

Before walking through the eight rules, keep one map in mind. A borrow is allowed anywhere the compiler can see its start and end inside a single function body, and forbidden anywhere a value escapes into longer-lived storage:

| Place | Borrow allowed? |
| --- | --- |
| Function parameter | Yes |
| Local variable | Yes |
| Loop variable | Yes |
| Result of a function or method | Yes |
| Closure held in a local or passed as an argument | Yes |
| View or iterator held in a local or passed as an argument | Yes |
| Field of an object or class | No: fields own their values |
| Element of an array, `Map`, or `Set` | No: collections own their values |
| Closure that is kept | No: it owns what it uses |
| Task that is not awaited where it is created | No: it owns what it uses |

Two terms appear throughout the rules:

- **Kept** means a value outlives the expression that made it: it is returned as an owned value, stored in a field or collection, sent on a channel, or captured by something else that is kept.
- **A value that holds a borrow** is a slice view (`buffer.view(0, 4)`), a collection iterator (`map.keys()`), or a borrowing closure. It may live in a local or be passed as an argument, and a view may be returned from a function, but it can never be kept in a field or collection.

## The eight ownership rules

### Rule 1: Every object has one owner

An object starts life with a single owner. Binding a whole variable to a new variable (`const b = a` or `let b = a`) **moves** ownership to the new name, and the old name can no longer be used. Small, cheap values copy instead, and `.clone()` creates an independent duplicate when you want two owners.

```ts
let x = 5;
let y = x;

type User = { name: string; age: number };

const a: User = { name: "ada", age: 36 };
const b = a;
b.age += 1;
const c = b.clone();

const n = b.age;
const s = b.name;
```

- **Copied types:** `number`, sized integers and floats (`i8` through `i128`, `u8` through `u128`, `isize`, `usize`, `f32`, `f64`), `boolean`, `string`, `null`, and the small handle types `Shared<T>`, `Channel<T>`, `Handle<T>`, `StringPos`, and `Pointer<T>`. Calling `.clone()` on a copied type returns the value itself so generic code can clone uniformly.
- **Moved or borrowed types:** objects, arrays, tuples, `Map`, `Set`, class instances, and closures.
- **`const` vs `let`:** `const` prevents reassigning the variable itself; it does not freeze the object's fields. A module-level `const` is the one exception: it is deeply read-only so any task can read it safely without locks, and Jolt has no global mutable state.
- **Fixed role per variable:** A variable is either an owner or a borrow for its whole life, determined at declaration. Assigning to an owner moves the new value in and frees the old one, while a borrow can be re-pointed to another object (such as `cur = cur.next`). A parameter holding an object cannot be reassigned unless marked `own`.

### Rule 2: The compiler works out how each name uses its object

You rarely have to annotate whether a parameter or local variable reads, mutates, or consumes an object. The compiler determines the mode from the body:

| What the code does through the name | Inferred mode | Effect on the original |
| --- | --- | --- |
| Only reads | Read borrow | Still usable |
| Changes fields or elements | `mut` borrow | Still usable, and sees the changes |
| Stores it or otherwise keeps it | Move (`own`) | No longer usable |

```ts
function greet(user: User): string {
  return `hello ${user.name}`;
}

function birthday(user: User): void {
  user.age += 1;
}

function archive(store: User[], user: User): void {
  store.push(user);
}

const u: User = { name: "ada", age: 36 };
greet(u);
birthday(u);
archive(store, u);
greet(u); // error: `u` was moved into `archive`
```

Local variables follow the same principle. Declaring a `const` from a field (`app.config`), an element (`users[0]`), a view (`mut arr.slice(0, 4)`), or a borrowed call result (`registry.get(42)`) borrows that location without copying, unless the name is kept, widened to a broader type (`const maybe: User? = order.customer`), or chosen from a conditional (`const chosen = first ? a : b`). A `let` binding always owns its value.

You may move a value out of something you own, and doing so consumes the parent: returning or pushing `order.customer`, spreading `{ ...order }`, consuming elements in `for (const u of users) store.push(u)`, or concatenating arrays of owned objects uses up the source and frees any remaining fields. When you want to extract a value from a borrowed place without consuming its parent, use `array.drain()` (which leaves an empty array) or `field.take()` on an optional field (which leaves `null`).

If a value is moved on only one branch of an `if`, or picked with `? :` or `??` and moved, the compiler treats it as unavailable afterward until a `let` variable is given a fresh value:

```ts
let draft: User = { name: "ada", age: 36 };
if (ready) {
  cache.latest = draft;
}
console.log(draft.name); // error: `draft` may have moved into `cache.latest`
draft = { name: "bob", age: 41 };
console.log(draft.name);
```

When there is no function body for the compiler to inspect (interfaces, stored function types, `@extern("C")` declarations), or when a function intentionally takes ownership of an argument and returns it or part of it, write `mut` or `own` explicitly. An unmarked parameter defaults to a read borrow.

```ts
interface Sink {
  write(mut this, own chunk: Bytes): void;
}

function normalize(own u: User): User {
  if (u.name === "") {
    u.name = "anon";
  }
  return u;
}
```

A written mode is a contract checked against the body: `own` always consumes the caller's argument even if the body only reads it, and `mut` always counts as a mutation at the call site while forbidding the body from keeping the argument.

### Rule 3: Functions can return a borrow

A function that returns one of its parameters, or a field or element inside one, returns a borrow pointing straight into the caller's argument. Nothing is copied.

```ts
class Registry {
  private users: Map<u64, User> = new Map();

  get(id: u64): User? {
    return this.users.get(id);
  }
}

function older(a: User, b: User): User {
  return a.age > b.age ? a : b;
}
```

- The returned borrow is tied to every argument it could have come from (`older(x, y)` borrows from both `x` and `y`), protecting them while the result is in use.
- Returning a copied type (such as `user.name` or a number) returns a copy, not a borrow. `null` is not an object, so returning `null` on one branch and a borrow on another works cleanly for `T?` results (`find`, `at`, `Map.get`).
- A borrowed result cannot be stored in a field or collection without `.clone()`.
- Every return path of a function must agree: either every path returns a borrow, or every path returns an owned value. Mixing a borrowed return with a freshly created object triggers `mixed-result`.
- In a bodyless signature (such as an interface method), write `ref` before the return type (`get(id: u64): ref User?`). An `async` function always returns an owned value because its result arrives after the call frame has ended.
- A temporary value lives as long as a local variable borrows from it (`const first = loadUsers()[0]` keeps the array alive until `first` is last used).

### Rule 4: A borrow never goes into a field or a collection

Object fields, class fields, arrays, maps, and sets always own their values. Trying to store a borrow in one is a compile error (`moved-out-of-borrow`) suggesting `.clone()`.

```ts
type Cache = { latest: User };

const u = registry.get(42);
cache.latest = u; // error: `u` is borrowed from `registry`
```

This single restriction is why Jolt needs no lifetime annotations. Because a borrow can never hide inside a struct or collection, the compiler never has to track lifetimes across arbitrary data structures; every borrow starts and ends inside one visible function body.

### Rule 5: While a borrow is in use, its source is protected

A borrow stays active from the line where it is created to the line where it is last used (lexical last-use tracking, not always the end of the block). While active:

- A **read borrow** freezes its source: other code may read the source, but cannot mutate, move, or free it.
- A **`mut` borrow** is exclusive: no other name may read or write the source while the `mut` borrow is live.

```ts
const first = users[0];
users.push(newUser); // error: `users` is borrowed by `first`
console.log(first.name);

const second = users[0];
console.log(second.name);
users.push(newUser);
```

Why does the first block fail while the second succeeds? Calling `users.push(newUser)` might grow the array by allocating a larger buffer on the heap and freeing the old one. If `first` were still used afterward, it would point at freed memory (a classic use-after-free bug). In the second block, `second` is never used after `console.log`, so the borrow ends before `push` runs.

The checker understands structure with high precision:

- **Disjoint paths:** Sibling fields (`bank.checking` and `bank.savings`) and distinct constant index slots (`0` through `15`, as well as destructured tuples) can be borrowed and mutated at the same time. Dynamic indices (`accts[i]` and `accts[j]`) overlap because the compiler cannot prove `i !== j` statically; use `accts.swap(i, j)` or `accts.pair(i, j, (x, y) => ...)` instead.
- **Path-sensitive null borrows:** When a nullable borrow is proven `null` on a branch, the borrow does not hold on that branch, so you can mutate its source immediately (for instance, inserting into a cache inside `if (existing === null)`).
- **Narrowing invalidation:** Control-flow narrowing (`if (s.nick !== null)`) ends as soon as `s` or `s.nick` is mutated, so stale null checks cannot survive a mutation.
- **Call aliasing and evaluation order:** Arguments are evaluated left to right, so a later argument cannot move or replace an object already borrowed by an earlier argument, and a single object cannot be passed twice if either parameter mutates or moves it.

### Rule 6: Loops and closures

Loops and closures follow the same ownership model rather than inventing separate rules.

A `for...of` loop borrows its collection for the duration of the loop, preventing mutations like `users.push(...)` during iteration. If the loop body keeps each element (for example, pushing it into another owned array), the loop consumes the entire collection, which is allowed only when the collection is owned.

A **closure** behaves like an object whose captured variables are its fields, and calling it behaves like a method call:

| What the closure body does to captures | Closure mode | How it can be called |
| --- | --- | --- |
| Only reads captures | Read | Any number of times, even concurrently across tasks |
| Mutates captures | `mut` | Any number of times, one call at a time |
| Moves a capture away | `own` | At most once |

- A **local closure** (held in a `const` or passed directly as a callback) borrows outer variables in place, and its reads or mutations take effect at the call site rather than at declaration.
- A **kept closure** (returned, assigned to a `let`, stored in a field, or sent to a detached task) owns every variable it captures, including numbers and strings, so outer code cannot keep using a mutated capture afterward. A kept read-only closure is immutable and cheap to share across tasks.
- A borrow handed into a callback cannot escape outside that callback (for example, `users.map((u) => u.address)` is rejected because the new array would have to own borrowed addresses).

### Rule 7: Memory is freed when the owner's scope ends

When an owner leaves scope, Jolt runs cleanup deterministically in reverse declaration order. Early returns from `if` or `try` run the exact same cleanup path, so resources never leak on error paths.

Classes that hold system resources (such as a temporary file, socket, or OS handle) define `[Symbol.dispose](): void`. Unlike JavaScript's `using` declaration, you do not have to remember a special keyword at the call site: the compiler invokes `[Symbol.dispose]()` automatically whenever an owned instance goes out of scope. Calling `[Symbol.dispose]()` directly is a compile error, and the method must return `void` and never move fields out of `this`.

```ts
import { Fs } from "std/fs";

class TempFile {
  constructor(public path: string) {}

  [Symbol.dispose](): void {
    Fs.remove(this.path) catch {};
  }
}
```

#### Stricter consumption with `@mustUse` and `@linear`

Automatic cleanup works well when a resource has one obvious teardown action (closing a file). Sometimes silently dropping a value is itself a bug. Two attributes let libraries opt into stricter checks:

- **`@mustUse`** (or `@mustUse("reason")`) warns (`must-use`) when a caller ignores a return value from a marked function, method, or type. Intentional discards bind explicitly to `_` (`const _ = tryLock()`).
- **`@linear`** marks a `class` whose instances must be explicitly consumed by an `own this` method on every control-flow path, including early exits from `try`. For example, a database transaction must call either `tx.commit()` or `tx.rollback()`. Dropping a `@linear` value at scope exit or binding it to `_` is an `unused-linear` compile error, and a `@linear` class cannot define `[Symbol.dispose]()`.

```ts
@linear
class Tx {
  constructor(public id: number) {}

  commit(own this): void {}
  rollback(own this): void {}
}

function finish(ok: boolean): void {
  const tx = new Tx(1);
  if (ok) {
    tx.commit();
  } else {
    tx.rollback();
  }
}
```

### Rule 8: Shared ownership is opt-in

Single ownership handles trees, arrays, request pipelines, and almost all application state cleanly, but graphs, doubly linked structures, and cross-task caches genuinely need multiple references to one node. Jolt makes shared ownership explicit in the type so its cost is always visible:

- **`Shared<T>`** and **`Weak<T>`** provide thread-safe shared ownership with scoped `read` and `update` locks, using `Weak<T>` to break parent-child cycles. See [Concurrency Model](concurrency-model.md).
- **`Pool<T>`** and **`Handle<T>`** (from `std/collections`) provide generational arena storage for graphs and parent-linked trees without reference counting or locks. The pool owns every node, and each `Handle<T>` carries a slot index plus a generation counter so lookups on removed nodes safely return `null` even after a slot is reused.

```ts
import { Pool, Handle } from "std/collections";

type Node = {
  name: string;
  parent: Handle<Node>?;
  children: Handle<Node>[];
};

function buildTree(): void {
  const nodes = new Pool<Node>();
  const root = nodes.add({ name: "root", children: [] });
  const leaf = nodes.add({ name: "leaf", parent: root, children: [] });
  nodes.get(root)!.children.push(leaf);
  nodes.remove(leaf);
}
```

## Under the hood: runtime memory machinery

Most Jolt values use single ownership and require zero reference counting at run time. A few types do share heap buffers (immutable `string` slices, kept read-only closures, heap boxes, and `Shared<T>`), and programs that allocate heavily still need a fast allocator. Jolt's runtime (`lib/core/memory.jt`) uses four targeted designs to keep heap work predictable and fast.

### Reference counting with a 1-bit multi-threaded flag

Traditional automatic reference counting (ARC) has a notorious dilemma: if you use ordinary non-atomic integer increments (`count += 1`), sharing a string or closure across two CPU cores causes a data race; if you always use atomic CPU instructions (`lock xadd` on x86_64), every single-threaded string copy pays an expensive memory barrier.

Jolt resolves this with a **1-bit multi-threaded flag** (`RC_MT_BIT`) stored inside the reference count word itself:

1. Every newly allocated reference-counted block starts with `RC_MT_BIT` cleared (`count = 1`).
2. While the bit is clear, retaining and releasing the block uses ordinary non-atomic reads and writes, running at full single-threaded speed with zero synchronization overhead.
3. The moment a value crosses a task boundary (sent over a `Channel`, captured into a spawned task, or placed in `Shared<T>`), the runtime sets `RC_MT_BIT` on the block and any nested reference-counted blocks it reaches.
4. Once `RC_MT_BIT` is set, all subsequent retains and releases switch to atomic operations, with a fast acquire-load check when releasing the last reference.

Single-threaded programs never pay for atomic reference counting, while multi-core programs remain completely race-free.

### TLS superblock slab allocator

Calling the operating system's general-purpose `malloc` and `free` for every tiny heap box or closure frame adds lock contention and allocator bookkeeping overhead. Jolt's runtime places a **thread-local storage (TLS) superblock slab allocator** in front of the OS allocator for small and medium blocks (bucketed in 10 size classes from 32 bytes upward):

- Each OS thread maintains its own thread-local free lists, so allocating and freeing on the same thread touches no locks and no shared cache lines.
- Memory is requested from the OS in 256 KiB **superblocks**, each divided into 16 aligned 16 KiB **chunks**. Because every chunk is aligned to a 16 KiB boundary, finding a block's chunk header from any pointer takes a single bitwise mask (`addr & ~0x3fff`), with no extra pointer stored per allocation.
- If a value is allocated on Thread A and freed later on Thread B (common in producer-consumer pipelines), Thread B does not fight Thread A for a lock on every free; it buffers cross-thread frees in a small per-thread batch table and flushes them in groups back to the owning chunk.

In addition, the compiler pairs this allocator with escape analysis (promoting short-lived boxes to the stack) and Perceus-style in-place reuse (reusing a uniquely owned heap block whose reference count just dropped to 1 instead of freeing and reallocating).

### Scoped bump allocation with `Arena`

When a phase of work (such as parsing one HTTP request or building one frame of geometry) allocates many short-lived buffers and throws them all away together, freeing objects individually is wasted effort. `Arena` in `std/mem` reserves a contiguous region and allocates by bumping a single offset forward. Calling `arena.reset()` reclaims the entire region in one step, and `new Arena(bytes)` releases its backing memory automatically when it leaves scope.

Using `arena.slice<T>(count, fill)` returns a bounds-checked `mut View<T>?` that borrows the arena, so Jolt's borrow checker stops you from calling `arena.reset()` while any slice into the arena is still in use. `Arena.fromBuffer(...)` also runs over a caller-provided stack array, making it usable in freestanding builds with no heap allocator at all. See [Optimize Memory and Speed](../how-to/optimize-memory-and-speed.md) and [Reference: `std/mem`](../reference/std/mem.md).

### Structure-of-Arrays with `MultiArray<T>`

In a standard array of objects (`Particle[]`), all fields of one particle sit side by side in memory (Array-of-Structures, or AoS). If a hot loop updates only `x` and `vx` across a million particles while ignoring `y`, `color`, and `label`, the CPU still pulls all those unused fields into its cache lines and struggles to vectorize the loop with SIMD instructions.

`MultiArray<T>` (from `std/collections`) is a compiler-backed **Structure-of-Arrays (SoA)** container. Instead of one array of structs, the compiler stores one contiguous array per field of `T` and keeps all column lengths synchronized through `push`, `pop`, `set`, and $O(1)$ `swapRemove`:

```ts
import { MultiArray } from "std/collections";

type Particle = { x: f64; y: f64; vx: f64 };

function step(particles: MultiArray<Particle>): void {
  const xs = mut particles.columns.x;
  const vx = particles.columns.vx;
  for (let i: usize = 0; i < (xs.length as usize); i += 1) {
    xs[i] += vx[i];
  }
}
```

Because `particles.columns.x` and `particles.columns.vx` are disjoint field paths, Rule 5 lets you hold a mutable view of `x` and a read-only view of `vx` at the same time, while preventing any `push` or `swapRemove` until both views finish. Every element of `xs` sits contiguously in cache, giving LLVM clean loops to auto-vectorize.

## What the checker has to do

All of Jolt's compile-time ownership checks reduce to four focused analyses:

1. **Mode inference.** For each parameter and local variable, find its strongest use: read, then `mut`, then `own`. Calls to other functions inherit those functions' inferred modes. When functions call each other recursively (mutual recursion), the checker solves the strongly connected group together by repeating mode propagation until a fixed point is reached and no mode changes. Closure call modes are inferred the same way from how the body uses captured variables. Generic functions and higher-order functions taking callbacks are inferred per concrete type or closure passed to them.
2. **Move tracking.** For each owned variable, track along the control-flow graph whether it is live or moved at every point. Moving an object on one branch of an `if` marks it unavailable after the merge unless reassigned.
3. **Borrow tracking.** For each borrow, record which source path it borrows from and the point where it is last used. Reject any conflicting read, write, move, or resize of the source in between, as required by Rule 5. A call's borrowed result inherits the parameter sources recorded in the callee's summary.
4. **Keep check.** Verify that no borrow ever flows into a struct field, collection element, kept closure, or detached task.

Each function is checked independently against a compact summary of every function it calls: the inferred mode of each parameter and which parameters its return value may borrow from. The compiler computes and caches these summaries automatically (see [Architecture and Roadmap](architecture-and-roadmap.md#deep-modules-connected-by-queries)). Because Rule 4 keeps borrows out of fields and collections, those summaries never need lifetime parameters.

For syntax details and practical tuning recipes, see [Reference: Types](../reference/types.md), [Reference: Attributes](../reference/attributes.md), and [Optimize Memory and Speed](../how-to/optimize-memory-and-speed.md).
