# Cross-Compilation, C Libraries, and Freestanding Builds

Jolt compiles directly through LLVM 21 and ships native OS backends under `lib/core/sys/` and `lib/std/sys/`. Linux and Android use `epoll` and `getrandom`, macOS and iOS use `kqueue` and `arc4random_buf`, and Windows uses native Win32 APIs (`WSAPoll`, `CreateThread`, `BCryptGenRandom`) with no POSIX compatibility layer and no `winpthreads` dependency.

Because LLVM supports every target architecture out of the box, a single Jolt installation can emit object files, bitcode, libraries, and executables for other operating systems and CPUs using `--target`.

## Supported targets

Pass either a short target alias or a full LLVM triple to `jolt build --target`:

| Alias | LLVM target triple | Runtime backend |
| --- | --- | --- |
| `linux-x64` | `x86_64-unknown-linux-gnu` | Linux glibc (`epoll`, POSIX, `getrandom`) |
| `linux-arm64` | `aarch64-unknown-linux-gnu` | Linux glibc (`epoll`, POSIX, `getrandom`) |
| `linux-x64-musl` | `x86_64-unknown-linux-musl` | Linux musl static (`epoll`, POSIX, `getrandom`) |
| `linux-arm64-musl` | `aarch64-unknown-linux-musl` | Linux musl static (`epoll`, POSIX, `getrandom`) |
| `macos-arm64` | `arm64-apple-darwin` | Darwin (`kqueue`, POSIX, `arc4random_buf`) |
| `macos-x64` | `x86_64-apple-darwin` | Darwin (`kqueue`, POSIX, `arc4random_buf`) |
| `ios-arm64` | `arm64-apple-ios15.0` | Darwin / iOS |
| `ios-sim-arm64` | `arm64-apple-ios15.0-simulator` | Darwin / iOS Simulator |
| `windows-x64` | `x86_64-w64-windows-gnu` | Native Win32 |
| `windows-arm64` | `aarch64-w64-windows-gnu` | Native Win32 |
| `android-arm64` | `aarch64-linux-android24` | Android / Bionic + Linux (`epoll`) |
| `android-x64` | `x86_64-linux-android24` | Android / Bionic + Linux (`epoll`) |
| `wasm32` | `wasm32-unknown-unknown` | Freestanding WebAssembly (`--runtime none`) |
| `wasm32-wasi` | `wasm32-unknown-wasi` | WebAssembly System Interface (WASI) |

Full LLVM triples such as `aarch64-linux-android28` are accepted directly whenever you need a specific OS version or ABI.

## Building for another platform

When linking a cross-compiled executable, Jolt automatically detects installed cross-linkers: `musl-gcc` / `x86_64-linux-musl-gcc` / `aarch64-linux-musl-gcc` for static musl Linux targets, `aarch64-linux-gnu-gcc` / `x86_64-linux-gnu-gcc` for glibc Linux targets, `x86_64-w64-mingw32-gcc` for Windows x64, `zig cc -target ...` as a zero-setup fallback whenever `zig` is on `PATH`, and `ANDROID_NDK_HOME` or `ANDROID_NDK_LATEST_HOME` for Android.

`linux-*-musl` builds pass `-static` automatically for self-contained single-binary deployments (such as `FROM scratch` containers). You can also pass `--static` to `jolt build` on native Linux builds:

```bash
jolt build --release --static src/main.jt -o app-static
jolt build --release --target linux-x64-musl src/main.jt -o app-musl
jolt build --release --target linux-arm64 src/main.jt -o app-arm64
jolt build --release --target windows-x64 src/main.jt -o app.exe
jolt build --release --target android-arm64 src/main.jt -o app-android
```

When targeting Apple platforms from Linux or Windows where an Apple SDK is not present, emit relocatable object files with `--emit obj` and link them on macOS using `clang` or `xcrun --sdk iphonesimulator clang`:

```bash
jolt build --release --target macos-arm64 --emit obj src/main.jt -o app.o
jolt build --release --target ios-sim-arm64 --emit obj src/main.jt -o app_ios.o
```

