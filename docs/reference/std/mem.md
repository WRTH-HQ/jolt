# Module `std/mem`

Compile-time layout queries (`sizeOf`, `alignOf`), alignment utilities (`Mem`), bump allocators (`Arena`), lock-free atomics (`Atomic<T>`), raw pointers (`Pointer<T>`), manual heap allocation (`alloc`, `realloc`, `free`), volatile I/O (`volatile`), and inline assembly (`asm`). Works in freestanding (`"runtime": "none"`) builds. Third-party dependencies require the `unsafe` permission in `jolt.json`.

## Import

```ts
import {
  Arena,
  Atomic,
  Mem,
  Pointer,
  alignOf,
  alloc,
  asm,
  free,
  realloc,
  sizeOf,
  volatile,
} from "std/mem";
```

## Safe APIs (no `unsafe` required)

### Layout and alignment

| Signature | Description |
| --- | --- |
| `sizeOf<T>(): usize` | Compile-time byte size of `T` (including padding) |
| `alignOf<T>(): usize` | Compile-time byte alignment of `T` |
| `Mem.isAligned(address: usize, align: usize): boolean` | Tests whether `address` is aligned to `align` |
| `Mem.alignDown(address: usize, align: usize): usize` | Rounds `address` down to nearest multiple of `align` |
| `Mem.alignUp(address: usize, align: usize): usize` | Rounds `address` up to nearest multiple of `align` |

### `Atomic<T>`

Inline lock-free sequentially consistent atomic for `i8`..`i64`, `u8`..`u64`, `isize`, `usize`, and `boolean`:

| Signature | Description |
| --- | --- |
| `new Atomic<T>(initial: T)` | Initializes inline atomic cell |
| `load(): T` / `store(value: T): void` | Atomic read and write |
| `exchange(value: T): T` | Atomically swaps value and returns previous |
| `compareExchange(expected: T, desired: T): boolean` | CAS swap; returns `true` on success |
| `add`, `sub`, `and`, `or`, `xor` | Integer atomic read-modify-write returning previous value |

### `Arena`

Scoped bump allocator releasing its backing memory automatically via `[Symbol.dispose]()`:

| Signature | Description |
| --- | --- |
| `new Arena(capacityBytes: usize)` | Heap-backed bump allocator |
| `Arena.fromBuffer(ptr: Pointer<u8>, capacityBytes: usize): Arena` | Bump allocator over caller-provided memory (freestanding-safe) |
| `slice<T>(count: usize, fill: T): mut View<T>?` | Allocates initialized bounds-checked mutable view of plain value type `T`; borrows `arena` so `reset()` cannot invalidate live views |
| `alloc<T>(count: usize): Pointer<T>?` | Allocates uninitialized raw memory (`null` if out of capacity) |
| `reset(): void` | Reclaims all bump allocations for reuse (blocked while any `slice` is live) |

## `unsafe` APIs

Require `"unsafe": true` in `jolt.json` and an `unsafe` expression or block at the call site:

### `Pointer<T>`

`Copy` raw address with no ownership or borrow tracking (`Pointer<T>?` uses a zero-overhead null representation):

| Operation | Requires `unsafe` | Description |
| --- | --- | --- |
| `array.pointer()` | No | Pointer to first element of `T[]`, `Array<T, N>`, or `View<T>` |
| `Pointer.null<T>()` | No | Null pointer |
| `Pointer.of(x)` | No | Pointer to storage of `x` (compile error on `@packed` fields) |
| `Pointer.fromAddress<T>(addr: usize)` | No | Pointer from a raw integer address |
| `p.address()` / `p.isNull()` | No | Raw `usize` address / null test |
| `p.add(n)` / `p.offset(n)` | No | Advances pointer by `n` elements of `sizeOf<T>()` |
| `p.cast<U>()` | No | Reinterprets pointer type as `Pointer<U>` |
| `p.read()` / `p.write(v)` | Yes | Load or store one `T` at offset `0` |
| `p[i]` / `p[i] = v` | Yes | Indexed load or store at element offset `i` |

### Manual heap, volatile I/O, and inline assembly

| API | Description |
| --- | --- |
| `alloc<T>(count: usize): Pointer<T>` | Raw heap allocation for `count` elements of `T` (`unsafe`) |
| `realloc<T>(ptr: Pointer<T>, count: usize): Pointer<T>` | Resizes a raw allocation (`unsafe`) |
| `free<T>(ptr: Pointer<T>): void` | Frees a raw allocation (`unsafe`) |
| `volatile.read<T>(ptr: Pointer<T>): T` / `volatile.write<T>(ptr, value)` | Unoptimized volatile MMIO load or store (`unsafe`) |
| `asm(...)` | Target inline assembly with named `{operand}` bindings (`unsafe`; see [Inline assembly](../low-level.md#inline-assembly-asm)) |

See [Low-Level & C ABI](../low-level.md) for `unsafe` scoping rules, C ABI type mapping, and freestanding (`"runtime": "none"`) mode.

## Example

```ts
import { Arena, Atomic, Mem, alignOf, sizeOf } from "std/mem";

@layout("C")
type PacketHeader = {
  version: u8;
  flags: u8;
  length: u16;
  sequence: u32;
};

function main(): void {
  const bytes = sizeOf<PacketHeader>();
  const align = alignOf<PacketHeader>();
  const aligned = Mem.alignUp(13, 8);

  const counter = new Atomic<u32>(0);
  counter.add(1);

  const arena = new Arena(1024);
  const scratch = arena.slice<u32>(4, 0);
  let total: u32 = 0;
  if (scratch !== null) {
    scratch[0] = 10;
    scratch[1] = 20;
    total = scratch[0] + scratch[1];
  }
  arena.reset();

  console.log(`${bytes} ${align} ${aligned} ${counter.load()} ${total}`);
}
```
