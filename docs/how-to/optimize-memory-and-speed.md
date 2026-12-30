# Optimize Memory and Speed

Practical recipes for eliminating unnecessary heap allocations and clones, improving CPU cache locality with arenas and Structure-of-Arrays layouts, controlling struct alignment, and squeezing maximum speed out of LLVM with release flags and Profile-Guided Optimization (PGO).

## Avoid unnecessary clones with borrows and `own`

By default, Jolt passes objects, arrays, maps, and classes by borrow (a zero-cost pointer with no copy) whenever a function only reads or mutates them. You only pay for a copy when you call `.clone()`.

1. **Let functions borrow instead of cloning at the call site.** Read-only and mutating parameters infer read or `mut` borrows automatically.
2. **Transfer ownership with `own`** when transforming a value in place and returning it, or when moving elements out of an owned container (`arr.drain()` or `field.take()`).
3. **Run `jolt lint`** to spot redundant `.clone()` calls automatically.

```ts
type Order = {
  id: u32;
  tags: string[];
};

function countTags(order: Order): usize {
  return order.tags.length as usize;
}

function addTag(mut order: Order, tag: string): void {
  order.tags.push(tag);
}

function normalize(own order: Order): Order {
  if (order.tags.length === 0) {
    order.tags.push("default");
  }
  return order;
}

function main(): void {
  const raw: Order = { id: 1, tags: [] };
  const order = normalize(raw);
  addTag(order, "fast");
  console.log(`order ${order.id} has ${countTags(order)} tags`);
}
```

Use `@mustUse` on functions whose return values should not be ignored, and `@linear` on resource classes (such as transactions) that must be explicitly consumed instead of silently dropped at scope exit.

## Allocate temporary data in bulk with `Arena`

When a request handler or loop creates many short-lived scratch buffers, `Arena` from `std/mem` allocates by bumping a single pointer and frees everything at once with `arena.reset()`.

Use `arena.slice<T>(count, fill)` for safe, bounds-checked, initialized slices of plain data (numbers, booleans, enums, fixed arrays, or plain structs with no heap fields). The returned `mut View<T>?` borrows the arena, so the compiler rejects `arena.reset()` while any slice is still in use.

```ts
import { Arena } from "std/mem";

function processBatch(mut scratch: Arena, count: usize): u32 {
  const buf = scratch.slice<u32>(count, 0);
  if (buf === null) {
    return 0;
  }
  let sum: u32 = 0;
  for (let i: usize = 0; i < count; i += 1) {
    buf[i] = (i as u32) * 3;
    sum += buf[i];
  }
  return sum;
}

function main(): void {
  const arena = new Arena(64 * 1024);
  const first = processBatch(arena, 100);
  arena.reset();
  const second = processBatch(arena, 200);
  arena.reset();
  console.log(`${first} ${second}`);
}
```

## Improve cache locality with `MultiArray<T>` and `View<T>`

In an ordinary array of structs (`Particle[]`), iterating over `x` and `vx` loads unused fields (`y`, `vy`, `life`) into CPU cache lines. `MultiArray<T>` from `std/collections` stores one contiguous array per field (Structure-of-Arrays) so hot loops pack only the fields they touch and auto-vectorize cleanly.

Access columns through `particles.columns.<field>` (a `View<FieldType>`) or `mut particles.columns.<field>` (a `mut View<FieldType>`). Jolt's field-path borrow checker allows borrowing disjoint columns at the same time while preventing resizing while a view is live.

```ts
import { MultiArray } from "std/collections";

type Particle = {
  x: f32;
  y: f32;
  vx: f32;
  vy: f32;
};

function stepX(mut particles: MultiArray<Particle>, dt: f32): void {
  const xs = mut particles.columns.x;
  const vx = particles.columns.vx;
  for (let i: usize = 0; i < (xs.length as usize); i += 1) {
    xs[i] += vx[i] * dt;
  }
}

function sumView(values: View<f32>): f32 {
  let total: f32 = 0.0;
  for (const v of values) {
    total += v;
  }
  return total;
}

function main(): void {
  const particles = new MultiArray<Particle>();
  particles.push({ x: 1.0, y: 2.0, vx: 0.5, vy: -1.0 });
  particles.push({ x: 3.0, y: 4.0, vx: 1.5, vy: 0.25 });

  stepX(particles, 2.0);
  console.log(sumView(particles.columns.x));
}
```