You can override the compiler/linker or archiver at any time by setting `JOLT_CC` or `JOLT_AR` in the environment. When creating static libraries for macOS or iOS on a non-Darwin host, Jolt automatically uses `llvm-ar-21 --format=darwin` so the archive symbol table matches Apple's linker expectations.

To type-check platform-specific branches without linking, pass `--target` to `jolt check`:

```bash
jolt check --target windows-x64 src/main.jt
jolt check --target macos-arm64 src/main.jt
```

Use `@target(...)` on top-level declarations, imports, and `@extern("C")` bindings to select code per OS or CPU. See [Conditional compilation](../guide/projects.md#conditional-compilation).

## Building C-compatible shared and static libraries

Jolt code can be compiled into a `.so`, `.dylib`, `.dll`, or `.a` library and called from C or any language that supports the C ABI. Mark exported functions with `@extern("C")` so they use the platform C calling convention without name mangling:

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

Compile the module as a shared library or a static archive using `--emit shared` or `--emit static`. Passing `--runtime none` produces a minimal library with no runtime core dependency when your exported functions use only freestanding types:

```bash
jolt build --release --runtime none --emit shared math_ffi.jt -o libjoltmath.so
jolt build --release --runtime none --emit static math_ffi.jt -o libjoltmath.a
```

From C, declare the matching prototypes and link against the library:

```c
#include <stdio.h>

extern int jolt_add_i32(int a, int b);
extern int jolt_mul_i32(int a, int b);

int main(void) {
  printf("%d %d\n", jolt_add_i32(20, 22), jolt_mul_i32(6, 7));
  return 0;
}
```

## Calling C from Jolt

To call an existing C function from Jolt, declare it with `@extern("C")`. Calling external C code requires `"unsafe": true` in `jolt.json` and an `unsafe` block at the call site:

```ts
import { Pointer } from "std/mem";

@extern("C")
declare function puts(text: Pointer<u8>): i32;
```

When passing structs across the C ABI boundary, annotate the type with `@layout("C")` (and `@packed` or `@align(N)` if the C struct uses them) so Jolt's field order and padding match C. See [Low-Level Programming](../guide/low-level.md#controlling-layout) for the exact layout rules.

## Freestanding mode

For kernels, firmware, bootloaders, or zero-dependency C libraries, set `"runtime": "none"` in `jolt.json` or pass `--runtime none` on the command line:

```json
{
  "name": "kernel",
  "entry": "src/main.jt",
  "runtime": "none",
  "unsafe": true
}
```

In freestanding mode, Jolt does not link `libjolt_core` and statically rejects any feature that depends on a heap allocator or operating system scheduler (dynamic `string`, `T[]`, `Map`, `Set`, `async`, `spawn`, and `Channel`). Fixed-size arrays (`Array<T, N>`), `@layout("C")` structs, `Pointer<T>`, `Atomic<T>`, `volatile`, inline `asm`, overflow-safe integer math, and `@extern("C")` remain available.

## WebAssembly (`wasm32` and `wasm32-wasi`)

Jolt compiles directly to 32-bit WebAssembly with `--target wasm32` (alias for `wasm32-unknown-unknown`) or `--target wasm32-wasi` (alias for `wasm32-unknown-wasi`):

- **Freestanding browser / Node / embedded WASM (`--target wasm32`)**: combine with `--runtime none` and export entry points with `@extern("C")`. Jolt links with `wasm-ld` (or `ld.lld -flavor wasm`; override via `JOLT_WASM_LD`) using `--no-entry --export-dynamic --allow-undefined`.
- **WASI (`--target wasm32-wasi`)**: targets WASI runtimes such as Wasmtime and Wasmer. Set `WASI_SYSROOT` when linking against a WASI SDK sysroot so Jolt automatically picks up `crt1.o` and `lib/wasm32-wasi`.

```bash
jolt build --release --runtime none --target wasm32 math_ffi.jt -o math.wasm
jolt build --release --runtime none --target wasm32 --emit obj math_ffi.jt -o math.o
WASI_SYSROOT=/opt/wasi-sdk/share/wasi-sysroot jolt build --release --runtime none --target wasm32-wasi src/main.jt -o app.wasm
```
