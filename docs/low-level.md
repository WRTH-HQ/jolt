# Low-level programming in Jolt

Status: built. Fixed-size arrays, views, overflow math, layout attributes,
automatic heap boxing, `unsafe`, `@extern("C")`, `Pointer<T>`, and
`"runtime": "none"` are implemented.

System software needs control over memory layout, exact integer behaviour,
and a way to talk to C and the operating system. This document covers those
features. Everything in the first half is safe; the second half is `unsafe`.

## Fixed-size arrays

`Array<T, N>` is an array of exactly `N` elements of type `T`. It is stored
inline, on the stack or inside its parent object, with no heap allocation.

```ts
const key: Array<u8, 32> = loadKey();
const zeros: Array<u8, 16> = Array.fill(0);
const grid: Array<Array<number, 3>, 3> = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];

type Packet = {
  header: Array<u8, 4>; // 4 bytes, inside the Packet
  payload: u8[];        // growable, on the heap
};
```

`T[]` is the growable array TypeScript developers know, and `[A, B]` is a tuple
whose positions can have different types. `Array<T, N>` is for when all `N`
elements share one type, the size is known at compile time, and allocation
matters.

`Array.fill(value)` fills every slot with `value`, inferring the element type
and length from the context (or written explicitly as `Array.fill<u8, 16>(0)`).
Fixed-size arrays support indexing, `.length`, `for...of`, `.view()`,
`.slice()`, `.pointer()`, `.clone()`, and passing directly to functions taking
`View<T>`.

## Bytes and views

`Bytes` is an alias for `u8[]`.

