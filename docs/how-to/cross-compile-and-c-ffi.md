# Cross-Compilation and C FFI

Practical recipes for compiling Jolt executables for Linux, macOS, Windows, Android, iOS, and WebAssembly, calling C libraries from Jolt, and exporting Jolt code as C-compatible static or shared libraries.

## Cross-compile for another OS or CPU

Pass `--target <alias-or-triple>` to `jolt build` to compile for another platform from any host machine. Jolt detects installed cross-linkers (`musl-gcc`, `aarch64-linux-gnu-gcc`, `x86_64-w64-mingw32-gcc`, `zig cc`, and `ANDROID_NDK_HOME`) automatically.

```bash
jolt build --release --static src/main.jt -o app-static
jolt build --release --target linux-x64-musl src/main.jt -o app-linux-x64
jolt build --release --target linux-arm64-musl src/main.jt -o app-linux-arm64
jolt build --release --target windows-x64 src/main.jt -o app.exe
jolt build --release --target android-arm64 src/main.jt -o app-android
```

`linux-x64-musl` and `linux-arm64-musl` link statically by default, producing self-contained single binaries suitable for minimal containers (`FROM scratch`).

When targeting macOS or iOS from Linux or Windows (where no Apple SDK is installed), emit a relocatable object file and link it on macOS:

```bash
jolt build --release --target macos-arm64 --emit obj src/main.jt -o app.o
jolt build --release --target ios-sim-arm64 --emit obj src/main.jt -o app_ios.o
```

For WebAssembly, compile freestanding modules with `--target wasm32 --runtime none`, or WASI modules with `WASI_SYSROOT` and `--target wasm32-wasi`:

```bash
jolt build --release --runtime none --target wasm32 math_ffi.jt -o math.wasm
WASI_SYSROOT=/opt/wasi-sdk/share/wasi-sysroot jolt build --release --runtime none --target wasm32-wasi src/main.jt -o app.wasm
```

Override the linker or archiver at any time with `JOLT_CC`, `JOLT_AR`, or `JOLT_WASM_LD`. Type-check target-specific `@target(...)` branches without linking via `jolt check --target <alias> src/main.jt`.

## Call C functions from Jolt

Calling external C functions requires two things:

1. Enable `"unsafe": true` in your project's `jolt.json` (and add `"link": ["-lz"]` or any other linker flags if linking an external library beyond libc).
2. Declare each C function with `@extern("C") declare function ...` and call it inside an `unsafe` expression or block.

```json
{
  "name": "c-ffi-demo",
  "version": "0.1.0",
  "entry": "src/main.jt",
  "unsafe": true
}
```

### Pass null-terminated C strings and pointers

Jolt `string` values are length-prefixed UTF-8, not NUL-terminated. To pass a string to a C function expecting `const char *`, encode it to `Bytes`, push a trailing `0` byte, and pass `.pointer()`. Keep the `Bytes` buffer alive for the duration of the C call.

```ts
import { Utf8 } from "std/io";
import { Pointer } from "std/mem";

@extern("C")
declare function strlen(s: Pointer<u8>): usize;

@extern("C")
declare function puts(s: Pointer<u8>): i32;

function toCString(text: string): Bytes {
  const bytes = Utf8.encode(text);
  bytes.push(0);
  return bytes;
}

function main(): void {
  const msg = toCString("hello from C FFI");
  // SAFETY: `msg` stays alive and ends with a NUL terminator for both C calls.
  const len = unsafe strlen(msg.pointer());
  const _rc = unsafe puts(msg.pointer());
  console.log(`strlen=${len}`);
}
```

### Pass and return C structs by value

Annotate any struct crossing the C ABI with `@layout("C")` so Jolt preserves exact field order and C alignment rules:

```ts
@layout("C")
type LDivResult = {
  quot: i64;
  rem: i64;
};

@extern("C")
declare function ldiv(numer: i64, denom: i64): LDivResult;

function main(): void {
  const r = unsafe ldiv(100, 7);
  console.log(`${r.quot} remainder ${r.rem}`);
}
```

Wrap every `unsafe` FFI call in a small safe Jolt function so callers get normal ownership, bounds checking, and `Result` error handling.

## Export a C static or shared library from Jolt

Mark exported functions with `@extern("C")` so Jolt emits unmangled C ABI symbols:

```ts
@extern("C")
export function jolt_add_i32(a: i32, b: i32): i32 {
  return a + b;
}

@extern("C")
export function jolt_mul_i32(a: i32, b: i32): i32 {
  return a * b;
}
```

Build a static archive (`.a`) or shared library (`.so`, `.dylib`, `.dll`) with `--emit static` or `--emit shared`. Add `--runtime none` when the exported functions use only freestanding types so C callers do not need to link `libjolt_core`:

```bash
jolt build --release --runtime none --emit static math_ffi.jt -o libjoltmath.a
jolt build --release --runtime none --emit shared math_ffi.jt -o libjoltmath.so
```

Link and call the library from C:

```c
#include <stdio.h>

extern int jolt_add_i32(int a, int b);
extern int jolt_mul_i32(int a, int b);

int main(void) {
  printf("%d %d\n", jolt_add_i32(20, 22), jolt_mul_i32(6, 7));
  return 0;
}
```

```bash
cc main.c libjoltmath.a -o main && ./main
```

## Next steps

- Target alias table and linker flags: [CLI and Manifest Reference](../reference/cli-and-manifest.md)
- Struct layout rules and raw pointers: [Low-Level Reference](../reference/low-level.md)
- Zero-runtime builds and hardware I/O: [Freestanding and Unsafe Code](freestanding-and-unsafe.md)
