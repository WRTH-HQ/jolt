[← `std` Index](README.md) · [`std/crypto` →](crypto.md)

# Module `std/collections`

```ts
import { Deque, Pool, Handle, PriorityQueue } from "std/collections";
```

General-purpose data structures beyond the built-in `T[]`, `Map<K, V>`, and `Set<T>`.

---

## Class `Deque<T>`

A double-ended queue with amortized $O(1)$ push and pop at both ends.

### Constructor

```ts
const q = new Deque<number>();
```

### Properties & Methods

| Signature | Description |
| --- | --- |
| `get length(): number` | Number of elements currently stored. |
| `isEmpty(): boolean` | Returns `true` if `length === 0`. |
| `pushBack(value: T): void` | Appends `value` to the back of the queue. |
| `pushFront(value: T): void` | Prepends `value` to the front of the queue. |
| `popFront(): T?` | Removes and returns the front element, or `null` if empty. |
| `popBack(): T?` | Removes and returns the back element, or `null` if empty. |
| `peekFront(): T?` | Borrows the front element without removing it, or `null` if empty. |
| `peekBack(): T?` | Borrows the back element without removing it, or `null` if empty. |
| `clear(): void` | Removes all elements and frees their storage. |

### Example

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

---

## Class `Pool<T>` & Class `Handle`

A generational slot allocator for representing trees, graphs, ECS entities, or caches without reference cycles. Each inserted object returns a `Handle` (`index` + `generation`). Removing an entry increments the slot's generation so stale handles safely return `null` instead of aliasing a newly inserted object.

### Class `Handle`

| Field | Type | Description |
| --- | --- | --- |
| `index` | `number` | Slot index inside the owning `Pool<T>`. |
| `generation` | `number` | Monotonic generation counter for stale-handle detection. |

### `Pool<T>` Methods

| Signature | Description |
| --- | --- |
| `get length(): number` | Number of live elements in the pool. |
| `isEmpty(): boolean` | Returns `true` if no live elements remain. |
| `insert(value: T): Handle` | Stores `value` (reusing freed slots when available) and returns its `Handle`. |
| `has(handle: Handle): boolean` | Returns `true` if `handle` still refers to a live entry. |
| `get(handle: Handle): T?` | Borrows the entry for `handle`, or `null` if removed/stale. |
| `set(handle: Handle, value: T): boolean` | Replaces the live entry at `handle`; returns `false` if stale. |
| `remove(handle: Handle): T?` | Removes and returns the entry, invalidating `handle`. |

### Example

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

---

## Class `PriorityQueue<T>`

A binary min-heap ordered by a caller-supplied comparator `(a: T, b: T) => number`. The smallest element according to `compare(a, b) < 0` is always popped first.

### Constructor

```ts
const pq = new PriorityQueue<number>((a, b) => a - b);
```

### Properties & Methods

| Signature | Description |
| --- | --- |
| `get length(): number` | Number of queued items. |
| `isEmpty(): boolean` | Returns `true` if the heap is empty. |
| `peek(): T?` | Borrows the minimum item without removing it, or `null` if empty. |
| `push(value: T): void` | Inserts `value` in $O(\log n)$ time. |
| `pop(): T?` | Removes and returns the minimum item in $O(\log n)$ time, or `null` if empty. |
| `clear(): void` | Empties the heap. |

### Example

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

---

## See Also

- [Types: Arrays, `Map`, and `Set`](../types.md#arrays-map-and-set)
- [Ownership](../ownership.md) — why `Pool<T>` and `Handle` avoid cyclic ownership
- [`examples/job_scheduler.jt`](../../examples/job_scheduler.jt)
