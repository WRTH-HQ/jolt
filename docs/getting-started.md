[Documentation Home](README.md) · Next: [Basics](basics.md)

# Getting Started

This chapter walks you through installing Jolt, compiling and running your first program, starting a multi-file project, and adjusting your mental model if you are coming from TypeScript.

## Installing Jolt

Jolt distributes standalone toolchains for Linux (`x86_64` and `arm64`), macOS (`arm64`), and Windows (`x86_64`). Each archive contains the `jolt` compiler, its bundled LLVM shared library, the core runtime library (`libjolt_core`), and the standard library (`lib/std/`), so you do not need to install LLVM separately.

On Linux or macOS, run the installer script:

```bash
curl -fsSL https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.sh | bash
```

On Windows, run the PowerShell installer:

```powershell
powershell -c "irm https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.ps1 | iex"
```

The installer verifies the archive's SHA-256 checksum, unpacks it into `~/.jolt`, and adds `~/.jolt/bin` to your shell profile. Open a new terminal and verify the installation:

```bash
jolt --version
```

Jolt generates native object files internally using its bundled LLVM 21. On Linux and Windows, standalone releases also bundle LLD and minimal CRT libraries so `jolt run` and `jolt build` work out of the box with no GCC, Visual Studio, or MSYS2 installed (set `JOLT_CC` if you prefer to link with a system compiler). On macOS, linking uses Xcode Command Line Tools (`xcode-select --install`).

## Hello, World

Create a file named `hello.jt` with the following contents:

```ts
function main(): void {
  console.log("Hello, Jolt!");
}
```

Unlike JavaScript or TypeScript scripts, Jolt programs do not execute arbitrary statements at the top level of a file. The top level of a module holds declarations only: imports, exports, functions, classes, types, interfaces, enums, and constants. Execution always begins in `main`.

Compile and run the file in one step:

```bash
jolt run hello.jt
```

When you are ready to produce a standalone optimized binary, pass `--release` to `jolt build`:

```bash
jolt build --release hello.jt -o hello
./hello
```

`jolt build --release` enables LLVM `-O3` optimizations, dead-code stripping, and cross-module bitcode inlining with `libjolt_core.bc`.

## Creating a project

Real programs usually span multiple files and pull in dependencies. Use `jolt init` to scaffold a project directory:

```bash
jolt init greeter
cd greeter
```

This creates a `jolt.json` manifest and a starter entry file at `src/main.jt`:

```json
{
  "name": "greeter",
  "version": "0.1.0",
  "entry": "src/main.jt"
}
```

Inside a project directory, `jolt run` and `jolt build` automatically pick up the `entry` field from `jolt.json` without needing a file path. Use `jolt check` to run parsing, type checking, ownership analysis, and permission checks without linking; `jolt fmt` to rewrite files in Jolt's standard layout; and `jolt test` to discover and run every `*.test.jt` file in the project.

Dependencies can point to a local directory or a Git repository:

```bash
jolt add ../shared-utils
jolt add https://github.com/example/jolt-router.git --tag v1.0.0
jolt install --frozen
```

Running `jolt install` writes exact resolved revisions into `jolt.lock`, and `jolt install --frozen` verifies that the lockfile matches `jolt.json` during CI builds.

## Coming from TypeScript

If you already write TypeScript, Jolt's syntax will feel immediately familiar, but the runtime model is much closer to Rust or C. Five changes account for most of the difference.

First, **errors are values rather than exceptions**. Jolt has no `throw` statement and no runtime exception unwinding. Any function that can fail returns `Result<T, E>`, constructed with `Ok(value)` or `Err(error)`. Callers either propagate the error up the call stack with `try` or handle it on the spot with `catch`:

```ts
import { readText, IoError } from "std/fs";

function loadConfig(path: string): Result<string, IoError> {
  const text = try readText(path);
  return Ok(text.trim());
}

function main(): void {
  const cfg = loadConfig("app.conf") catch "default";
  console.log(cfg);
}
```

In `loadConfig`, `try readText(path)` returns `Err(e)` early if reading fails, and otherwise binds the file contents to `text`. In `main`, `catch "default"` supplies a fallback string so `cfg` is a plain `string`.

Second, **there is only one "no value": `null`**. Jolt removes `undefined`, `any`, and `unknown`. An optional value has type `T?` and must be narrowed before its inner value can be used:

```ts
function greet(name: string?): string {
  if (name !== null) {
    return `Hello, ${name}!`;
  }
  return "Hello, stranger!";
}
```

Third, **memory is managed by inferred ownership instead of a garbage collector**. Every heap-allocated object has a single owner and is freed deterministically when that owner's scope ends. When you pass an object to a function that only reads or mutates it, the compiler borrows it automatically without requiring `&` or lifetime annotations. When you pass it to a function that stores it or moves it into a data structure, ownership transfers unless you explicitly call `.clone()`.

```ts
type User = { name: string };

function printName(u: User): void {
  console.log(u.name);
}

function main(): void {
  const user: User = { name: "Ada" };
  printName(user);
  console.log(user.name);
}
```

Because `printName` only reads `u.name`, the compiler lends `user` for the duration of the call, so `user` remains valid on the following line and is freed when `main` exits.

Fourth, **numbers have explicit widths and strings are valid UTF-8**. `number` is an alias for `f64`, just as in TypeScript, and Jolt adds `f32`, signed integers (`i8`, `i16`, `i32`, `i64`, `isize`), and unsigned integers (`u8`, `u16`, `u32`, `u64`, `usize`). Standard integer arithmetic stops on overflow rather than silently wrapping; when wrapping or saturating behavior is wanted, `std/math` provides `wrap`, `clamp`, and `safe`. Strings are immutable UTF-8 text and are not indexed by raw integer positions; you slice them using positions returned by searches, `.first(n)` for characters, or `TextEncoder.encode` when you want raw bytes.

Fifth, **concurrency runs across all CPU cores without data races**. Calling an `async` function or `spawn` schedules a task on Jolt's multi-core work-stealing runtime. Ownership rules prevent two tasks from mutating the same unsynchronized object; tasks communicate by moving values over `Channel<T>` or sharing state explicitly through `Shared<T>`.

## Where to go next

Continue to [Chapter 1: Basics](basics.md) for the full language guide, browse the [Standard Library Reference](std/README.md) to explore the built-in modules, or read the [CLI and Package Manager Manual](cli.md) for project configuration and editor setup.
