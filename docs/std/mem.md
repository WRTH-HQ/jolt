# Module `std/mem`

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
  sizeOf,
  volatile,
} from "std/mem";
```

`std/mem` exposes Jolt's low-level memory layout queries, alignment utilities (`Mem`), bump arenas, lock-free atomics, raw pointers, volatile hardware I/O, and inline assembly. Safe layout and synchronization primitives (`sizeOf`, `alignOf`, `Mem.alignUp`, `Mem.alignDown`, `Mem.isAligned`, `Atomic<T>`, and `Arena`) require no `unsafe` block. Raw pointer dereferencing, manual heap allocation (`alloc` and `free`), `volatile` loads and stores, and `asm` require `"unsafe": true` in `jolt.json` and an explicit `unsafe` block at the call site.

## Layout and alignment

`sizeOf<T>(): usize` and `alignOf<T>(): usize` evaluate at compile time to the byte size and alignment of type `T`. Combine them with `@layout("C")`, `@packed`, and `@align(N)` when matching binary wire formats or C structs.

For address arithmetic, `Mem.isAligned(address: usize, align: usize): boolean` checks whether `address` lies on an `align`-byte boundary, while `Mem.alignDown(address, align)` and `Mem.alignUp(address, align)` round addresses down or up to the nearest multiple of `align`.

## Atomics and arenas

`Atomic<T>` provides lock-free atomic operations over integer and boolean scalars without a mutex. Construct one with `new Atomic<T>(initial)` and operate on it with `load()`, `store(value)`, `exchange(value)`, `compareExchange(expected, desired)`, and for integer atomics `add(value)`, `sub(value)`, `and(value)`, `or(value)`, and `xor(value)`.

`Arena` is a bump allocator suited to request-scoped or batch allocations where many small objects share the same lifetime. Use `arena.slice<T>(count: usize, fill: T): mut View<T>?` for safe, bounds-checked, initialized slices of plain data (numbers, booleans, enums, fixed arrays, or plain structs without heap fields or cleanup); the returned view borrows the arena so `arena.reset()` is rejected at compile time while the view is still in use. For raw uninitialized memory inside `unsafe`, use `arena.alloc<T>(count): Pointer<T>?`. Calling `reset()` reclaims the arena's memory in bulk, and leaving scope frees the backing storage automatically.

## Raw pointers, volatile I/O, and inline assembly

`Pointer<T>` represents a raw typed memory address (`Pointer.null<T>()`, `Pointer.fromAddress<T>(addr)`, `.address()`, `.isNull()`, and `.cast<U>()`). Indexing or dereferencing a pointer and calling `alloc<T>(count)` or `free<T>(ptr)` must occur inside an `unsafe` block. For memory-mapped hardware registers that the optimizer must not elide or reorder, use `volatile.read<T>(ptr)` and `volatile.write<T>(ptr, value)`. For target-specific instructions, `unsafe asm(...)` supports named input and output operands.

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

See [Low-level programming](../guide/low-level.md) for the complete specification of `unsafe`, layout attributes, and freestanding builds, and [`examples/low_level_packet.jt`](../../examples/low_level_packet.jt) for a runnable systems example.
