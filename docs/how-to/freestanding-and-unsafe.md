# Freestanding and Unsafe Code

Practical recipes for building zero-runtime binaries (`"runtime": "none"`), opting into `unsafe`, dereferencing raw `Pointer<T>` addresses, using lock-free `Atomic<T>`, performing `volatile` hardware register I/O, writing inline `asm`, and issuing direct Linux syscalls without `libjolt_core`.

## Configure a freestanding project

Freestanding mode omits `libjolt_core` (the heap allocator and async task runtime) and statically rejects any feature that requires them (`T[]`, `Map`, `Set`, dynamic `string` construction, `async`/`await`, `spawn`, `Channel`, `console`, `panic`, and OS modules like `std/fs`).

Set `"runtime": "none"` and `"unsafe": true` in `jolt.json` (or pass `--runtime none` on the CLI):

```json
{
  "name": "firmware",
  "version": "0.1.0",
  "entry": "src/main.jt",
  "runtime": "none",
  "unsafe": true
}
```

Fixed-size arrays (`Array<T, N>`), `View<T>`, `@layout("C")` / `@packed` / `@align(N)` types, sized integers, `std/math`, `std/mem` (`Pointer<T>`, `Atomic<T>`, `Arena.fromBuffer`, `volatile`, `asm`, `sizeOf`, `alignOf`), `Result`, generics, and `@extern("C")` all work with zero runtime.

To allocate scratch buffers without a heap, back an `Arena` with a stack or static `Array<u8, N>` using `Arena.fromBuffer`:

```ts
import { Arena, Pointer } from "std/mem";

@extern("C")
export function sumScratch(): u32 {
  let backing: Array<u8, 256> = Array.fill(0);
  const scratch = Arena.fromBuffer(Pointer.of(backing[0]), 256);
  const nums = scratch.slice<u32>(4, 0);
  if (nums === null) {
    return 0;
  }
  nums[0] = 10;
  nums[1] = 20;
  nums[2] = 12;
  return nums[0] + nums[1] + nums[2];
}
```

Compile freestanding libraries or object files with `--runtime none`:

```bash
jolt check --runtime none src/main.jt
jolt build --release --runtime none --emit obj src/main.jt -o firmware.o
```

## Dereference raw pointers safely

Obtaining a `Pointer<T>` via `Pointer.of(x)`, `array.pointer()`, `Pointer.null<T>()`, or `Pointer.fromAddress<T>(addr)` is safe. Dereferencing (`p[i]`, `p.read()`, `p.write(v)`) requires `unsafe` and `"unsafe": true` in `jolt.json`.

Keep `unsafe` blocks small, document the safety invariant with a `// SAFETY:` comment, and expose a safe wrapper function to the rest of your code:

```ts
import { Pointer } from "std/mem";

function swapValues<T extends Copy>(a: Pointer<T>, b: Pointer<T>): void {
  // SAFETY: caller passes valid non-null pointers to initialized values of `T`.
  unsafe {
    const tmp = a.read();
    a.write(b.read());
    b.write(tmp);
  }
}

function main(): void {
  let left: u32 = 10;
  let right: u32 = 99;
  swapValues(Pointer.of(left), Pointer.of(right));
  console.log(`${left} ${right}`);
}
```

Use `p.add(n)` to advance by `n` elements of `T` (not bytes), `p.cast<U>()` to reinterpret pointer types, and `Pointer<T>?` for nullable pointers returned from C or allocators.

## Use lock-free `Atomic<T>`

`Atomic<T>` from `std/mem` stores an integer (`i8` through `i64`, `u8` through `u64`, `isize`, `usize`) or `boolean` inline with sequentially consistent lock-free operations. It requires neither `unsafe` nor the Jolt runtime.

```ts
import { Atomic } from "std/mem";

function tryAcquire(lock: Atomic<u32>): boolean {
  return lock.compareExchange(0, 1);
}

function release(lock: Atomic<u32>): void {
  lock.store(0);
}

function main(): void {
  const lock = new Atomic<u32>(0);
  const counter = new Atomic<u64>(0);

  if (tryAcquire(lock)) {
    const prev = counter.add(1);
    release(lock);
    console.log(`prev=${prev} now=${counter.load()}`);
  }
}
```

## Read and write memory-mapped registers with `volatile`

Hardware registers and shared DMA memory can change outside the program's control. Use `volatile.read` and `volatile.write` from `std/mem` inside `unsafe` so LLVM never eliminates, merges, or reorders the access:

```ts
import { Pointer, volatile } from "std/mem";

function setRegisterBits(reg: Pointer<u32>, mask: u32): u32 {
  // SAFETY: `reg` points to a valid 32-bit aligned register or word.
  unsafe {
    const before = volatile.read(reg);
    volatile.write(reg, before | mask);
    return volatile.read(reg);
  }
}

function main(): void {
  let simulatedReg: u32 = 0x10;
  const updated = setRegisterBits(Pointer.of(simulatedReg), 0x05);
  console.log(updated);
}
```

For real MMIO hardware addresses, construct the typed pointer with `Pointer.fromAddress<u32>(0x4002_0000)`.

## Emit target instructions with inline `asm`

Import `asm` from `std/mem` to execute architecture-specific instructions inside `unsafe`. Bind Jolt variables with named placeholders (`{a}`, `{b}`) in `in`, specify the output register or operand in `out`, and list modified registers or `"memory"` / `"cc"` in `clobbers`:

```ts
import { asm } from "std/mem";

function main(): void {
  unsafe asm("nop");
  unsafe asm("pause");

  const a: u64 = 17;
  const b: u64 = 25;
  const sum = unsafe asm<u64>("add {b}, {a}", {
    in: { a, b },
    out: "a",
  });

  const tsc = unsafe asm<u64>("rdtsc", {
    out: "rax",
    clobbers: ["rdx"],
  });

  console.log(`sum=${sum} tsc>0=${tsc > 0}`);
}
```

Gate target-specific assembly helpers with `@target("x86_64")` or `@target("aarch64")` so your codebase still checks cleanly across architectures.

## Issue a zero-runtime Linux syscall

In a `"runtime": "none"` Linux x86-64 program, you can invoke kernel syscalls directly with inline `asm` and no libc or `libjolt_core` at all:

```ts
import { Pointer, asm } from "std/mem";

@target("linux", "x86_64")
function sysWrite(fd: u64, buf: Pointer<u8>, len: u64): i64 {
  const num: u64 = 1;
  // SAFETY: caller provides a readable buffer of at least `len` bytes.
  return unsafe asm<i64>("syscall", {
    in: { rax: num, rdi: fd, rsi: buf, rdx: len },
    out: "rax",
    clobbers: ["rcx", "r11", "memory"],
  });
}

@target("linux", "x86_64")
@extern("C")
export function writeGreeting(): i64 {
  const msg: Array<u8, 6> = [104, 101, 108, 108, 111, 10];
  return sysWrite(1, Pointer.of(msg[0]), 6);
}
```

Pair with `--sanitize address` or `--sanitize undefined` on hosted test builds to verify pointer bounds and alignment before deploying freestanding code.

## Next steps

- Complete low-level and `unsafe` specification: [Low-Level Reference](../reference/low-level.md)
- All `std/mem` intrinsics and helpers: [`std/mem` reference](../reference/std/mem.md)
- Building C static/shared libraries and cross-compiling: [Cross-Compilation and C FFI](cross-compile-and-c-ffi.md)
