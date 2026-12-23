# Projects, modules and tools

A single command-line tool, `jolt`, handles project scaffolding, dependency management, type and ownership checking, formatting, testing, and native compilation.

## A project

A Jolt project has one manifest file (`jolt.json`) at its root and `.jt` source files underneath:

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

- **`edition`** specifies the language edition so newer editions can evolve without breaking older packages in the same build.
- **`allow`** lists the capabilities granted to a dependency; see [What a dependency is allowed to do](#what-a-dependency-is-allowed-to-do).
- **`"runtime": "none"`** enables freestanding mode; see [Without an operating system](low-level.md#without-an-operating-system).

## Commands

| Command | Purpose |
| --- | --- |
| `jolt init [<name>]` | Create a new project |
| `jolt run` | Build and run the program |
| `jolt build` | Build a native executable or library (`--release`, `--target <triple>`) |
| `jolt check` | Type-check, ownership-check, and permission-check without linking |
| `jolt test` | Discover and run `*.test.jt` files |
| `jolt fmt` | Format source files in Jolt's standard layout |
| `jolt add <pkg>` | Add and install a dependency |

See the [CLI manual](../tooling/cli.md) for all subcommands, workspaces, lockfiles, and flags.

`jolt run` exits with the program's exit code. If a signal terminates the program, `jolt run` reports the signal number and exits with `128 + signal`.

## Formatting

`jolt fmt` rewrites source files into a single canonical layout with no style configuration:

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

### Layout rules

- Two-space indentation, targeting 80 columns when breaking lines, with semicolons ending statements.
- Lists (arguments, parameters, array literals, object literals) stay on one line when they fit, or break to one item per line with a trailing comma. Class, interface, and enum members are always one per line.
- Blank lines between statements and members are preserved up to one consecutive blank line. String, number, and template literals keep their exact spelling.
- Redundant parentheses are removed while clarifying parentheses (`(a - b) as usize`, `(a && b) || c`, `(-a) ** b`) are kept.

### Safety guarantees

`jolt fmt` parses its own output and compares the AST against the input before writing, and skips files with syntax errors. Standalone and trailing comments stay attached to their statements; if a comment sits inside an expression where it cannot be placed safely, `jolt fmt` leaves the file untouched and reports the location.

Use `jolt fmt --check` in CI to verify formatting without modifying files.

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

### Imports and exports

- **Path kinds.** Relative paths (`"./..."`, `"../..."`) import files from the same package (`.jt` is optional), `"std/..."` imports from the standard library, and bare package names import dependencies declared in `jolt.json`.
- **Named exports.** Only top-level declarations marked `export` are visible to other modules; unexported items are private to their file. Rename an import with `as` (`import { parse as parsePort }`). Default imports are used only for [embedded files](#embedding-files).
- **Entry module and cycles.** Building an executable compiles the entry module and every module it imports, loading each file once. Execution starts in the entry module's `main`. Circular imports are rejected (`import-cycle`).

### Top-level declarations and compile-time constants

Modules run no code on import. The top level of a module holds declarations only (`function`, `class`, `type`, `interface`, `enum`, `const`, `import`, `export`, plus `test(...)` in `*.test.jt` files). There is no module-level `let`.

A module-level `const` (or class `static` field) may call pure functions at compile time, embedding the computed value directly into the binary:

```ts
function buildCrcTable(): Array<u32, 256> { ... }

const CRC_TABLE = buildCrcTable();
```

Module-level constants are deeply read-only (`CRC_TABLE[0] = 1` and `CONFIG.tags.push("x")` are compile errors) so every task can read them safely without locks. Runtime types (`Shared`, `Channel`) cannot be module-level constants. Program state is created in `main` and passed explicitly or shared via `Shared<T>`.

## The program entry

A program begins in `main`, which takes no parameters, may be `async`, and may return `void` or `Result<void, E>`. Returning `Err` from `main` prints the error to standard error and exits with status 1:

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

Files without `main` can be type-checked with `jolt check` or compiled as libraries (`--emit obj|bc|shared|static`).

### Console output

`console` is available in application code without an import (dependencies require the `io` permission). `console.log` prints its arguments separated by spaces to standard output using [Jolt's value format](objects.md#printing). Use template strings (`${...}`) for interpolation; format placeholders like `%d` or `%s` in the first of multiple arguments are rejected at compile time:

```ts
console.log("%d items", count);      // error: `%d` is written as it is
console.log(`${count} items`);
console.log("100%", count);
```

`console.error` writes to standard error. Leveled methods write to standard error prefixed with `[level]` filtered by the `JOLT_LOG` environment variable (`trace`, `debug`, `info`, `warn`, or `off`; default `info`):

| Call | Level | Written when `JOLT_LOG` is |
| --- | --- | --- |
| `console.warn` | `warn` | Anything except `off` |
| `console.info` | `info` | `trace`, `debug`, `info` (default) |
| `console.debug` | `debug` | `trace` or `debug` |
| `console.trace` | `trace` | `trace` |

Arguments are always evaluated regardless of `JOLT_LOG`, and `console.trace` logs at trace level without printing a stack trace.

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

- `args()` returns user arguments after the executable name as `string[]` (`args()[0]` is the first argument).
- `program()` returns the executable path.
- `env(name)` returns `string?` (`null` if unset).
- `exit(code)` terminates the process immediately without running cleanups (prefer returning from `main`).

## Tests

Tests live alongside source code in `*.test.jt` files and are excluded from normal builds:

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

`test(name, fn)` is valid at module top level in `*.test.jt` files and runs in declaration order. Both `toBe` and `toEqual` compare by value (`===`), and `expect(value)` borrows owned values without moving them (pass `.clone()` when asserting on a [view](types.md#a-part-of-an-array-is-a-view)).

Run `jolt test` to discover and execute `*.test.jt` files (skipping dot-directories, `target`, and `node_modules`). Useful flags include `--check-memory` (verify zero leaks and zero use-after-free bugs), `--filter <pat>`, `--fail-fast`, `--timing`, and `--bench`.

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

| Module | Contents |
| --- | --- |
| built in | `string`, `T[]`, `Map`, `Set`, `Math`, `console`, `Result`, `Promise`, `Shared`, `Weak`, `Channel`, `spawn`, `blocking`, `TaskGroup`, `isolate`, `StringPos`, `View` |
| `std/cli` | Command-line argument and flag parser |
| `std/collections` | `Deque<T>`, `PriorityQueue<T>`, `Pool<T>`, `Handle<T>` |
| `std/compress` | `gzip`, `gunzip`, `deflate`, `inflate`, `zlib` |
| `std/crypto` | `Sha256`, `Sha512`, `HmacSha256`, `AesGcm`, `Ed25519`, `Hex`, `Base64`, `randomBytes` |
| `std/fs` | Files, `File`, directories, `Symlink`, metadata |
| `std/http` | Async HTTP/1.1, HTTP/2, TLS, WebSockets, SSE (`fetch`, `serve`, `serveAsync`) |
| `std/io` | `Reader`, `Writer`, `Buffer`, `readLine`, `readAll`, `writeStdout`, `writeStderr`, `Utf8` |
| `std/json` | Typed `Json.parse<T>` and `Json.stringify` |
| `std/log` | Structured leveled logging |
| `std/math` | `BigInt`, `wrap`, `clamp`, `safe` arithmetic helpers |
| `std/mem` | `Pointer`, `Arena`, `Atomic`, `volatile`, `sizeOf`, `alignOf`, `alloc`, `realloc`, `free`, `asm` |
| `std/net` | Async TCP, UDP, and TLS listeners and streams |
| `std/os` | `args`, `program`, `env`, `setEnv`, `exit`, `os`, `arch`, `cpuCount` |
| `std/path` | Cross-platform path joining, normalization, and splitting |
| `std/process` | `Command`, child process spawning, `pid` |
| `std/random` | [`random`](types.md#numbers) |
| `std/regex` | Linear-time `RegExp` matching, capture groups, and replacement |
| `std/test` | `test`, `bench`, `expect` |
| `std/time` | Clocks, `DateTime`, `TimeZone`, `sleep`, `timeout`, `AbortController`, `AbortSignal` |

See the [Standard Library Reference](../std/README.md) for module details.

## Embedding files

Embed static assets directly into the compiled executable using `import ... with`:

```ts
import schema from "./schema.sql" with { type: "text" };
import logo from "./logo.png" with { type: "bytes" };
```

`type: "text"` produces a UTF-8 validated `string`; `type: "bytes"` produces a `Bytes` (`u8[]`). Embedded files must reside inside the importing package.

## One executable, any target

`jolt build` compiles a program into a single standalone native executable with no external runtime to install. Pass `--target <triple>` to cross-compile for another OS or CPU from the same host; see [Cross-Compilation](../tooling/cross-compilation.md).

## What a dependency is allowed to do

Memory safety prevents a dependency from corrupting memory, while compile-time capability permissions prevent it from unexpectedly reading files, opening sockets, or running `unsafe` code.

By default, a dependency can perform pure computation only. The root application grants capabilities explicitly in `jolt.json`:

| Permission | Allows |
| --- | --- |
| `fs` | `std/fs` |
| `net` | `std/net`, `std/http` |
| `os` | `std/os`, `std/process` |
| `io` | `console`, `std/io` standard streams |
| `unsafe` | `unsafe` code and `std/mem` |

```json
"dependencies": {
  "http": { "git": "...", "version": "1.2.0", "allow": ["net"] },
  "yaml": { "git": "...", "version": "0.4.0" }
}
```

### Permission propagation rules

- **No privilege escalation.** Transitive dependencies receive the intersection of permissions granted along every path from the root manifest.
- **`unsafe` implies all permissions** because unchecked C code can perform any system call.
- **Clocks and randomness** (`std/time`, `std/random`) require no permission.
- **Capability passing.** Permissions restrict imports, not values passed as arguments (a dependency given an open `File` can write to it without needing `fs`).
- **Application code.** The root application may use all safe `std/*` modules and opts into `unsafe` with `"unsafe": true` in `jolt.json`.

If a dependency adds an unauthorized import, compilation stops and reports it:

```
error: package `yaml` 0.5.0 imports `std/net`, which it is not allowed to use
  add "allow": ["net"] to its entry in jolt.json if you trust it with the network
```

## Publishing a library

A library is a standard package containing `jolt.json` and `.jt` source files; no separate header or declaration files are needed.

Because parameter ownership modes are inferred from function bodies, public library functions can write `mut`, `own`, or `ref` explicitly to lock their API contract so body edits cannot silently change caller requirements:

```ts
export function archive(own user: User): void { ... }
export function find(inv: Inventory, sku: string): ref Item? { ... }
```

## Conditional compilation

Use `@target(...)` on top-level declarations, `import` statements, and `export { ... }` lists to include platform-specific code, C bindings, or modules only for matching operating systems or CPUs:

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

### Supported target names

| Dimension | Valid string literals (prefix with `!` to negate) |
| --- | --- |
| Operating system | `"linux"`, `"macos"`, `"windows"`, `"android"`, `"ios"`, `"unix"` (any non-Windows OS) |
| CPU architecture | `"x86_64"`, `"aarch64"` |

### Matching and compilation rules

Within one `@target(...)` attribute, positive OS names are ORed, positive CPU names are ORed, negated names are ANDed, and the OS and CPU conditions are ANDed together. For example, `@target("macos", "ios", "aarch64")` matches macOS or iOS on 64-bit ARM, and `@target("!windows")` matches every non-Windows target. Multiple `@target(...)` attributes on the same declaration are ANDed.

All branches are parsed, validated for invalid target names, and formatted by `jolt fmt` on every host. Inactive declarations and imports are dropped before module loading and type checking, so platform-specific files and `@extern("C")` bindings only need to exist for their target. Use `jolt check --target <triple>` and `jolt build --target <triple>` to verify or compile another target from any machine.
