# Low-Level & C ABI

This page specifies `unsafe`, raw pointers, manual and arena allocators, atomics, volatile memory access, inline assembly, compile-time layout queries, C ABI type mapping, and freestanding (`"runtime": "none"`) builds.

## `unsafe`

Operations that bypass static memory-safety verification require both:

1. Package opt-in: `"unsafe": true` in `jolt.json` (for the root package) or `"allow": ["unsafe"]` on a dependency entry.
2. An explicit `unsafe` expression or `unsafe { ... }` block at the site of the operation.

### Operations requiring `unsafe`

- Dereferencing a `Pointer<T>` (`p.read()`, `p.write(v)`, `p[i]`, `p[i] = v`).
- Manual heap allocation and deallocation (`alloc`, `realloc`, `free` from [`std/mem`](std/mem.md)).
- Calling any `@extern("C") declare function`.
- Hardware register I/O (`volatile.read`, `volatile.write`).
- Inline assembly (`asm`).

Obtaining a `Pointer<T>` (`array.pointer()`, `Pointer.of(x)`), pointer arithmetic (`p.add(n)`), `Pointer.cast<U>()`, `Atomic<T>`, `sizeOf<T>()`, `alignOf<T>()`, layout attributes, and `Arena.slice<T>()` are safe and do not require `unsafe`.

### Syntax and precedence

- `unsafe expr` applies to the unary/call expression to its right, including chained calls and arguments, stopping at binary operators (`unsafe f(x) + g(y)` covers only `f(x)`).
- `unsafe { ... }` covers all statements inside the block.

## Raw pointers (`Pointer<T>`)

Import `Pointer` from [`std/mem`](std/mem.md). `Pointer<T>` is a `Copy` raw address with no ownership or borrow tracking. `Pointer<T>?` represents a nullable raw pointer (zero-overhead null pointer representation).

| Operation | Requires `unsafe` | Description |
| --- | --- | --- |
| `array.pointer()` | No | Pointer to first element of `T[]`, `Array<T, N>`, or `View<T>` |
| `Pointer.of(x)` | No | Pointer to storage of `x` (compile error on `@packed` fields) |
| `Pointer.fromAddress<T>(addr: usize)` | No | Constructs a pointer from a raw integer address |
| `p.address()` | No | Returns raw address as `usize` |
| `p.add(n)` / `p.offset(n)` | No | Advances pointer by `n` elements of size `sizeOf<T>()` |
| `p.cast<U>()` | No | Reinterprets pointer type as `Pointer<U>` |
| `p.read()` | Yes | Reads one `T` at offset `0` |
| `p.write(value)` | Yes | Writes `value` at offset `0` |
| `p[i]` / `p[i] = value` | Yes | Indexed load or store at element offset `i` |

## Allocators (`Arena`, `alloc`, `realloc`, `free`)

Import from [`std/mem`](std/mem.md):

| API | Requires `unsafe` | Behavior |
| --- | --- | --- |
| `new Arena(capacityBytes: usize)` | No | Heap-backed bump allocator; frees backing buffer deterministically on scope exit (`[Symbol.dispose]()`) |
| `Arena.fromBuffer(ptr: Pointer<u8>, capacityBytes: usize)` | No | Bump allocator over caller-supplied memory (stack or static buffer); works in freestanding mode |
| `arena.slice<T>(count: usize, fill: T): mut View<T>?` | No | Allocates and initializes a bounds-checked mutable view for plain value types (no heap cleanup); returns `null` if capacity exceeded; borrows `arena` so `reset()` cannot invalidate live views |
| `arena.alloc<T>(count: usize): Pointer<T>?` | No (deref is `unsafe`) | Uninitialized bump allocation; returns `null` if out of capacity |
| `arena.reset()` | No | Resets bump offset to `0` for reuse (blocked while any `slice` borrow is active) |
| `alloc<T>(count: usize): Pointer<T>` | Yes | Raw heap allocation for `count` elements of `T` |
| `realloc<T>(ptr: Pointer<T>, count: usize): Pointer<T>` | Yes | Resizes a raw allocation |
| `free<T>(ptr: Pointer<T>): void` | Yes | Frees a raw allocation |

## Atomics (`Atomic<T>`)