For ordinary arrays and byte buffers, pass `buf.view(start, end)` or `buf.slice(start, end)` (`View<T>`) instead of copying sub-arrays.

## Keep fixed-size buffers on the stack with `Array<T, N>`

When a buffer's length is known at compile time (hashes, headers, small lookup tables, matrices), use `Array<T, N>`. It lives inline on the stack or inside an enclosing object with zero heap allocation.

```ts
function averageBuckets(counts: View<u32>): u32 {
  let total: u32 = 0;
  for (const c of counts) {
    total += c;
  }
  const n = counts.length as u32;
  return n > 0 ? total.div(n) : 0;
}

function main(): void {
  let buckets: Array<u32, 4> = Array.fill(0);
  buckets[0] = 10;
  buckets[1] = 20;
  buckets[2] = 30;
  buckets[3] = 40;
  console.log(averageBuckets(buckets));
}
```

Use `.div(b)` and `%` on sized integers (`u32`, `i64`, `usize`) for integer division and remainder; `/` always computes floating-point `number` (`f64`). For tight hash or checksum loops where wrapping overflow is intentional, use `wrap.add` / `wrap.mul` from `std/math`.

## Control struct layout and cache-line alignment

By default, Jolt reorders fields to minimize padding. When matching binary formats or preventing false sharing (two CPU cores updating counters on the same 64-byte cache line), apply `@layout("C")`, `@packed`, or `@align(N)`:

```ts
import { Atomic, alignOf, sizeOf } from "std/mem";

@packed
type WireHeader = {
  kind: u8;
  length: u32;
};

@layout("C")
@align(64)
class PaddedCounter {
  value: Atomic<u64>;

  constructor() {
    this.value = new Atomic<u64>(0);
  }
}

function main(): void {
  console.log(`wire=${sizeOf<WireHeader>()}B align=${alignOf<WireHeader>()}B`);
  console.log(`counter=${sizeOf<PaddedCounter>()}B align=${alignOf<PaddedCounter>()}B`);
}
```

## Build with `--release`, `--cpu`, and PGO

Debug builds skip heavy LLVM optimizations for fast iteration. Always benchmark and ship with `--release` (which enables LLVM `-O3`, whole-program LTO, dead-code elimination, and core runtime bitcode inlining):

```bash
jolt build --release src/main.jt -o app
jolt build --release --cpu native src/main.jt -o app-native
jolt build --release --cpu x86-64-v3 --jobs 8 src/main.jt -o app-v3
```

- `--cpu native` emits instructions for the current machine (such as AVX2 or NEON). Omit it for portable binaries.
- `--jobs <n>` parallelizes LLVM code generation across `<n>` codegen units on large projects.

For hot production workloads, run two-step Profile-Guided Optimization (PGO) so LLVM optimizes branch layouts and inlining using real execution frequencies:

```bash
jolt build --release --pgo-gen src/main.jt -o app-gen
LLVM_PROFILE_FILE=app.profraw ./app-gen
llvm-profdata merge -output=app.profdata app.profraw
jolt build --release --pgo-use app.profdata src/main.jt -o app
```

Verify improvements with `jolt bench --save` and `jolt bench --compare`; see [Testing and Debugging](testing-and-debugging.md#run-benchmarks-and-compare-against-a-baseline).

## Next steps

- How ownership, borrows, and Perceus reuse work under the hood: [Memory and Ownership](../explanation/memory-and-ownership.md)
- Low-level layout, views, and math details: [Low-Level Reference](../reference/low-level.md)
- `MultiArray`, `Deque`, `Pool`, and `PriorityQueue`: [`std/collections` reference](../reference/std/collections.md)
