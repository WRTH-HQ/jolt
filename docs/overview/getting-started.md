# Getting Started

This chapter covers installing Jolt, building and running your first program, creating a multi-file project, and understanding the five core ideas behind the language.

## Installing Jolt

Jolt ships standalone toolchains for Linux (`x86_64` and `aarch64`), macOS (`aarch64`), and Windows (`x86_64`). Each release archive includes the `jolt` compiler, its bundled LLVM shared library, the core runtime library (`libjolt_core`), and the standard library (`lib/std/`), so no separate LLVM installation is needed.

On Linux or macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.sh | bash
```

On Windows (PowerShell):

```powershell
powershell -c "irm https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.ps1 | iex"
```

The installer verifies the archive SHA-256 checksum, unpacks it into `~/.jolt`, and adds `~/.jolt/bin` to your shell profile. Open a new terminal and check the installation:

```bash
jolt --version
```

Jolt generates native object files internally using its bundled LLVM 21. On Linux and Windows, standalone releases also bundle LLD and minimal CRT libraries so `jolt run` and `jolt build` work without a separate C compiler installed (set `JOLT_CC` to link with a specific system compiler). On macOS, linking uses Xcode Command Line Tools (`xcode-select --install`).

## Hello, World

Create a file named `hello.jt`:

```ts
function main(): void {
  console.log("Hello, Jolt!");
}
```

A Jolt module holds declarations only at the top level: imports, exports, functions, classes, types, interfaces, enums, and compile-time constants. Execution starts in `main`.

Build and run the program:

```bash
jolt run hello.jt
```

To build a standalone optimized executable, pass `--release` to `jolt build`:

```bash
jolt build --release hello.jt -o hello
./hello
```

`jolt build --release` enables LLVM `-O3` optimizations, dead-code stripping, and cross-module bitcode inlining with `libjolt_core.bc`.

## Creating a project

Use `jolt init` to create a project directory with a manifest and an entry file:

```bash
jolt init greeter
cd greeter
```

This creates `jolt.json` and `src/main.jt`:

```json
{
  "name": "greeter",
  "version": "0.1.0",
  "entry": "src/main.jt"
}
```

Inside a project directory, `jolt run`, `jolt build`, and `jolt check` read the `entry` path from `jolt.json` automatically:

- `jolt check` runs parsing, type checking, ownership checking, and permission checking without linking.
- `jolt fmt` formats files in Jolt's standard layout.
- `jolt test` discovers and runs every `*.test.jt` file in the project.

Dependencies can point to a registry package, a local directory, or a Git repository:

```bash
jolt add ../shared-utils
jolt add https://github.com/example/jolt-router.git --tag v1.0.0
jolt install --frozen
```

Running `jolt install` writes exact resolved revisions and checksums to `jolt.lock`. `jolt install --frozen` verifies that `jolt.lock` matches `jolt.json` without changing it.

## Core concepts

Five rules shape every Jolt program:

### 1. Errors are values

Jolt has no exceptions and no `throw` statement. A function that can fail returns `Result<T, E>`, constructed with `Ok(value)` or `Err(error)`. Callers pass errors up with `try` or handle them in place with `catch`:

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

In `loadConfig`, `try readText(path)` returns `Err(e)` early if reading fails, and otherwise binds the file contents to `text`. In `main`, `catch "default"` supplies a fallback value so `cfg` has type `string`.

### 2. One absent value: `null`

A value that may be absent has type `T?`. The compiler requires you to narrow a `T?` value before using it:

```ts
function greet(name: string?): string {
  if (name !== null) {
    return `Hello, ${name}!`;
  }
  return "Hello, stranger!";
}
```

### 3. Inferred ownership, no garbage collector

Every heap-allocated object has one owner and is freed deterministically when its owner's scope ends. When you pass an object to a function that only reads or modifies it, the compiler borrows it automatically. When you pass an object to a function that stores it, ownership moves to that function unless you pass `.clone()`:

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

Because `printName` only reads `u.name`, the compiler lends `user` for the call. `user` remains valid on the next line and is freed when `main` returns.

### 4. Exact numeric types and UTF-8 strings

`number` is a 64-bit float (`f64`). Jolt also provides `f32`, signed integers (`i8`, `i16`, `i32`, `i64`, `i128`, `isize`), unsigned integers (`u8`, `u16`, `u32`, `u64`, `u128`, `usize`), and `BigInt` in `std/math`. Integer overflow stops the program in debug and test builds; `std/math` provides `wrap`, `clamp`, and `safe` for explicit wrapping, saturating, or checked arithmetic.

Strings are immutable UTF-8 text. String positions have type `StringPos`, returned by search and stepping methods, so slicing never splits a multi-byte character.

### 5. Multi-core concurrency without data races

Calling an `async` function or `spawn` schedules a lightweight task on Jolt's multi-core work-stealing runtime. Ownership rules prevent two tasks from modifying the same unsynchronized object at the same time. Tasks move values through `Channel<T>` or share mutable state through `Shared<T>`.

## Next steps

Read [Chapter 1: Names, variables, functions and operators](../guide/basics.md) for the full language guide, browse the [Standard Library Reference](../std/README.md), or read the [CLI and Package Manager Manual](../tooling/cli.md).
