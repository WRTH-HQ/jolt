[← `std/math`](math.md) · [`std` Index](README.md) · [`std/net` →](net.md)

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

**Permission required for third-party dependencies:** `unsafe` (for raw pointer dereferencing, `alloc`/`free`, `volatile`, and inline `asm`; additionally, the package's `jolt.json` must enable `"unsafe": true`).

Low-level memory layout introspection, bump arenas, lock-free atomics, raw pointers, volatile I/O, alignment helpers, and inline assembly.

---

## Layout & Alignment Functions

| Signature | Description |
| --- | --- |
| `sizeOf<T>(): usize` | Compile-time size of type `T` in bytes. |
| `alignOf<T>(): usize` | Compile-time alignment of type `T` in bytes. |
| `isAligned(address: usize, align: usize): boolean` | Returns `true` if `address` is aligned to `align`. |
| `alignDown(address: usize, align: usize): usize` | Rounds `address` down to the nearest multiple of `align`. |
| `alignUp(address: usize, align: usize): usize` | Rounds `address` up to the nearest multiple of `align`. |

---

## Built-in Systems Primitives

| Primitive | Description |
| --- | --- |
| `Pointer<T>` | Raw typed memory address (`Pointer.null<T>()`, `Pointer.fromAddress<T>(addr)`, `.address()`, `.isNull()`, `.cast<U>()`, indexing inside `unsafe`). |
| `alloc<T>(count: usize): Pointer<T>` | Allocates uninitialized memory for `count` elements of `T` (requires `unsafe`). |
| `free<T>(ptr: Pointer<T>): void` | Releases memory allocated by `alloc` (requires `unsafe`). |
| `volatile.read<T>(ptr: Pointer<T>): T` | Volatile memory load for MMIO/hardware registers (requires `unsafe`). |
| `volatile.write<T>(ptr: Pointer<T>, val: T): void` | Volatile memory store (requires `unsafe`). |
| `Atomic<T>` | Lock-free atomic scalar (`load()`, `store(v)`, `exchange(v)`, `compareExchange(expected, desired)`, `add(v)`, `sub(v)`, `and(v)`, `or(v)`, `xor(v)`). |
| `Arena` | Bump allocator for batch allocations freed together on `.reset()` or scope exit. |
| `asm(...)` | Inline assembly with named inputs/outputs inside `unsafe`. |

---

## Example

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

---

## See Also

- [Low-Level Programming](../low-level.md) — full specification of `@layout("C")`, `@packed`, `@align`, `unsafe`, `Pointer<T>`, `volatile`, and `Atomic<T>`
- [`examples/low_level_packet.jt`](../../examples/low_level_packet.jt)
