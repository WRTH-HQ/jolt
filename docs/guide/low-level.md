# Low-level programming in Jolt

Systems code often needs exact memory layouts, predictable integer behavior, zero-allocation buffers, and direct interoperability with C and hardware. Jolt splits these capabilities into two clear layers:

- **Safe low-level features** (fixed-size inline arrays, views, overflow-controlled integer math, struct layout attributes, and atomics) are verified by the compiler and work in any package.
- **Unchecked operations** (raw pointers, manual heap allocation, calling external C functions, volatile memory accesses, and inline assembly) require an explicit `unsafe` block or expression and `"unsafe": true` in `jolt.json`.

## Fixed-size arrays

`Array<T, N>` is a fixed-length array of exactly `N` elements of type `T`, stored inline on the stack or directly inside an enclosing object or class with zero heap allocation.

Use `T[]` for a growable heap-allocated array, `[A, B]` for a fixed tuple of mixed types, and `Array<T, N>` when all `N` elements share one type and the length is known at compile time:

```ts
const key: Array<u8, 32> = loadKey();
const zeros: Array<u8, 16> = Array.fill(0);
const grid: Array<Array<number, 3>, 3> = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];

type Packet = {
  header: Array<u8, 4>;
  payload: u8[];
};
```

`Array.fill(value)` initializes every element to `value`, inferring `T` and `N` from context (or specified explicitly as `Array.fill<u8, 16>(0)`). Fixed-size arrays support indexing (`a[i]`), `.length`, `for...of`, `.view()`, `.slice()`, `.pointer()`, `.clone()`, and passing directly where `View<T>` is expected.

## Bytes and views

`Bytes` is a built-in alias for `u8[]`.

