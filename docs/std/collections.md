# Module `std/collections`

```ts
import {
  Deque,
  Handle,
  MultiArray,
  Pool,
  PriorityQueue,
} from "std/collections";
```

While Jolt's prelude provides dynamic arrays (`T[]`), `Map<K, V>`, and `Set<T>`, systems code frequently needs queues with fast front removal, heap-ordered work lists, stable handles into graphs and object pools without reference cycles, or cache-friendly Structure-of-Arrays (SoA) storage. `std/collections` supplies these structures.

## `Deque<T>`

`Deque<T>` is a double-ended queue supporting amortized $O(1)$ insertion and removal at both ends. Prefer `Deque<T>` over `T[]` whenever you consume items from the front of a queue, since `Array.shift()` shifts remaining elements in linear time.

Construct an empty queue with `new Deque<T>()`. Check size with `deque.length` or `deque.isEmpty()`. Append or prepend elements with `pushBack(value: T)` and `pushFront(value: T)`. Remove elements from either end with `popFront(): T?` and `popBack(): T?`, or borrow the end elements without removing them using `peekFront(): T?` and `peekBack(): T?`. Call `clear()` to release all stored items.

```ts
import { Deque } from "std/collections";

function main(): void {
  const queue = new Deque<string>();
  queue.pushBack("second");
  queue.pushFront("first");
  queue.pushBack("third");

  while (!queue.isEmpty()) {
    const next = queue.popFront();
    if (next !== null) {
      console.log(next);
    }
  }
}
```

## `Pool<T>` and `Handle`

Because Jolt manages memory through single ownership rather than a garbage collector, cyclic graphs or parent-child trees cannot hold direct owning references back to one another. `Pool<T>` solves this cleanly: the pool owns every node in a contiguous slot array, and callers refer to entries through lightweight generational `Handle` values containing `index: number` and `generation: number`.

When you insert an item with `insert(value: T): Handle`, the pool reuses a freed slot if one is available and returns a fresh `Handle`. Removing an entry via `remove(handle: Handle): T?` bumps that slot's generation counter, so any stale handle kept elsewhere safely observes `has(handle) === false` and `get(handle) === null` instead of accidentally aliasing a newer object. Use `set(handle: Handle, value: T): boolean` to replace a live entry in place, and check occupancy with `length` and `isEmpty()`.

```ts
import { Pool, Handle } from "std/collections";

type Node = { label: string; parent: Handle? };

function main(): void {
  const nodes = new Pool<Node>();
  const root = nodes.insert({ label: "root", parent: null });
  const child = nodes.insert({ label: "child", parent: root });

  const item = nodes.get(child);
  if (item !== null) {
    console.log(item.label);
  }

  nodes.remove(child);
  console.log(nodes.has(child));
}
```

## `PriorityQueue<T>`

`PriorityQueue<T>` is a binary min-heap parameterized by a comparator function `(a: T, b: T) => number` passed to `new PriorityQueue<T>(compare)`. Whenever `compare(a, b) < 0`, `a` has higher priority and is popped before `b`.

Insertion (`push(value: T)`) and minimum extraction (`pop(): T?`) both run in $O(\log n)$ time. Use `peek(): T?` to inspect the highest-priority element in $O(1)$ time without removing it, `length` and `isEmpty()` to check size, and `clear()` to discard all queued entries.

```ts
import { PriorityQueue } from "std/collections";

type Job = { name: string; priority: number };

function main(): void {
  const jobs = new PriorityQueue<Job>((a, b) => a.priority - b.priority);
  jobs.push({ name: "email", priority: 3 });
  jobs.push({ name: "alert", priority: 1 });
  jobs.push({ name: "report", priority: 2 });

  while (!jobs.isEmpty()) {
    const job = jobs.pop();
    if (job !== null) {
      console.log(`${job.priority}: ${job.name}`);
    }
  }
}
```

## `MultiArray<T>`

`MultiArray<T>` is a compiler-backed Structure-of-Arrays (SoA) container for any `type` object or `class` with fields. Instead of storing an array of structs, the compiler stores one separate contiguous array per field of `T`, improving cache density and auto-vectorization when hot loops touch only a subset of fields.

Construct an empty container with `new MultiArray<T>()` and keep all columns synchronized with `push(value: T)`, `pop(): T?`, `get(index): T`, `set(index, value: T)`, `swapRemove(index): T?` ($O(1)$ removal that moves the last row into `index`), `clear()`, `clone()`, `length`, and `isEmpty()`.

Access individual columns by field name through `multi.columns.<field>` (a read-only `View<FieldType>`) or `mut multi.columns.<field>` (a mutable `mut View<FieldType>`), or update elements directly with `multi.columns.<field>[i] = value`. Because column views cannot push or pop, column lengths stay in lockstep, and Jolt's field-path borrow checker allows borrowing disjoint columns simultaneously (such as mutating `columns.x` while reading `columns.vx`) while rejecting resizing while any column view is live.

```ts
import { MultiArray } from "std/collections";

type Particle = { x: f64; y: f64; vx: f64 };

function main(): void {
  const particles = new MultiArray<Particle>();
  particles.push({ x: 1.0, y: 2.0, vx: 0.5 });
  particles.push({ x: 3.0, y: 4.0, vx: 1.0 });

  const xs = mut particles.columns.x;
  const vx = particles.columns.vx;
  for (let i: usize = 0; i < (xs.length as usize); i += 1) {
    xs[i] += vx[i];
  }
  const _removed = particles.swapRemove(0);
  console.log(`${particles.length} ${particles.columns.x[0]}`);
}
```

For standard arrays, maps, and sets, see [Types: Arrays, `Map`, and `Set`](../guide/types.md#arrays-map-and-set). For a larger multi-core example combining `PriorityQueue` and `Pool`, see [`examples/job_scheduler.jt`](../../examples/job_scheduler.jt).