For bytes, as for every array, `slice` gives a view of a part of the
array where it is, and copies nothing. `clone()` makes a separate array
of it. See [a part of an array is a view](types.md#a-part-of-an-array-is-a-view).

```ts
const sum = checksum(packet.slice(4, 20));    // no copy: a view of sixteen bytes
```

`view` gives a window by positions as they are, and is the same kind of
value: a `View<T>`. With `mut` in front it can change the original:

```ts
const header = mut buffer.view(0, 4);         // mut View<u8>
header[0] = 0x7f;                             // writes into `buffer`
```

- A view has a length, indexing, `for...of` and `view` (a smaller window). It
  has no `push`, `pop` or any other method that changes the length, because
  it does not own the memory.
- A view is a borrow, so it follows the borrow rules. While a view is in
  use, `buffer` cannot be resized, replaced or moved. A `mut` view is
  exclusive: while it is in use, `buffer` cannot be read or written
  through another name either.
- Like every value that holds a borrow, a view can be a local or an
  argument. It cannot be kept: not in a field, and not inside a collection
  or any other type that stores it (`View<u8>[]`, `Stack<View<u8>>`).

## Integer arithmetic

The ordinary operators are checked. Overflow stops the program, and so do
`.div` and `%` with a zero divisor. `/` gives a `number` and never stops; see
[types](types.md).

```ts
const a: u8 = 250;
const b = a + 10;                 // stops: 260 does not fit in u8
```

Where wrapping, clamping, or checked overflow is the intended behaviour, as in
hashes and checksums, import `wrap`, `clamp`, or `safe` from `"std/math"`:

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

The bit operators `&`, `|`, `^`, `~`, `<<` and `>>` work at the width of the
type, so they need a type whose width you chose: `u8` to `u64`, `i8` to
`i64`, or `usize` and `isize` where the code writes them. On a `number`, or
on a variable whose integer type was only inferred, they are a compile error
that asks for one. TypeScript always works at 32 bits (`1 << 32` is `1`),
and no single width would match it silently.

`&`, `|` and `^` take two integers of one type, after the automatic
widening of a smaller one. A shift gives the type of its left side, and
shifts by any integer, an inferred one included. Bits moved past either end
are dropped. `>>` on a signed integer keeps the sign.

```ts
let bits: u32 = 0;
for (let i = 0; i < flags.length; i++) if (flags[i]) bits |= 1 << i;
```

Shifting by the width of the type or more is a bug and stops the program.
`>>>` is for unsigned types only.

## Controlling layout

By default the compiler is free to reorder fields to save space. Attributes
fix the layout when it must match hardware, a file format or C.

```ts
@layout("C")                      // fields in order, C alignment rules
type Timespec = { seconds: i64; nanos: i64 };

@packed                           // no padding between fields
type Header = { kind: u8; length: u32 };

@align(64)                        // start on a cache-line boundary
type Counter = { value: u64 };
```

`sizeOf<T>()` and `alignOf<T>()` (imported from `"std/mem"`) give a type's size
and alignment in bytes as compile-time `usize` constants.

Two rules keep these attributes safe:

- **A type with a layout attribute is its own type.** Ordinary object types
  with the same fields are interchangeable. A `Timespec` is not: a variable
  of type `{ seconds: i64; nanos: i64 }` is not accepted where a `Timespec`
  is expected, and nothing is converted behind your back. Build one with a
  literal: `const t: Timespec = { seconds: 1, nanos: 0 }`. Otherwise the same
  bytes could be read under two different layouts.
- **Fields of a `@packed` type are copied in and out, never borrowed.** A
  packed field may sit at an address its type cannot be read from directly,
  so `header.length` reads a copy and `header.length = 5` writes one, and
  passing `header.length` to a function that changes its argument is a
  compile error.

## Heap boxing

Values are stored inline on the stack by default. Two cases need heap storage
because their size is not fixed statically, and the compiler boxes them
automatically without any wrapper type:

```ts
// A recursive type: optional and array self-references are boxed on the heap.
type Tree = { value: number; left: Tree?; right: Tree? };

// A list of different classes behind one interface.
const shapes: Shape[] = [new Circle(1), new Square(2)];
```

Recursive fields (`Tree?`) are represented as nullable pointers on the heap and
freed deterministically when the owner goes out of scope. Direct, unguarded
self-containment (`type Bad = { next: Bad }`) is still rejected as an infinite
type.

```ts
const t: Tree = { value: 1, left: { value: 2 } };
console.log(t.left?.value);
```

Interface values (`Shape`) are represented as a two-word `{ data, vtable }`
fat pointer when stored in variables, fields, arrays, optionals, or return
values, while module functions called with a concrete class still specialize
statically.

## `unsafe`

Everything above is checked by the compiler. Writing an allocator, a driver
or a binding to a C library needs operations the compiler cannot check. These
are allowed only:

- inside an `unsafe` expression or block, and
- in a package the application has granted the `unsafe` permission. See
  [projects](projects.md).

The build tool lists every package in a program that opts in, so the code
that needs auditing is always known.

### Calling C

`declare function` states that a function is defined elsewhere, as it does in
TypeScript. `@extern("C")` says it follows C calling rules.

```ts
import { Pointer } from "std/mem";

@extern("C")
declare function write(fd: i32, buf: Pointer<u8>, count: usize): isize;
```

Calling it is `unsafe`, because the compiler cannot check what C does with
the pointer:

```ts
const n = unsafe write(fd, data.pointer(), data.length as usize);
```

`unsafe` reads like `await`. It covers the call to its right with everything
chained onto it and everything inside its brackets
(`unsafe p.add(1).read()` and the arguments of `unsafe write(...)` are
all covered), and stops at the next operator: in `unsafe f(x) + g(y)` only `f(x)` is covered. For more
than one statement, write a block: `unsafe { ... }`, which is always a block
and never an object literal. `unsafe` is a reserved word.

### Raw pointers

`Pointer<T>` (imported from `"std/mem"`) is an address with no ownership and no
borrow tracking.

| Operation                        | Meaning                               |
| -------------------------------- | ------------------------------------- |
| `array.pointer()`, `Pointer.of(x)` | Get a pointer (safe; using it is not) |
| `p[i]`, `p[i] = v`               | Load or store at element offset `i`   |
| `p.read()`, `p.write(v)`         | Load or store at offset 0             |
| `p.add(n)` / `p.offset(n)`       | Move by `n` elements                  |
| `p.cast<U>()`                    | Treat as a pointer to another type    |
| `Pointer<T>?`                    | A pointer that may be `null`          |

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
(`null` when out of room).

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

The point of `unsafe` is to keep it small. A package wraps each unsafe
operation in a function whose signature is safe, and everything built on top
stays checked:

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

Callers of `writeAll` need no `unsafe` and cannot misuse it: the borrow of
`data` guarantees the buffer stays alive and unchanged for the whole call.

## Without an operating system

Kernels, bootloaders and microcontrollers have no heap and no thread pool
until they build their own. Setting `"runtime": "none"` in `jolt.json` (or
passing `--runtime none` to `jolt build`, `jolt run`, or `jolt check`) selects
this mode:

- The heap types (`T[]`, `Bytes`, `Map`, `Set`, recursive and interface heap
  boxes, `Shared`, and building new strings) are rejected at compile time with
  `runtime-required`.
- Fixed-size arrays (`Array<T, N>`), views, objects, classes, layout attributes,
  numbers, `std/math`, `std/mem`, `unsafe`, `@extern("C")`, borrows, `Result`
  and generics all work without linking `libjolt_runtime.a`.
- `async`, `await`, `spawn`, `Channel`, `TaskGroup`, `console`, `panic`, and
  OS standard library modules (`std/fs`, `std/os`, `std/random`, `std/test`,
  `std/time`) are unavailable in this mode.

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

`Atomic<T>` (imported from `"std/mem"`) stores an integer (`i8`–`i64`,
`u8`–`u64`, `isize`, `usize`) or `boolean` inline with zero heap allocation and
provides lock-free sequentially consistent operations. It works in both the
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

## Later

- Inline assembly.
- Custom allocators chosen per collection.