Calling `.slice(from, to)` or `.view(from, to)` on a byte array returns a `View<u8>`: a non-owning pointer and length pointing directly into the existing buffer with no copy and no allocation. Call `.clone()` when you need an owned copy. See [a part of an array is a view](types.md#a-part-of-an-array-is-a-view).

```ts
const sum = checksum(packet.slice(4, 20));
```

Prefixing `.view(...)` or `.slice(...)` with `mut` produces a mutable view (`mut View<u8>`) that writes directly into the underlying buffer:

```ts
const header = mut buffer.view(0, 4);
header[0] = 0x7f;
```

Views follow Jolt's borrow rules:

- A view supports `length`, indexing, `for...of`, and sub-views, but has no length-changing methods (`push`, `pop`) because it does not own the backing storage.
- While a read-only view is active, `buffer` cannot be resized, replaced, or moved. While a `mut` view is active, `buffer` cannot be read or written through any other binding.
- Views can live in local variables, parameters, and return values (when borrowing from a parameter), but cannot be stored inside fields or collections (`View<u8>[]`, `Stack<View<u8>>`).

## Integer arithmetic

### Overflow behavior

Standard integer operators (`+`, `-`, `*`, `++`, `--`, `**`, `.div`) check for overflow in debug and test builds and stop the program if the result does not fit the type. Release builds (`--release`) omit overflow traps on `+`, `-`, `*`, `++`, and `--` for full native speed. `.div` and `%` always stop on a zero divisor, while `/` produces a floating-point `number` and never stops; see [Numbers](types.md#numbers).

```ts
const a: u8 = 250;
const b = a + 10;                 // stops in debug/test: 260 does not fit in u8
```

When wrapping, saturating, or checked arithmetic is part of the algorithm (such as hashes, checksums, or protocol counters), import `wrap`, `clamp`, or `safe` from `"std/math"`:

```ts
import { wrap, clamp, safe } from "std/math";

let h: u32 = 2166136261;
for (const byte of data) {
  h = wrap.mul(h ^ byte, 16777619);
}
```

| Operation | Behavior on overflow |
| --- | --- |
| `+` `-` `*` | Stops in debug/test; wraps in `--release` |
| `wrap.add` `wrap.sub` `wrap.mul` | Wraps around modulo 2^bits in all build modes |
| `clamp.add` `clamp.sub` `clamp.mul` | Saturates at the type's minimum or maximum value |
| `safe.add` `safe.sub` `safe.mul` | Returns `T?` (`null` on overflow) |
| `safe.div` `safe.rem` | Returns `T?` (`null` on zero divisor or signed `MIN / -1` overflow) |

### Bitwise operations

Bitwise operators (`&`, `|`, `^`, `~`, `<<`, `>>`, `>>>`) operate at the exact width of their integer type (`i8` to `i128`, `u8` to `u128`, `isize`, `usize`). Applying them to `number` (`f64`) or an unannotated inferred integer is a compile error so bit width and signedness are always explicit.

- `&`, `|`, and `^` require matching integer types (after automatic widening of a smaller integer of the same signedness).
- `<<` and `>>` keep the type of the left operand; `>>` sign-extends signed integers and zero-fills unsigned integers. `>>>` is for unsigned integers only.
- Shifting by a count greater than or equal to the type's bit width stops the program.

```ts
let bits: u32 = 0;
for (let i = 0; i < flags.length; i++) if (flags[i]) bits |= 1 << i;
```

## Controlling layout

By default, the compiler may reorder fields inside an object or class to minimize padding. When a type must match a C struct, a network packet header, a binary file format, or a CPU cache line, apply layout attributes to a `type` or `class` declaration.

Jolt does not have a separate `struct` keyword: both `type` object definitions and `class` declarations are inline value types with zero heap header.

### Layout attributes

| Attribute | Effect |
| --- | --- |
| `@layout("C")` | Preserves declared field order and standard C ABI alignment and padding |
| `@packed` | Removes all padding between fields (alignment 1) |
| `@align(N)` | Raises the type's minimum alignment to `N` bytes (must be a power of two) |

Attributes can be used individually or combined on both `type` aliases and `class` declarations:

```ts
@layout("C")
type Timespec = { seconds: i64; nanos: i64 };

@packed
type Header = { kind: u8; length: u32 };

@layout("C")
@align(64)
type CacheAlignedCounter = { value: u64 };
```

### C-layout classes with methods and constructors

Applying `@layout("C")` to a `class` gives you exact C struct field layout together with constructors and methods, while keeping the instance inline with zero overhead:

```ts
import { alignOf, sizeOf } from "std/mem";

const MAGIC: Array<u8, 4> = [0x4a, 0x4f, 0x4c, 0x54];

@layout("C")
class PacketHeader {
  magic: Array<u8, 4>;
  version: u16;
  flags: u16;
  length: u32;

  constructor(version: u16, flags: u16, length: u32) {
    this.magic = MAGIC;
    this.version = version;
    this.flags = flags;
    this.length = length;
  }
}

const headerBytes = sizeOf<PacketHeader>();
const headerAlign = alignOf<PacketHeader>();
```

`sizeOf<T>()` and `alignOf<T>()` (from `"std/mem"`) evaluate at compile time to `usize` byte counts. Here `PacketHeader` is 12 bytes with 4-byte alignment, matching an equivalent C struct field for field.

### Safety rules for layout types

- **Nominal identity.** Ordinary plain object types with identical fields are structurally interchangeable, but a type with `@layout("C")`, `@packed`, or `@align(N)` is a distinct nominal type. A plain `{ seconds: i64; nanos: i64 }` cannot be passed where `Timespec` is expected; construct it as `const t: Timespec = { seconds: 1, nanos: 0 }`. This guarantees bytes laid out under one rule are never silently read under another.
- **Copy-only access on `@packed` fields.** Because a field in a `@packed` type may sit at an unaligned address, reading or writing `header.length` copies the value in or out. Taking a mutable borrow or reference to a `@packed` field is a compile error.

## Heap boxing

Values live inline on the stack or inside their parent object by default. Two cases have sizes that cannot be fixed statically, and the compiler boxes them on the heap automatically with deterministic cleanup:

```ts
type Tree = { value: number; left: Tree?; right: Tree? };

const shapes: Shape[] = [new Circle(1), new Square(2)];
```

- **Recursive optional fields (`Tree?`).** Represented as a nullable heap pointer and freed when the owner leaves scope. Direct non-optional self-containment (`type Bad = { next: Bad }`) is rejected as an infinite type.
- **Stored interface values (`Shape`).** Represented as a two-word `{ data, vtable }` fat pointer when stored in variables, fields, arrays, optionals, or return values. Functions called directly with a concrete class still specialize statically with no boxing.

```ts
const t: Tree = { value: 1, left: { value: 2 } };
console.log(t.left?.value);
```

## `unsafe`

Operations the compiler cannot verify statically (raw pointers, manual memory allocation, C calls, volatile hardware I/O, and inline assembly) are allowed only when two conditions hold:

1. The operation is inside an `unsafe` expression or `unsafe { ... }` block.
2. The package opts in via `"unsafe": true` (for an application) or `"allow": ["unsafe"]` (for a dependency) in `jolt.json`. See [package permissions](projects.md#what-a-dependency-is-allowed-to-do).

### Calling C

Declare external C functions with `@extern("C")` and `declare function`:

```ts
import { Pointer } from "std/mem";

@extern("C")
declare function write(fd: i32, buf: Pointer<u8>, count: usize): isize;
```

Calling an external C function requires `unsafe`:

```ts
const n = unsafe write(fd, data.pointer(), data.length as usize);
```

`unsafe` covers the expression to its right, including chained calls and arguments (`unsafe p.add(1).read()`, `unsafe write(...)`), and stops at the next binary operator (`unsafe f(x) + g(y)` covers only `f(x)`). Use `unsafe { ... }` for multiple statements.

`@extern("C")` functions accept and return primitive numbers, `boolean`, `Pointer<T>`, `Pointer<T>?`, and plain C-compatible structs by value. To export Jolt functions to C, put `@extern("C")` on an `export function`; see [Cross-Compilation and C FFI](../tooling/cross-compilation.md).

### Raw pointers

`Pointer<T>` (from `"std/mem"`) represents a raw memory address with no ownership or borrow tracking. Obtaining a pointer is safe; dereferencing or freeing it requires `unsafe`.

| Operation | Meaning |
| --- | --- |
| `array.pointer()`, `Pointer.of(x)` | Obtain a `Pointer<T>` (safe) |
| `p[i]`, `p[i] = v` | Load or store at element offset `i` (`unsafe`) |
| `p.read()`, `p.write(v)` | Load or store at offset 0 (`unsafe`) |
| `p.add(n)` / `p.offset(n)` | Advance pointer by `n` elements |
| `p.cast<U>()` | Reinterpret as `Pointer<U>` |
| `Pointer<T>?` | Nullable raw pointer |

### Allocators

`std/mem` provides a bump allocator (`Arena`) for fast scoped allocations alongside raw `alloc`, `realloc`, and `free`:

```ts
import { Arena, Pointer, alloc, realloc, free } from "std/mem";

const arena = new Arena(64 * 1024);
const vals = arena.slice<i32>(100, 0);
if (vals !== null) {
  vals[0] = 42;
}
arena.reset();

let backing: Array<u8, 4096> = Array.fill(0);
const scratch = Arena.fromBuffer(Pointer.of(backing[0]), 4096);
const tmp = scratch.alloc<u8>(512);

const raw = unsafe alloc<u8>(256);
const bigger = unsafe realloc(raw, 512);
unsafe free(bigger);
```

`new Arena(bytes)` releases its backing memory automatically when it leaves scope. `Arena.fromBuffer(ptr, bytes)` operates over caller-supplied memory and works in freestanding builds with zero heap allocation. Prefer `arena.slice<T>(count, fill)` for plain-data types: it returns an initialized, bounds-checked `mut View<T>?` that borrows the arena so `arena.reset()` cannot invalidate live slices (`borrowed-while-changed`). For raw uninitialized memory inside `unsafe`, `arena.alloc<T>(count)` returns `Pointer<T>?` (`null` if out of capacity).

### Inline assembly

`asm` from `"std/mem"` emits target assembly inside `unsafe`:

```ts
import { asm } from "std/mem";

unsafe asm("pause");

const sum = unsafe asm<u64>("add {b}, {a}", {
  in: { a, b },
  out: "a",
});
```

Named placeholders (`{a}`, `{b}`) bind to `in` and `out` operands, and an optional `clobbers` array lists clobbered registers or `"memory"` / `"cc"`.

### Wrapping unsafe code in a safe API

Keep `unsafe` regions small and hide them behind safe functions whose signatures enforce all invariants through Jolt's type and ownership rules:

```ts
export function writeAll(fd: i32, data: Bytes): Result<void, IoError> {
  let sent = 0;
  while (sent < data.length) {
    const n = unsafe write(fd, data.pointer().add(sent), (data.length - sent) as usize);
    if (n < 0) return Err(IoError.last());
    sent += n;
  }
  return Ok();
}
```

Callers of `writeAll` need no `unsafe`: the borrow of `data` guarantees the buffer stays alive and unchanged for the entire call.

## Without an operating system

Kernels, bootloaders, firmware, and minimal C libraries can run with no heap allocator and no OS runtime. Enable freestanding mode with `"runtime": "none"` in `jolt.json` or `--runtime none` on the CLI:

- **Available without `libjolt_core.a`:** fixed-size arrays (`Array<T, N>`), views, objects, classes, layout attributes, sized integers, floats, `std/math`, `std/mem`, `unsafe`, `@extern("C")`, borrows, `Result`, and generics.
- **Rejected at compile time (`runtime-required`):** heap-allocated types (`T[]`, `Bytes`, `Map`, `Set`, recursive and interface heap boxes, `Shared`, dynamic string construction), `async`/`await`, `spawn`, `blocking`, `Channel`, `TaskGroup`, `console`, `panic`, and OS modules (`std/fs`, `std/os`, `std/random`, `std/test`, `std/time`).

## Volatile

Memory-mapped hardware registers must be read and written without the compiler eliminating or reordering accesses. Import `volatile` from `"std/mem"` and use it inside `unsafe`:

```ts
import { Pointer, volatile } from "std/mem";

const status = unsafe volatile.read(reg);
unsafe volatile.write(reg, status | 1);
```

## Atomics

`Atomic<T>` (from `"std/mem"`) stores an integer (`i8` to `i64`, `u8` to `u64`, `isize`, `usize`) or `boolean` inline with zero heap allocation and provides lock-free sequentially consistent operations. It works in both the default runtime and freestanding mode.

```ts
import { Atomic } from "std/mem";

const hits = new Atomic<u64>(0);
const prev = hits.add(1);
const current = hits.load();
hits.store(0);
const swapped = hits.compareExchange(0, 1);
```

| Operation | Meaning |
| --- | --- |
| `load()` | Atomic read |
| `store(v)` | Atomic write |
| `exchange(v)` | Replace and return the previous value |
| `compareExchange(expected, replacement)` | Swap if equal, returning `boolean` |
| `add(v)`, `sub(v)`, `and(v)`, `or(v)`, `xor(v)` | Integer atomic read-modify-write, returning the previous value |
