# Projects, modules and tools

Status: design sketch. Nothing here is implemented yet.

One tool, `jolt`, builds, runs, tests and formats. There is no separate
bundler, test runner, linter configuration or type-check step to set up.

## A project

```
my-app/
  jolt.json
  src/
    main.jolt
    config.jolt
    config.test.jolt
```

```json
{
  "name": "my-app",
  "version": "0.1.0",
  "entry": "src/main.jolt",
  "dependencies": {
    "http": { "git": "https://example.com/acme/http.git", "version": "1.2.0" }
  }
}
```

`jolt.json` is the only configuration file. Two optional fields change what
the package is allowed to do, and both are described in
[low-level programming](low-level.md): `"unsafe": true` and
`"runtime": "none"`.

## Commands

| Command            | Does                                                    |
| ------------------ | ------------------------------------------------------- |
| `jolt new <name>`  | Create a project                                        |
| `jolt run`         | Build and run                                           |
| `jolt build`       | Build a native executable (`--release` to optimize)     |
| `jolt check`       | Type-check and ownership-check without building         |
| `jolt test`        | Run every `*.test.jolt` file                            |
| `jolt fmt`         | Format the code; there are no style options             |
| `jolt add <pkg>`   | Add a dependency                                        |
| `jolt api`         | Show or accept changes to a library's public API        |

## Modules

Modules are ES modules.

```ts
// config.jolt
export type Config = { port: u16; root: string };

export function parsePort(text: string): Result<u16, ParseError> { ... }
```

```ts
// main.jolt
import { Config, parsePort } from "./config";
import { readFile, IoError } from "std/fs";
import { Server } from "http";
```

- **Relative paths** import from the same package, **`std/...`** from the
  standard library, and **a bare name** from a dependency.
- **Named exports only.** There is no `export default`.
- **No import cycles.** Two modules cannot import each other.
- **Nothing runs on import.** A module's top level holds only declarations:
  `function`, `class`, `type`, `interface`, `enum`, and `const` with a value
  known at compile time. There is no module-level `let`.

The last rule means a program has no hidden global state and no start-up
order to get wrong. State is created in `main` and passed to what needs it,
or wrapped in a `Shared<T>` and handed out.

## The program entry

```ts
import { readFile, IoError } from "std/fs";

function main(): Result<void, IoError> {
  const path = process.argv.at(2) ?? "README.md";
  const text = try readFile(path);
  console.log(`${text.byteLength} bytes`);
  return Ok();
}
```

`main` may be `async`, and may return `void` or a `Result`. An `Err` from
`main` prints the error and exits with a failure code.

`console`, `process.argv`, `process.env` and `process.exit` are available
everywhere without an import, as in Node.

## Tests

Tests live next to the code in `*.test.jolt` files and are never part of a
normal build.

```ts
import { test, expect } from "std/test";
import { parsePort } from "./config";

test("accepts a valid port", () => {
  expect(parsePort("8080")).toEqual(Ok(8080));
});

test("rejects text", () => {
  expect(parsePort("abc").ok).toBe(false);
});

test("reads the default file", async () => {
  const text = await readFile("fixtures/a.txt") catch "";
  expect(text.byteLength).toBeGreaterThan(0);
});
```

## The standard library

| Module         | Contains                                                   |
| -------------- | ---------------------------------------------------------- |
| built in       | `string`, arrays, `Map`, `Set`, `Math`, `console`, `process`, `Result`, `Promise`, `Box` |
| `std/fs`       | Files and directories                                      |
| `std/net`      | TCP and UDP sockets                                        |
| `std/time`     | Clocks, durations, `sleep`, `timeout`                      |
| `std/sync`     | `Shared`, `Weak`, `Channel`, `spawn`                       |
| `std/os`       | Environment, signals, child processes                      |
| `std/json`     | Parse into and print from typed values                     |
| `std/test`     | `test`, `expect`                                           |
| `std/mem`      | `Ptr`, allocators (`unsafe` packages only)                 |

Method names follow JavaScript where a JavaScript equivalent exists: `push`,
`map`, `filter`, `includes`, `startsWith`, `padStart`, `Map.get`, `Set.has`.
HTTP, regular expressions, compression and cryptography are packages, not
part of the standard library.

## The public API file

Jolt works out from a function's body whether it reads, changes or keeps
each argument, and whether its result is a borrow. That keeps code clean, but
it means editing a body could change what callers are allowed to do.

For a library, the compiler writes every exported signature, in full, to a
generated file that is committed with the code:

```ts
// api.d.jolt (generated; do not edit)
export function parsePort(text: string): Result<u16, ParseError>;
export function archive(own user: User): void;
export function find(inv: Inventory, sku: string): ref Item?;
```

If a change to the code changes this file, the build fails and shows the
difference:

```
error: public API changed
  - export function archive(user: User): void;
  + export function archive(own user: User): void;
  `archive` now keeps its argument. Callers lose `user` after the call.
  run `jolt api --accept` if this is intended
```

Library authors therefore never write `mut`, `own` or `ref` on ordinary
functions, and never break their users by accident. Applications, which
nobody imports, do not need the file.

## Open questions

- **A package registry.** Dependencies are git URLs for now.
- **Lazy globals.** Whether a module may declare a value that is created on
  first use.
- **Conditional compilation** for different operating systems and CPUs.
