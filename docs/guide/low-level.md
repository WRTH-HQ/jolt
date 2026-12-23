# Low-level programming in Jolt

System software needs control over memory layout, exact integer behavior,
and a way to talk to C and the operating system. This chapter covers those
features. Everything in the first half is safe; the second half is `unsafe`.

## Fixed-size arrays

`Array<T, N>` is an array of exactly `N` elements of type `T`. It is stored
inline, on the stack or inside its parent object, with no heap allocation.

```ts
const key: Array<u8, 32> = loadKey();
const zeros: Array<u8, 16> = Array.fill(0);
const grid: Array<Array<number, 3>, 3> = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];

type Packet = {
  header: Array<u8, 4>;
  payload: u8[];
};
```

`T[]` is a growable heap-allocated array, and `[A, B]` is a tuple whose
positions can have different types. `Array<T, N>` is for when all `N` elements
share one type, the size is known at compile time, and avoiding heap allocation
matters.

`Array.fill(value)` fills every slot with `value`, inferring the element type
and length from context (or written explicitly as `Array.fill<u8, 16>(0)`).
Fixed-size arrays support indexing, `.length`, `for...of`, `.view()`,
`.slice()`, `.pointer()`, `.clone()`, and passing directly to functions taking
`View<T>`.

## Bytes and views

`Bytes` is an alias for `u8[]`.

