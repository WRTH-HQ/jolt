[← Documentation Home](README.md) · [Chapter 1: Basics →](basics.md)

# Getting Started

This guide walks you through installing Jolt, running your first native program, creating a project, and understanding the core differences from TypeScript in five minutes.

---

## 1. Installation

Standalone releases bundle the `jolt` compiler, LLVM, `libjolt_core`, and the standard library (`lib/std/`). You do **not** need to install LLVM separately.

### Linux & macOS

```bash
curl -fsSL https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.sh | bash
```

### Windows (PowerShell)

```powershell
powershell -c "irm https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.ps1 | iex"
```

Restart your terminal (or follow the printed `PATH` instruction) and verify:

```bash
jolt --version
```

> **Note:** Linking native binaries on your host requires a C linker (`cc` / `gcc` / `clang` on Linux, Xcode Command Line Tools on macOS, or MinGW-w64 `gcc` / MSYS2 UCRT64 on Windows).

---

## 2. Hello, World!

Create a file named `hello.jt`:

```ts
function main(): void {
  console.log("Hello, Jolt!");
}
```

Every executable program starts in `main()`. Top-level code holds only declarations (functions, classes, types, `const` values, imports, and exports).

Compile and run it in one step:

```bash
jolt run hello.jt
```

Or build an optimized native executable:

```bash
jolt build --release hello.jt -o hello
./hello
```

---

## 3. Creating a Project

Use `jolt init` to scaffold a new project:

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

Run, check, format, and test your project:

```bash
jolt run                  # compile and run the project's entry file
jolt build --release      # build an optimized release executable
jolt check                # type-check and ownership-check without linking
jolt fmt src/main.jt      # format source in the standard layout
jolt test                 # discover and run all *.test.jt files
```

Add dependencies from local paths or Git repositories:

```bash
jolt add ../my-utils
jolt add https://github.com/example/jolt-router.git --tag v1.0.0
jolt install --frozen
```

---

## 4. Coming from TypeScript: 5-Minute Mental Model

If you know TypeScript, you already know 90% of Jolt's syntax. Here are the five key shifts that give Jolt native speed and memory safety:

### 1. Explicit errors with `Result<T, E>`

Jolt has no `throw` or runtime exceptions. Functions that can fail return `Result<T, E>`. Use `try` to propagate an error to the caller, or `catch` to handle it locally:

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

### 2. Optionals use `T?` and `null`

There is no `undefined`, `any`, or `unknown`. Optional values are written `T?` and must be checked before use:

```ts
function greet(name: string?): string {
  if (name !== null) {
    return `Hello, ${name}!`;
  }
  return "Hello, stranger!";
}
```

### 3. Inferred ownership (no garbage collector)

Every value has a single owner and is freed automatically when its scope ends. Passing an object to a function that only reads it **borrows** it automatically — no `&` or lifetime annotations required. Passing it to a function that stores it **moves** ownership unless you call `.clone()`.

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

See [Ownership](ownership.md) for all eight rules.

### 4. Sized numeric types & UTF-8 strings

- `number` is a 64-bit IEEE float (`f64`). For integers and systems programming, use `i8`, `i16`, `i32`, `i64`, `isize`, `u8`, `u16`, `u32`, `u64`, `usize`, and `f32`.
- Integer arithmetic checks for overflow by default; use `wrap` or `clamp` from `std/math` when wrapping or saturating is intended.
- Strings are valid UTF-8 and are never indexed by raw integer offsets; use search positions, `.first(n)`, `.split(...)`, or `TextEncoder.encode(...)` for raw bytes.

### 5. Multi-core concurrency without data races

`async` functions and `spawn` tasks run across all CPU cores. Values passed into `spawn` are moved or shared explicitly via `Shared<T>` and `Channel<T>`, so data races are impossible in safe code.

---

## Next Steps

- Read **[Chapter 1: Basics](basics.md)** to start the full language guide.
- Browse the **[Standard Library Reference](std/README.md)** to see all 16 built-in `std/*` modules.
- Check the **[CLI & Package Manager Guide](cli.md)** for flags, permissions, and VS Code LSP setup.
