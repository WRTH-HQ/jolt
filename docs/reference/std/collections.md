# Module `std/collections`

Specialized containers complementing built-in `T[]`, `Map<K, V>`, and `Set<T>`: double-ended queues (`Deque<T>`), generational object pools (`Pool<T>`, `Handle`), binary min-heaps (`PriorityQueue<T>`), and Structure-of-Arrays storage (`MultiArray<T>`). No dependency permission required.

## Import

```ts
import {
  Deque,
  Handle,
  MultiArray,
  Pool,
  PriorityQueue,
} from "std/collections";
```

## Types & Methods

### `Deque<T>`

Double-ended queue with amortized `O(1)` insertion and removal at both ends.

| Signature | Description |
| --- | --- |
| `new Deque<T>()` | Creates an empty deque |
| `length: isize` | Number of stored elements |
| `isEmpty(): boolean` | Returns `true` when `length === 0` |
| `pushFront(value: T): void` | Prepends `value` to the front |
| `pushBack(value: T): void` | Appends `value` to the back |
| `popFront(): T?` | Removes and returns front element, or `null` |
| `popBack(): T?` | Removes and returns back element, or `null` |
| `peekFront(): T?` | Borrows front element without removing it, or `null` |
| `peekBack(): T?` | Borrows back element without removing it, or `null` |
| `clear(): void` | Removes and frees all elements |

### `Pool<T>` and `Handle`

Contiguous slot pool with generational handles (`Handle`: `{ index: number; generation: number }`) for graphs and parent-child trees without reference cycles.

| Signature | Description |
| --- | --- |
| `new Pool<T>()` | Creates an empty generational pool |
| `length: isize` | Number of live elements |
| `isEmpty(): boolean` | Returns `true` when `length === 0` |
| `insert(value: T): Handle` | Stores `value` (reusing freed slots with incremented generation) and returns its handle |
| `has(handle: Handle): boolean` | Returns `true` if `handle` refers to a currently live slot |
| `get(handle: Handle): T?` | Borrows the entry for `handle`, or `null` if stale/removed |
| `set(handle: Handle, value: T): boolean` | Replaces a live slot in place; returns `false` if stale |
| `remove(handle: Handle): T?` | Removes entry, increments slot generation, and returns owned value or `null` |

### `PriorityQueue<T>`

Binary min-heap ordered by a user-supplied comparator (`compare(a, b) < 0` means `a` pops before `b`).

| Signature | Description |
| --- | --- |
| `new PriorityQueue<T>(compare: (a: T, b: T) => number)` | Creates an empty min-heap |
| `length: isize` | Number of queued elements |
| `isEmpty(): boolean` | Returns `true` when `length === 0` |
| `push(value: T): void` | Inserts `value` in `O(log n)` time |
| `pop(): T?` | Removes and returns minimum element in `O(log n)` time, or `null` |
| `peek(): T?` | Borrows minimum element in `O(1)` time, or `null` |
| `clear(): void` | Removes all queued elements |

### `MultiArray<T>`

Compiler-backed Structure-of-Arrays (SoA) container for any `type` object or `class` with fields. Stores each field of `T` in its own contiguous column buffer for cache locality and auto-vectorization.

| Signature | Description |
| --- | --- |
| `new MultiArray<T>()` | Creates an empty SoA container |
| `length: isize` | Number of rows across all columns |
| `isEmpty(): boolean` | Returns `true` when `length === 0` |
| `push(value: T): void` | Appends one row across all field columns |
| `pop(): T?` | Removes and returns the last row, or `null` |
| `get(index: isize): T` | Reads row `index` |
| `set(index: isize, value: T): void` | Overwrites row `index` |
| `swapRemove(index: isize): T?` | Removes row `index` in `O(1)` by moving the last row into its slot |
| `columns.<field>` | Read-only `View<FieldType>` of a single field column |
| `mut columns.<field>` | Exclusive mutable `mut View<FieldType>` of a field column (disjoint columns can be borrowed simultaneously) |
| `clone(): MultiArray<T>` | Deep-clones all columns |
| `clear(): void` | Empties all columns |

## Example

```ts
import { Deque, Handle, MultiArray, Pool, PriorityQueue } from "std/collections";

type Node = { label: string; parent: Handle? };
type Particle = { x: f64; y: f64; vx: f64 };

function main(): void {
  const queue = new Deque<string>();
  queue.pushBack("b");
  queue.pushFront("a");
  console.log(queue.popFront() ?? "");

  const nodes = new Pool<Node>();
  const root = nodes.insert({ label: "root", parent: null });
  const child = nodes.insert({ label: "child", parent: root });
  nodes.remove(child);
  console.log(nodes.has(child));

  const pq = new PriorityQueue<number>((a, b) => a - b);
  pq.push(3);
  pq.push(1);
  console.log(pq.pop() ?? 0);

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

See [Types & Collections](../types.md) for built-in `T[]`, `Array<T, N>`, `View<T>`, `Map<K, V>`, and `Set<T>`.