For bytes, as for every array, `slice` returns a view of a part of the
array without copying. `clone()` allocates a separate array copy. See
[a part of an array is a view](types.md#a-part-of-an-array-is-a-view).

```ts
const sum = checksum(packet.slice(4, 20));
```

`view` returns a window of type `View<T>`. Prefixing with `mut` creates a
mutable view that writes to the underlying buffer:

```ts
const header = mut buffer.view(0, 4);
header[0] = 0x7f;
```

- A view supports `length`, indexing, `for...of`, and `view` (a smaller window).
  It has no `push`, `pop`, or other length-changing methods because it does not
  own the memory.
- A view is a borrow, so while it is in use, `buffer` cannot be resized,
  replaced, or moved. A `mut` view is exclusive: while it is in use, `buffer`
  cannot be read or written through another name.
- A view can be a local or an argument, and can be returned when it borrows
  from a parameter. It cannot be stored in a field or collection (`View<u8>[]`,
  `Stack<View<u8>>`).

## Integer arithmetic

Standard integer operators are checked in debug and test builds: overflow stops
the program, as do `.div` and `%` with a zero divisor. `/` produces a `number`
and never stops; see [types](types.md#numbers).

```ts
const a: u8 = 250;
const b = a + 10;                 // stops: 260 does not fit in u8
```

When wrapping, saturating, or checked overflow is required in all build modes
(for example in hashes and checksums), import `wrap`, `clamp`, or `safe` from
`"std/math"`:

```ts
import { wrap, clamp, safe } from "std/math";

let h: u32 = 2166136261;
for (const byte of data) {
  h = wrap.mul(h ^ byte, 16777619);
}
```

| Operation                                  | On overflow                              |
| ------------------------------------------ | ---------------------------------------- |
| `+` `-` `*`                                | Stops in debug/test; wraps in `--release`|
| `wrap.add` `wrap.sub` `wrap.mul`           | Wraps around                             |
| `clamp.add` `clamp.sub`                    | Stays at the limit                       |
| `safe.add` `safe.sub` `safe.mul`           | Returns `null`                           |

The bitwise operators `&`, `|`, `^`, `~`, `<<`, and `>>` operate at the exact
bit width of the operand type (`u8` to `u64`, `i8` to `i64`, `isize`, `usize`).
Using them on `number` or on an unannotated inferred integer is a compile error
so the intended width is always explicit.

`&`, `|`, and `^` take two integers of one type (after automatic widening of a
smaller integer of the same signedness). A shift produces the type of its left
operand and shifts by any integer. Bits shifted past either end are dropped,
and `>>` preserves the sign bit on signed integers.

```ts
let bits: u32 = 0;
for (let i = 0; i < flags.length; i++) if (flags[i]) bits |= 1 << i;
```

Shifting by the width of the type or more stops the program. `>>>` is for
unsigned types only.

## Controlling layout

By default the compiler is free to reorder fields to reduce padding. Layout
attributes fix the layout when it must match hardware, a binary format, or C:

```ts
@layout("C")
type Timespec = { seconds: i64; nanos: i64 };

@packed
type Header = { kind: u8; length: u32 };

@align(64)
type Counter = { value: u64 };
```

`sizeOf<T>()` and `alignOf<T>()` (imported from `"std/mem"`) return a type's
size and alignment in bytes as compile-time `usize` constants.

Two rules keep layout attributes safe:

- **A type with a layout attribute is nominal.** Ordinary object types with the
  same fields are structurally interchangeable, but a layout-attributed type is
  not: `{ seconds: i64; nanos: i64 }` cannot be passed where `Timespec` is
  expected. Construct one directly with its type:
  `const t: Timespec = { seconds: 1, nanos: 0 }`.
- **Fields of a `@packed` type are copied, never borrowed.** A packed field may
  be unaligned, so reading or writing `header.length` copies the value in or
  out, and passing `header.length` by mutable borrow is a compile error.

## Heap boxing

Values are stored inline on the stack by default. Two cases use automatic heap
boxing because their size is not fixed statically:

```ts
type Tree = { value: number; left: Tree?; right: Tree? };

const shapes: Shape[] = [new Circle(1), new Square(2)];
```

Recursive optional fields (`Tree?`) are represented as nullable heap pointers
and freed deterministically when the owner goes out of scope. Direct unguarded
self-containment (`type Bad = { next: Bad }`) is rejected as an infinite type.

```ts
const t: Tree = { value: 1, left: { value: 2 } };
console.log(t.left?.value);
```

Stored interface values (`Shape`) are represented as a two-word
`{ data, vtable }` fat pointer in variables, fields, arrays, optionals, and
return values, while functions called with a concrete class specialize
statically.

## `unsafe`

Writing an allocator, a driver, or a C binding requires operations the compiler
cannot verify statically. These operations are allowed only:

- inside an `unsafe` expression or block, and
- in a package granted the `unsafe` permission (or `"unsafe": true` in the
  application's `jolt.json`); see [projects](projects.md#what-a-dependency-is-allowed-to-do).

### Calling C

`declare function` declares a function defined externally, and `@extern("C")`
specifies the C ABI calling convention:

```ts
import { Pointer } from "std/mem";

@extern("C")
declare function write(fd: i32, buf: Pointer<u8>, count: usize): isize;
```

Calling an `@extern("C")` function requires `unsafe`:

```ts
const n = unsafe write(fd, data.pointer(), data.length as usize);
```

`unsafe` covers the expression or call to its right, including chained calls
and arguments (`unsafe p.add(1).read()` and the arguments of
`unsafe write(...)`), and stops at the next binary operator (`unsafe f(x) + g(y)`
covers only `f(x)`). For multiple statements, write `unsafe { ... }`.

### Raw pointers

`Pointer<T>` (imported from `"std/mem"`) is a raw address with no ownership and
no borrow tracking.

| Operation                        | Meaning                               |
| -------------------------------- | ------------------------------------- |
| `array.pointer()`, `Pointer.of(x)` | Get a pointer (safe; dereferencing is `unsafe`) |
| `p[i]`, `p[i] = v`               | Load or store at element offset `i`   |
| `p.read()`, `p.write(v)`         | Load or store at offset 0             |
| `p.add(n)` / `p.offset(n)`       | Advance by `n` elements               |
| `p.cast<U>()`                    | Reinterpret as a pointer to another type |
| `Pointer<T>?`                    | Nullable raw pointer                  |

`@extern("C")` functions accept and return primitive numbers, `boolean`,
`Pointer<T>`, `Pointer<T>?`, and plain C-compatible structs by value.

### Allocators

`std/mem` provides a bump allocator (`Arena`) and raw heap helpers inside
`unsafe`:

```ts
import { Arena, Pointer, alloc, realloc, free } from "std/mem";

const arena = new Arena(64 * 1024);
const pts = arena.alloc<Point>(100);
arena.reset();

let backing: Array<u8, 4096> = Array.fill(0);
const scratch = Arena.fromBuffer(Pointer.of(backing[0]), 4096);
const tmp = scratch.alloc<u8>(512);

const raw = unsafe alloc<u8>(256);
const bigger = unsafe realloc(raw, 512);
unsafe free(bigger);
```

`new Arena(bytes)` frees its backing block automatically when it leaves scope.
`Arena.fromBuffer(ptr, bytes)` works in freestanding `"runtime": "none"` builds
with zero heap allocation. `arena.alloc<T>(count)` returns `Pointer<T>?`
(`null` when out of space).

### Inline assembly

`asm` from `"std/mem"` emits inline assembly inside `unsafe`:

```ts
import { asm } from "std/mem";

unsafe asm("pause");

const sum = unsafe asm<u64>("add {b}, {a}", {
  in: { a, b },
  out: "a",
});
```

Named placeholders (`{a}`, `{b}`) bind to `in` and `out` registers, and
optional `clobbers` lists clobbered registers or `"memory"` / `"cc"`.

### Wrapping unsafe code in a safe function

Keep `unsafe` blocks small and wrap them behind safe function signatures so
callers stay fully checked:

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

Callers of `writeAll` need no `unsafe`: the borrow of `data` guarantees the
buffer stays alive and unchanged for the duration of the call.

## Without an operating system

Kernels, bootloaders, and embedded targets run without a heap or OS thread
pool. Setting `"runtime": "none"` in `jolt.json` (or passing `--runtime none`
to `jolt build`, `jolt run`, or `jolt check`) enables freestanding mode:

- Heap types (`T[]`, `Bytes`, `Map`, `Set`, recursive and interface heap boxes,
  `Shared`, and dynamic string allocation) are rejected at compile time with
  `runtime-required`.
- Fixed-size arrays (`Array<T, N>`), views, objects, classes, layout attributes,
  numbers, `std/math`, `std/mem`, `unsafe`, `@extern("C")`, borrows, `Result`,
  and generics all work without linking `libjolt_core.a`.
- `async`, `await`, `spawn`, `blocking`, `Channel`, `TaskGroup`, `console`,
  `panic`, and OS standard library modules (`std/fs`, `std/os`, `std/random`,
  `std/test`, `std/time`) are unavailable in this mode.

## Volatile

Memory-mapped hardware registers must be read and written without the compiler
eliding or reordering accesses. Import `volatile` from `"std/mem"` and use it
inside `unsafe`:

```ts
import { Pointer, volatile } from "std/mem";

const status = unsafe volatile.read(reg);
unsafe volatile.write(reg, status | 1);
```

## Atomics

`Atomic<T>` (imported from `"std/mem"`) stores an integer (`i8` to `i64`,
`u8` to `u64`, `isize`, `usize`) or `boolean` inline with zero heap allocation
and provides lock-free sequentially consistent operations. It works in both the
default runtime and `"runtime": "none"`.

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
