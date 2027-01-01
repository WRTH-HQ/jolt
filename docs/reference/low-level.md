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

## Memory primitives (`std/mem`)

Low-level memory types and intrinsics live in [`std/mem`](std/mem.md):

- **Safe (no `unsafe` required):** `sizeOf<T>()`, `alignOf<T>()`, `Mem` alignment helpers, `Atomic<T>`, `Arena` (`new Arena`, `Arena.fromBuffer`, `slice<T>`, `reset`), and constructing or offsetting `Pointer<T>`.
- **Requires `unsafe`:** dereferencing `Pointer<T>` (`read`, `write`, indexing), manual heap management (`alloc`, `realloc`, `free`), memory-mapped register access (`volatile.read`, `volatile.write`), and inline assembly (`asm`).

See [`std/mem`](std/mem.md) for complete signatures and method tables, and [Attributes & Modifiers](attributes.md) for `@layout("C")`, `@packed`, and `@align(N)`.

## Inline assembly (`asm`)

Import `asm` from [`std/mem`](std/mem.md). Emits target-specific inline assembly inside `unsafe`.

```ts
import { asm } from "std/mem";

function addRegs(a: u64, b: u64): u64 {
  unsafe asm("nop");
  return unsafe asm<u64>(
    [
      "add {b}, {a}",
    ],
    {
      in: { a, b },
      out: "a",
      clobbers: ["cc"],
    },
  );
}
```

- The template accepts a string literal, a plain multiline backtick string (without `${...}` interpolations), or an array of string literals (joined with `\n`).
- Named placeholders (`{name}`) bind to keys in `in` and the `out` operand.
- Optional `clobbers` array lists clobbered registers, `"memory"`, or `"cc"`.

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
