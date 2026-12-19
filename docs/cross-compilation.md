[← CLI & Package Manager](cli.md) · [Documentation Home](README.md) · [Design Decisions →](decisions.md)

# Cross-Compilation, C Libraries & Freestanding

Jolt uses LLVM 21 with native OS backends under `lib/core/sys/` and `lib/std/sys/` (zero POSIX shims on Windows, zero `winpthreads`), letting a single `jolt` installation target desktop, server, mobile, and bare-metal platforms.

---

## Target Aliases & Triples

Pass `--target <alias-or-triple>` to `jolt build`:

| Alias | LLVM Target Triple | OS Backend |
| --- | --- | --- |
| `linux-x64` | `x86_64-unknown-linux-gnu` | Linux (`epoll`, POSIX, `getrandom`) |
| `linux-arm64` | `aarch64-unknown-linux-gnu` | Linux (`epoll`, POSIX, `getrandom`) |
| `macos-arm64` | `arm64-apple-darwin` | Darwin (`kqueue`, POSIX, `arc4random_buf`) |
| `macos-x64` | `x86_64-apple-darwin` | Darwin (`kqueue`, POSIX, `arc4random_buf`) |
| `ios-arm64` | `arm64-apple-ios15.0` | Darwin / iOS |
| `ios-sim-arm64` | `arm64-apple-ios15.0-simulator` | Darwin / iOS Simulator |
| `windows-x64` | `x86_64-w64-windows-gnu` | Native Win32 (`WSAPoll`, `CreateThread`, `BCryptGenRandom`) |
| `windows-arm64` | `aarch64-w64-windows-gnu` | Native Win32 |
| `android-arm64` | `aarch64-linux-android24` | Android / Bionic + Linux (`epoll`) |
| `android-x64` | `x86_64-linux-android24` | Android / Bionic + Linux (`epoll`) |

Full LLVM triples (e.g. `aarch64-linux-android28`) are also accepted directly.

---

## Building Cross-Target Executables

```bash
# Linux ARM64 (uses aarch64-linux-gnu-gcc when present)
jolt build --release --target linux-arm64 src/main.jt -o app-arm64

# Windows x64 from Linux (uses x86_64-w64-mingw32-gcc)
jolt build --release --target windows-x64 src/main.jt -o app.exe

# Android ARM64 (auto-discovers ANDROID_NDK_HOME / ANDROID_NDK_LATEST_HOME)
jolt build --release --target android-arm64 src/main.jt -o app-android

# Emit object files for linking on macOS/Xcode
jolt build --release --target macos-arm64 --emit obj src/main.jt -o app.o
jolt build --release --target ios-sim-arm64 --emit obj src/main.jt -o app_ios.o
```

Override the linker or archiver at any time with environment variables:

- `JOLT_CC` — Explicit C compiler / linker executable
- `JOLT_AR` — Explicit archiver (defaults to `llvm-ar-21 --format=darwin` when cross-archiving for macOS/iOS)

---

## Emitting Shared & Static C Libraries

Export Jolt functions with the C ABI using `@extern("C")` on an `export function`:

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

Compile as a shared library (`.so` / `.dylib` / `.dll`) or static archive (`.a`):

```bash
# Shared library
jolt build --release --runtime none --emit shared math_ffi.jt -o libjoltmath.so

# Static archive
jolt build --release --runtime none --emit static math_ffi.jt -o libjoltmath.a

# Cross-compile an Android shared library
jolt build --release --runtime none --target android-arm64 --emit shared math_ffi.jt -o libjoltmath.so
```

Call it from C:

```c
#include <stdio.h>

extern int jolt_add_i32(int a, int b);
extern int jolt_mul_i32(int a, int b);

int main(void) {
  printf("%d %d\n", jolt_add_i32(20, 22), jolt_mul_i32(6, 7));
  return 0;
}
```

---

## Calling C from Jolt

Declare external C functions with `@extern("C")` (requires `"unsafe": true` in `jolt.json` and an `unsafe` block at the call site):

```ts
import { Pointer } from "std/mem";

@extern("C")
declare function puts(text: Pointer<u8>): i32;
```

Use `@layout("C")`, `@packed`, and `@align(N)` on object types to match C struct layouts exactly. See [Low-Level Programming](low-level.md) for details.

---

## Freestanding Mode (`"runtime": "none"`)

Set `"runtime": "none"` in `jolt.json` (or pass `--runtime none`) to compile without linking `libjolt_core.a`:

```json
{
  "name": "kernel",
  "entry": "src/main.jt",
  "runtime": "none",
  "unsafe": true
}
```

In freestanding mode, the compiler statically rejects any feature that requires the runtime allocator or scheduler (heap-backed strings/arrays, `async`/`spawn`, `Channel`) while allowing fixed arrays (`Array<T, N>`), `@layout("C")` structs, `Pointer<T>`, `Atomic<T>`, `volatile`, inline `asm`, and `@extern("C")` FFI.
