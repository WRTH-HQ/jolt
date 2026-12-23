# Projects, modules and tools

One tool, `jolt`, builds, runs, checks, tests, formats, and manages packages.

## A project

```
my-app/
  jolt.json
  src/
    main.jt
    config.jt
    config.test.jt
```

```json
{
  "name": "my-app",
  "version": "0.1.0",
  "edition": 1,
  "entry": "src/main.jt",
  "dependencies": {
    "http": { "git": "https://example.com/acme/http.git", "version": "1.2.0", "allow": ["net"] },
    "yaml": { "git": "https://example.com/acme/yaml.git", "version": "0.4.0" }
  }
}
```

`jolt.json` is the single project configuration file.

- **`edition`** specifies the language edition of the package so newer editions can evolve without breaking older packages in the same dependency graph.
- **`allow`** declares which capabilities a dependency may use; see [What a dependency is allowed to do](#what-a-dependency-is-allowed-to-do).
- **`"runtime": "none"`** enables freestanding mode; see [low-level programming](low-level.md#without-an-operating-system).

## Commands

| Command            | Purpose |
| ------------------ | ------- |
| `jolt init [<name>]` | Create a new project |
| `jolt run`         | Build and run the program |
| `jolt build`       | Build a native executable or library (`--release`, `--target <triple>`) |
| `jolt check`       | Type-check, ownership-check, and permission-check without linking |
| `jolt test`        | Discover and run `*.test.jt` files |
| `jolt fmt`         | Format source files in Jolt's standard layout |
| `jolt add <pkg>`   | Add and install a dependency |

See the [CLI manual](../tooling/cli.md) for all subcommands and flags.

`jolt run` exits with the program's exit code. If the program is terminated by a signal, `jolt run` reports the signal number and exits with `128 + signal`.

Deep nesting in blocks, parentheses, or operator chains is bounded to prevent stack overflow in the compiler. Exceeding the limit reports `nested-too-deep` at that location.

## Formatting

`jolt fmt` formats files into one canonical layout with no style configuration:

```ts
import {readText} from "std/fs"
function total(items:Item[],tax:number):number{
  let sum=0
  for(const item of items){sum+=item.price*(item.count)}
  return sum*(1+tax)
}

import { readText } from "std/fs";
function total(items: Item[], tax: number): number {
  let sum = 0;
  for (const item of items) {
    sum += item.price * item.count;
  }
  return sum * (1 + tax);
}
```

- **Indentation and width.** Two spaces per level, targeting 80 columns when breaking lines.
- **Semicolons.** Statements end with `;`.
- **Lists.** Arguments, parameters, array literals, and object literals stay on one line when they fit, or break to one item per line with a trailing comma. An object whose first field starts on a new line stays multi-line.
- **Members.** Class, interface, and enum members are always one per line.
- **Blank lines.** Blank lines between statements and members are preserved, collapsed to at most one.
- **Literals.** Strings, numbers, and template strings keep their original spelling.
- **Parentheses.** Redundant parentheses are removed; clarifying parentheses such as `(a - b) as usize`, `(a && b) || c`, and `(-a) ** b` are preserved or added.
- **Comment safety.** Standalone comments stay above the item they precede, and end-of-line comments stay on the same line. If a comment sits where it cannot be preserved without moving it (such as inside an expression), `jolt fmt` leaves the file untouched and reports the comment.
- **AST verification.** The formatter parses its own output and compares it against the input before writing. Files with syntax errors are left untouched.

`jolt fmt --check` leaves files untouched, prints any files that would change, and exits non-zero if formatting is needed.

## Modules

Each `.jt` file is a module with explicit `import` and `export` declarations:

```ts
// config.jt
export type Config = { port: u16; root: string };

export function parsePort(text: string): Result<u16, ParseError> { ... }
```

```ts
// main.jt
import { Config, parsePort } from "./config";
import { readText, IoError } from "std/fs";
import { Server } from "http";
```

- **Import paths.** Relative paths (`"./..."`, `"../..."`) import from the same package, `"std/..."` imports from the standard library, and bare package names import from dependencies declared in `jolt.json`.
- **Relative resolution.** `"./config"` resolves to `config.jt` in the same directory; `.jt` is optional. A missing path reports `unknown-module`.
- **Explicit exports.** Only declarations marked `export` can be imported by another module; unexported declarations are private to their file. Rename imports with `as` (`import { parse as parsePort }`).
- **Entry module.** Building a program compiles the entry file and every module it imports, reading each module once. Execution starts in the `main` of the entry file; `main` in an imported module is an ordinary function.
- **Named exports only.** Jolt uses named exports (`export function`, `export const`, `export { ... }`). Default imports are used only for [embedded files](#embedding-files). `export` is valid at module top level only.
- **No import cycles.** Circular imports are a compile error (`import-cycle`).
- **No top-level execution.** A module's top level holds only declarations (`function`, `class`, `type`, `interface`, `enum`, `const`, `import`, `export`, and `test(...)` in `*.test.jt` files). There is no module-level `let`.
- **Compile-time constants.** A module-level `const` may call pure functions during compilation and embed the computed result directly into the binary. Constants that trap at compile time or exceed ten million evaluation steps are compile errors.

```ts
function buildCrcTable(): Array<u32, 256> { ... }

const CRC_TABLE = buildCrcTable();
```

A module-level `const` is deeply read-only (`CRC_TABLE[0] = 1` and `CONFIG.tags.push("x")` are compile errors) so every task can read it safely without locks. Runtime-only types such as `Shared` and `Channel` cannot be module-level constants. Class `static` fields follow the same rules.

Because modules hold no mutable global state and run no code on import, program state is created in `main` and passed explicitly (or shared via `Shared<T>`).

## The program entry

```ts
import { readText, IoError } from "std/fs";
import { args } from "std/os";

function main(): Result<void, IoError> {
  const path = args().at(0) ?? "README.md";
  const text = try readText(path);
  console.log(`${text.byteLength} bytes`);
  return Ok();
}
```

A program starts in `main`. Files without `main` can be checked with `jolt check` or compiled as libraries (`--emit obj|bc|shared|static`). `main` takes no parameters, may be `async`, and may return `void` or `Result<void, E>`. Returning `Err` from `main` prints the error to standard error and exits with status 1.

### Console output

`console` is available in application code without an import (dependencies require the `io` permission). `console.log` writes all arguments separated by spaces to standard output using [Jolt's value format](objects.md#printing). Every argument is printed literally; interpolate values with template strings (`${...}`). Format placeholders like `%d` or `%s` in the first of multiple arguments are rejected at compile time so they are never printed by mistake:

```ts
console.log("%d items", count);      // error: `%d` is written as it is
console.log("%" + "d items", count); // error: the same text, joined
console.log(`${count} items`);
console.log("100%", count);
```

`console.error` writes to standard error. Leveled log methods write to standard error prefixed with `[level]` according to the `JOLT_LOG` environment variable (`trace`, `debug`, `info`, `warn`, or `off`; defaults to `info`):

| Call | Level | Written when `JOLT_LOG` is |
| ---- | ----- | -------------------------- |
| `console.warn` | `warn` | Anything except `off` |
| `console.info` | `info` | `trace`, `debug`, `info` (default) |
| `console.debug` | `debug` | `trace` or `debug` |
| `console.trace` | `trace` | `trace` |

Arguments to leveled log calls are always evaluated before filtering so side effects do not depend on `JOLT_LOG`. `console.trace` logs at `trace` level and does not print a stack trace.

### Process arguments, environment, and exit

OS interaction is imported explicitly from `std/os`:

```ts
import { args, program, env, exit } from "std/os";

function main() {
  const given = args();
  console.log(given.length, given.at(0) ?? "no argument", program());
  const home = env("HOME") ?? "/";
  if (given.length === 0) {
    exit(2);
  }
  console.log(home);
}
```

- `args()` returns the command-line arguments passed after the program name as `string[]` (the first user argument is `args()[0]`).
- `program()` returns the executable path.
- `env(name)` returns `string?` (`null` if unset).
- `exit(code)` terminates the process immediately with exit status `code` without running cleanups. Prefer returning from `main` so cleanups run.

## Tests

Tests live alongside source files in `*.test.jt` files and are excluded from normal builds:

```ts
import { test, expect } from "std/test";
import { sleep, timeout } from "std/time";
import { parsePort } from "./config";

test("accepts a valid port", () => {
  expect(parsePort("8080")).toEqual(Ok(8080));
});

test("rejects text", () => {
  expect(parsePort("abc").ok).toBe(false);
});

test("gives up after the time limit", async () => {
  const r = await timeout(10, sleep(1000));
  expect(r.ok).toBe(false);
});
```

- **Top-level declarations.** `test(name, fn)` is valid at module top level in `*.test.jt` files only, and runs tests in declaration order.
- **`expect(value)`.** `toBe(expected)` and `toEqual(expected)` both compare by value (`===`). `expect(value)` borrows owned values without copying, so `value` stays usable afterward (pass `.clone()` when asserting on a [view](types.md#a-part-of-an-array-is-a-view)).
- **Running tests.** `jolt test` runs all `*.test.jt` files passed on the command line or found under the current directory (skipping dot-directories, `target`, and `node_modules`). Pass `--check-memory` to verify zero leaks and zero use-after-free bugs, `--filter <pat>` to filter by test name, or `--bench` to run `bench(...)` benchmarks.

```
$ jolt test
config.test.jt
ok   accepts a valid port
FAIL rejects text
  expected: false
  received: true
2 tests, 1 failed
1 file, 1 failed
```

## The standard library

| Module            | Contents |
| ----------------- | -------- |
| built in          | `string`, `T[]`, `Map`, `Set`, `Math`, `console`, `Result`, `Promise`, `Shared`, `Weak`, `Channel`, `spawn`, `blocking`, `TaskGroup`, `isolate`, `StringPos`, `View` |
| `std/cli`         | Command-line argument and flag parser |
| `std/collections` | `Deque<T>`, `PriorityQueue<T>`, `Pool<T>`, `Handle<T>` |
| `std/compress`    | `gzip`, `gunzip`, `deflate`, `inflate`, `zlib` |
| `std/crypto`      | `Sha256`, `Sha512`, `HmacSha256`, `AesGcm`, `Ed25519`, `Hex`, `Base64`, `randomBytes` |
| `std/fs`          | Files, `File`, directories, `Symlink`, metadata |
| `std/http`        | Async HTTP/1.1, HTTP/2, TLS, WebSockets, SSE (`fetch`, `serve`, `serveAsync`) |
| `std/io`          | `Reader`, `Writer`, `Buffer`, `readLine`, `readAll`, `writeStdout`, `writeStderr`, `Utf8` |
| `std/json`        | Typed `Json.parse<T>` and `Json.stringify` |
| `std/log`         | Structured leveled logging |
| `std/math`        | `BigInt`, `wrap`, `clamp`, `safe` arithmetic helpers |
| `std/mem`         | `Pointer`, `Arena`, `Atomic`, `volatile`, `sizeOf`, `alignOf`, `alloc`, `realloc`, `free`, `asm` |
| `std/net`         | Async TCP, UDP, and TLS listeners and streams |
| `std/os`          | `args`, `program`, `env`, `setEnv`, `exit`, `os`, `arch`, `cpuCount` |
| `std/path`        | Cross-platform path joining, normalization, and splitting |
| `std/process`     | `Command`, child process spawning, `pid` |
| `std/random`      | [`random`](types.md#numbers) |
| `std/regex`       | Linear-time `RegExp` matching, capture groups, and replacement |
| `std/test`        | `test`, `bench`, `expect` |
| `std/time`        | Clocks, `DateTime`, `TimeZone`, `sleep`, `timeout`, `AbortController`, `AbortSignal` |

See the [Standard Library Reference](../std/README.md) for detailed module documentation.

## Embedding files

Embed static files directly into the compiled binary using an import with a `with` attribute:

```ts
import schema from "./schema.sql" with { type: "text" };
import logo from "./logo.png" with { type: "bytes" };
```

`type: "text"` produces a `string` (validated as UTF-8 at compile time); `type: "bytes"` produces a `Bytes` (`u8[]`). Embedded files must live inside the package that imports them.

## One executable, any target

`jolt build` compiles a program into a single standalone executable with no external runtime to install. Pass `--target <triple>` to cross-compile for another operating system or CPU architecture from the same machine. See [Cross-Compilation](../tooling/cross-compilation.md).

## What a dependency is allowed to do

Memory safety prevents a dependency from corrupting memory, but does not stop a parser library from reading files or opening network sockets. Jolt enforces capability permissions on third-party packages at compile time.

By default, a dependency can perform pure computation only. Capabilities are granted explicitly in the application's `jolt.json`:

| Permission | Allows |
| ---------- | ------ |
| `fs`       | `std/fs` |
| `net`      | `std/net`, `std/http` |
| `os`       | `std/os`, `std/process` |
| `io`       | `console`, `std/io` standard streams |
| `unsafe`   | `unsafe` code and `std/mem` |

```json
"dependencies": {
  "http": { "git": "...", "version": "1.2.0", "allow": ["net"] },
  "yaml": { "git": "...", "version": "0.4.0" }
}
```

Here `yaml` cannot access files, the network, environment variables, terminal I/O, or raw memory.

- **No privilege escalation.** Transitive dependencies of `yaml` are restricted to the intersection of permissions granted along every path to them, so the root `jolt.json` controls every capability in the program.
- **`unsafe` implies all permissions** because external C code is unchecked.
- **Clocks and randomness** (`std/time`, `std/random`) require no permission.
- **Capability passing.** Permissions restrict what a dependency can import on its own, not values passed to it as arguments (a dependency handed an open `File` can write to it without needing `fs`).
- **Application code.** The root application may use all safe standard library modules and enables `unsafe` with `"unsafe": true` in `jolt.json`.

If a dependency starts importing a module it was not granted, compilation fails:

```
error: package `yaml` 0.5.0 imports `std/net`, which it is not allowed to use
  add "allow": ["net"] to its entry in jolt.json if you trust it with the network
```

## Publishing a library

A Jolt library is a normal package with a `jolt.json` and `.jt` source files; no separate header or declaration files are needed.

Because the compiler infers parameter ownership modes from function bodies, changing a public function's body to mutate or consume an argument can affect callers. Library authors can pin public API contracts by writing `mut`, `own`, or `ref` explicitly in exported signatures:

```ts
export function archive(own user: User): void { ... }
export function find(inv: Inventory, sku: string): ref Item? { ... }
```

The compiler verifies that the function body upholds the written signature.

## Conditional compilation

Use `@target(...)` on top-level declarations, `import` statements, and `export { ... }` lists to include code only for matching operating systems or CPU architectures:

```ts
@target("unix")
import { openPipe } from "./pipe_unix.jt";
@target("windows")
import { openPipe } from "./pipe_windows.jt";

@target("linux", "macos")
const PATH_SEP = "/";
@target("windows")
const PATH_SEP = "\\";

@target("macos", "aarch64")
function cacheLineBytes(): usize {
  return 128;
}

@target("!macos")
function cacheLineBytes(): usize {
  return 64;
}

@target("macos", "!aarch64")
function cacheLineBytes(): usize {
  return 64;
}
```

Valid target names are string literals, optionally prefixed with `!` to negate:

- **Operating systems:** `"linux"`, `"macos"`, `"windows"`, `"android"`, `"ios"`, and `"unix"` (matches any non-Windows OS).
- **CPU architectures:** `"x86_64"` and `"aarch64"`.

Within a single `@target(...)` attribute, positive OS names are ORed, positive CPU names are ORed, negated names are ANDed, and the OS and CPU conditions are ANDed together. For example, `@target("macos", "ios", "aarch64")` matches macOS or iOS on 64-bit ARM, and `@target("!windows")` matches every non-Windows target. Multiple `@target(...)` attributes on the same declaration are ANDed.

Inactive branches are still parsed and validated for typos on every machine, and `jolt fmt` formats all branches together. Inactive declarations and imports are dropped before module loading and type checking, so platform-specific files and `@extern("C")` declarations only need to exist on their own target. Use `jolt check --target <triple>` and `jolt build --target <triple>` to verify or compile another target from any host.