Import `Atomic` from [`std/mem`](std/mem.md). Stores an integer (`i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, `isize`, `usize`) or `boolean` inline with zero heap allocation. All operations are sequentially consistent, safe (no `unsafe` required), and available in freestanding mode.

| Method | Types | Behavior |
| --- | --- | --- |
| `new Atomic<T>(initial)` | All atomic `T` | Initializes inline atomic cell |
| `load(): T` | All atomic `T` | Atomic read |
| `store(v: T): void` | All atomic `T` | Atomic write |
| `exchange(v: T): T` | All atomic `T` | Atomically replaces value and returns previous value |
| `compareExchange(expected: T, replacement: T): boolean` | All atomic `T` | Swaps to `replacement` if current equals `expected`; returns `true` on swap |
| `add(v)`, `sub(v)`, `and(v)`, `or(v)`, `xor(v)` | Integer atomic `T` | Atomic read-modify-write returning the previous value |

## Volatile memory access (`volatile`)

Import `volatile` from [`std/mem`](std/mem.md). Prevents the compiler from eliminating, caching, or reordering memory-mapped I/O reads and writes. Requires `unsafe`.

```ts
import { Pointer, volatile } from "std/mem";

function setFlag(reg: Pointer<u32>, mask: u32): void {
  const cur = unsafe volatile.read(reg);
  unsafe volatile.write(reg, cur | mask);
}
```

## Inline assembly (`asm`)

Import `asm` from [`std/mem`](std/mem.md). Emits target-specific inline assembly inside `unsafe`.

```ts
import { asm } from "std/mem";

function addRegs(a: u64, b: u64): u64 {
  unsafe asm("nop");
  return unsafe asm<u64>("add {b}, {a}", {
    in: { a, b },
    out: "a",
    clobbers: ["cc"],
  });
}
```

- Named placeholders (`{name}`) bind to keys in `in` and the `out` operand.
- Optional `clobbers` array lists clobbered registers, `"memory"`, or `"cc"`.

## Size and alignment queries (`sizeOf`, `alignOf`)

Import `sizeOf` and `alignOf` from [`std/mem`](std/mem.md).

- `sizeOf<T>(): usize` evaluates at compile time to the byte size of `T` (including padding).
- `alignOf<T>(): usize` evaluates at compile time to the alignment requirement of `T` in bytes.
- Works in constant expressions and freestanding builds.

## C ABI mapping

### Calling C from Jolt

Declare external C symbols with `@extern("C") declare function`:

```ts
import { Pointer } from "std/mem";

@extern("C")
declare function write(fd: i32, buf: Pointer<u8>, count: usize): isize;
```

### Exporting Jolt to C

Export Jolt functions with `@extern("C") export function` and compile with `jolt build --emit shared` (`.so`/`.dylib`/`.dll`) or `--emit static` (`.a`):

```ts
@extern("C")
export function jolt_add(a: i32, b: i32): i32 {
  return a + b;
}
```

### Type equivalence table

| Jolt type | C type (`<stdint.h>`, `<stdbool.h>`, `<stddef.h>`) |
| --- | --- |
| `void` (return only) | `void` |
| `boolean` | `bool` |
| `i8`, `i16`, `i32`, `i64` | `int8_t`, `int16_t`, `int32_t`, `int64_t` |
| `u8`, `u16`, `u32`, `u64` | `uint8_t`, `uint16_t`, `uint32_t`, `uint64_t` |
| `isize`, `usize` | `intptr_t` / `ssize_t`, `uintptr_t` / `size_t` |
| `f32`, `f64` (`number`) | `float`, `double` |
| `Pointer<T>`, `Pointer<T>?` | `T*` (non-null / nullable) |
| `@layout("C")` `type` or `class` | Matching C `struct` (by value) |
| `@packed` `type` or `class` | `__attribute__((packed))` C `struct` |
| `@align(N)` `type` or `class` | `_Alignas(N)` C `struct` |
| `Array<T, N>` (inside struct) | `T field[N]` |

`async` functions, generic functions, `string`, `T[]`, `Map`, `Set`, `Result`, and `Shared<T>` cannot cross `@extern("C")` directly. Pass a `Pointer<u8>` and `usize` length instead.

## Freestanding mode (`"runtime": "none"`)

Enable freestanding mode with `"runtime": "none"` in `jolt.json` or `--runtime none` on the CLI. Freestanding binaries do not link `libjolt_core` and have no heap allocator or OS scheduler dependency.

| Status | Features |
| --- | --- |
| Available | Primitives, sized integers, floats, `Array<T, N>`, `View<T>`, plain objects, classes, enums, unions, `T?`, `Result<T, E>`, generics, layout attributes (`@layout("C")`, `@packed`, `@align`), `@extern("C")`, `@target`, `unsafe`, `std/math` (`wrap`, `clamp`, `safe`), `std/mem` (`Pointer`, `Atomic`, `Arena.fromBuffer`, `volatile`, `sizeOf`, `alignOf`, `asm`) |
| Rejected (`runtime-required`) | `T[]`, `Bytes`, `Map`, `Set`, dynamic string construction, heap-boxed recursive/interface values, `Shared`, `Weak`, `async`/`await`, `spawn`, `blocking`, `Channel`, `TaskGroup`, `isolate`, `console`, `panic`, and OS modules (`std/fs`, `std/os`, `std/net`, `std/http`, `std/process`, `std/random`, `std/test`, `std/time`, `std/io`, `std/log`) |
