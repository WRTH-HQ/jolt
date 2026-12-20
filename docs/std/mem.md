[← `std/math`](math.md) · [`std` Index](README.md) · Next: [`std/net`](net.md)

# Module `std/mem`

```ts
import {
  Pointer,
  Atomic,
  Arena,
  volatile,
  alloc,
  free,
  sizeOf,
  alignOf,
  alignUp,
  alignDown,
  isAligned,
  asm,
} from "std/mem";
```

`std/mem` exposes Jolt's low-level memory layout queries, alignment utilities, bump arenas, lock-free atomics, raw pointers, volatile hardware I/O, and inline assembly. Safe layout and synchronization primitives (`sizeOf`, `alignOf`, `alignUp`, `alignDown`, `isAligned`, `Atomic<T>`, and `Arena`) require no `unsafe` block. Raw pointer dereferencing, manual heap allocation (`alloc` and `free`), `volatile` loads and stores, and `asm` require `"unsafe": true` in `jolt.json` and an explicit `unsafe` block at the call site.

## Layout and alignment

`sizeOf<T>(): usize` and `alignOf<T>(): usize` evaluate at compile time to the byte size and alignment of type `T`. Combine them with `@layout("C")`, `@packed`, and `@align(N)` when matching binary wire formats or C structs.

For address arithmetic, `isAligned(address: usize, align: usize): boolean` checks whether `address` lies on an `align`-byte boundary, while `alignDown(address, align)` and `alignUp(address, align)` round addresses down or up to the nearest multiple of `align`.

## Atomics and arenas

`Atomic<T>` provides lock-free atomic operations over integer and boolean scalars without a mutex. Construct one with `new Atomic<T>(initial)` and operate on it with `load()`, `store(value)`, `exchange(value)`, `compareExchange(expected, desired)`, and for integer atomics `add(value)`, `sub(value)`, `and(value)`, `or(value)`, and `xor(value)`.

`Arena` is a bump allocator suited to request-scoped or batch allocations where many small objects share the same lifetime. Calling `reset()` reclaims the arena's memory in bulk, and leaving scope frees the backing storage automatically.

## Raw pointers, volatile I/O, and inline assembly

`Pointer<T>` represents a raw typed memory address (`Pointer.null<T>()`, `Pointer.fromAddress<T>(addr)`, `.address()`, `.isNull()`, and `.cast<U>()`). Indexing or dereferencing a pointer and calling `alloc<T>(count)` or `free<T>(ptr)` must occur inside an `unsafe` block. For memory-mapped hardware registers that the optimizer must not elide or reorder, use `volatile.read<T>(ptr)` and `volatile.write<T>(ptr, value)`. For target-specific instructions, `unsafe asm(...)` supports named input and output operands.

```ts
import { Atomic, sizeOf, alignOf, alignUp } from "std/mem";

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
  const aligned = alignUp(13, 8);

  const counter = new Atomic<u32>(0);
  counter.add(1);
  console.log(`${bytes} ${align} ${aligned} ${counter.load()}`);
}
```

See [Low-level programming](../low-level.md) for the complete specification of `unsafe`, layout attributes, and freestanding builds, and [`examples/low_level_packet.jt`](../../examples/low_level_packet.jt) for a runnable systems example.
