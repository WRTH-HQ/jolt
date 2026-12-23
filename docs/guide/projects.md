# Projects, modules and tools

One tool, `jolt`, builds, runs, tests and formats. There is no separate
bundler, test runner, linter configuration or type-check step to set up.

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

`jolt.json` is the only configuration file.

- **`edition`** names the version of the language the package is written
  in. A later edition can change the language without breaking packages
  written for an earlier one, and the two can be used together. This is
  taken from Rust.
- **`allow`** is explained under "What a dependency is allowed to do".
- **`"runtime": "none"`** is described in
  [low-level programming](low-level.md).

## Commands

| Command            | Does                                                    |
| ------------------ | ------------------------------------------------------- |
| `jolt new <name>`  | Create a project                                        |
| `jolt run`         | Build and run                                           |
| `jolt build`       | Build one native executable (`--release` to optimize, `--target linux-arm64` to build for another system) |
| `jolt check`       | Type-check and ownership-check without building         |
| `jolt test`        | Run every `*.test.jt` file                            |
| `jolt fmt`         | Format the code; there are no style options             |
| `jolt add <pkg>`   | Add a dependency                                        |

`jolt run` ends with the exit code of the program. A program that the
system stopped, as it does after a memory fault, has no exit code: `jolt
run` says so with the number of the signal, and ends with 128 plus that
number.

Code may nest a few thousand levels deep: blocks inside blocks, brackets
inside brackets, and the operators of one long chain, which nest as well.
Past that, every command reports `nested-too-deep` at the place where the
code goes deeper, and none of them reads further.

## Formatting

`jolt fmt` rewrites a file in one layout. There is nothing to configure, so
all Jolt code looks the same.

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

- **Lines.** Two spaces for each level, and at most 80 columns where the
  code can be broken.
- **Statements** end with `;`.
- **Lists** (arguments, parameters, array elements, fields) stay on one line
  when they fit. A list that does not fit gets one item per line, with a
  comma after the last. An object whose first field starts on a new line
  stays one field per line.
- **Members** of classes, interfaces and enums are always one per line.
- **Blank lines** between statements and members are kept, at most one at a
  time.
- **Strings, numbers and template strings** are written as they were.
- **Brackets** that change nothing are removed. They are kept, or added,
  where a reader could take the line two ways: `(a - b) as usize`,
  `(a && b) || c`, `(-a) ** b`.
- **Comments are never lost.** A comment on a line of its own stays above
  what it was above, and a comment at the end of a line stays at the end of
  that line. A comment in the middle of an expression has no place in the
  layout: the file is left as it is and the comment is reported.
- **The program never changes.** The formatter reads its own output and
  compares it with what it was given. A file with syntax errors is not
  formatted. Formatting a formatted file changes nothing. The brackets the
  layout adds are levels of nesting too, so a file close to the deepest
  nesting the compiler reads can be over it once laid out: it is left as
  it is and reported.

`jolt fmt --check` changes no file. It lists the files that `jolt fmt` would
change, and fails when there is one.

## Modules

Modules are ES modules.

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

- **Relative paths** import from the same package, **`std/...`** from the
  standard library, and **a bare name** from a dependency.
- **A relative path names a file beside the one the import is in.**
  `"./config"` is `config.jt` in the same folder, `"./lib/text"` is
  `text.jt` in the folder `lib`, and `"../config"` is one folder up.
  `.jt` may be written and need not be. A path to a file that is not
  there is the compile error `unknown-module`.
- **A name is imported only where its file exports it.** A declaration
  without `export` belongs to its file alone, so two files can each
  have a `helper` of their own. Importing one is `unknown-name`. A name
  is imported under another with `as`: `import { parse as parsePort }`.
- **A program is the file it is built from and the files that one
  imports from**, each read once however many files import from it. It
  starts in the `main` of the file it is built from; a `main` in another
  file is a function like any other. What is wrong in a file is reported
  in that file, with its own path and line.
- **Named exports only.** There is no `export default`. The one default
  import is for an embedded file, described below. An `export` is written
  at the top of a module: on a declaration inside a function it is a
  compile error.
- **No import cycles.** Two modules cannot import each other, whether
  one names the other or a chain of files leads back: the compile error
  `import-cycle`, at the import that closes the circle.
- **Nothing runs on import.** A module's top level holds only declarations:
  `function`, `class`, `type`, `interface`, `enum`, and `const` with a value
  known at compile time. There is no module-level `let`. In a test file a
  top-level `test(...)` call is a declaration too: it names a test and runs
  nothing until `jolt test` asks.
- **Constants can be computed.** A module-level `const` may call functions,
  as long as they do no input or output. The compiler runs them during the
  build and stores the result in the executable. This is taken from Zig.
- **A constant that cannot be worked out is a compile error.** Where the
  program would stop, as for a number that does not fit its type, the error
  names the place it would stop at. Code that is still running after ten
  million steps is taken not to end.

```ts
function buildCrcTable(): u32[256] { ... }

const CRC_TABLE = buildCrcTable();
```

A module-level `const` is read-only all the way down. `CRC_TABLE[0] = 1` and
`CONFIG.tags.push("x")` are compile errors, because every task can see the
value at once. A local `const` only stops reassignment, as in TypeScript.
A `Shared`, a `Channel` or anything else that needs the running program
cannot be made at compile time, so it cannot be a module-level `const`.
`static` fields of classes follow the same rules.

Together these rules mean a program has no hidden global state and no
start-up order to get wrong. State is created in `main` and passed to what
needs it, or wrapped in a `Shared<T>` and handed out.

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

A program starts in `main`. A file with no `main` can be checked, and
cannot be built into a program.

`main` takes no parameters. It may be `async`, and may return `void` or a
`Result`. An `Err` from `main` prints the error and exits with a failure
code.

`console` is how a program prints and logs, and it is there with no
import. `console.log` writes its arguments on one line of the program's
output, with a space between them, each as [its value is
written](objects.md#printing). Each argument is written as it is: a `%d`
in a string is written as those two characters, and no other argument
takes its place. A value goes into text with `${}`.

A `%s`, `%d`, `%i`, `%f`, `%j`, `%o`, `%O` or `%c` in the first argument
is where a JavaScript program would have the next argument put, and a
`%%` there is written by one as a single `%`. So where the first of
several arguments is text written in the call and holds one of them, the
call is rejected. The text may be joined in the
call from written pieces, with `+` or `${}`, or chosen from them with `? :`:

```ts
console.log("%d items", count);    // error: `%d` is written as it is
console.log("%" + "d items", count); // error: the same text, joined
console.log(`${count} items`);
console.log("100%", count);
```

`console.error` writes the same line to the program's error output. The
other four are log lines, each with a level:

| Call | Level | Written |
| ---- | ----- | ------- |
| `console.warn` | `warn` | Unless `JOLT_LOG` is `off` |
| `console.info` | `info` | Unless `JOLT_LOG` is `warn` or `off` |
| `console.debug` | `debug` | Only when `JOLT_LOG` is `debug` or `trace` |
| `console.trace` | `trace` | Only when `JOLT_LOG` is `trace` |

- **A log line goes to the error output, with its level in front**:
  `console.warn("disk is", 91, "% full")` writes `[warn] disk is 91 %
  full`. The program's output stays what the program printed.
- **`JOLT_LOG` says how much is logged.** It is a variable of the
  environment the program is started in: `trace`, `debug`, `info`, `warn`
  or `off`, each writing its own level and the ones above it in the
  table. With no `JOLT_LOG`, or one that is none of those, the level is
  `info`: `debug` and `trace` are off unless `JOLT_LOG` turns them on.
- **The arguments of a log line are worked out whether it is written or
  not.** A call in an argument runs either way, so a program does the same
  with logging on and off.
- **`console.trace` is the lowest level, and writes no stack trace.**
- All of them take what `console.log` takes, under the same rules.

`console` is available in the application's own code without an import. A
dependency needs a permission to use it. See
[what a dependency is allowed to do](#what-a-dependency-is-allowed-to-do).

What the system gives a program, and the way out of it, come from
`std/os`. A program has no `process`: nothing it did not import reaches
the system for it.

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

- `args()` gives what was written after the program's name when it was
  started, as an array of strings, and nothing else: the first argument is
  `args()[0]`. Each call makes the array, so a program calls it once and
  keeps what it gives.
- `program()` gives the path the program was started by.
- `env(name)` gives the value of a variable of the environment, a
  `string?`: `null` where no variable has that name.
- `exit(code)` ends the program at once with the number `code` as its
  exit code, and runs no cleanup. Nothing written after it runs, so a function that ends with it
  needs no `return`. Returning from `main` cleans up everything, so prefer
  that.
- `process` is no name: `process.argv`, `process.env`, `process.exit` and
  any other use of it are the compile error `unknown-name`, whose help
  names `std/os`.

## Tests

Tests live next to the code in `*.test.jt` files and are never part of a
normal build.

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

- **A test is a call of `test` at the top of a test file**, with the name
  of the test and the function that is the test. The tests of a file run
  in the order they are written. In any other file such a call is a
  compile error, like every statement at the top of a module.
- **`expect(value)` holds a value against what it should be.**
  `toBe(expected)` and `toEqual(expected)` both pass when the two are
  equal as `===` says, which compares what objects hold.
- **`expect(value)` borrows the value.** What it gives is an
  `Expectation<T>`, and that is the value where it is kept: nothing is
  copied, and the test still has the value afterwards. While the
  `Expectation` is in use the value is borrowed, so changing or moving
  it is `borrowed-while-changed` or `moved-while-borrowed`, also in the
  argument of the check: `expect(user).toEqual(renamed(user))` is an
  error where `renamed` changes `user`. An `Expectation` is used where
  it is made, or under a `const`, or passed to a function. It cannot be
  kept: storing it or returning it past the value is
  `moved-out-of-borrow`. Where the value holds no object, as a number, a
  string and a `boolean` do, it is copied for nothing and the
  `Expectation` is a value of its own. A view is no value to pass:
  [`expect(numbers.slice(1))` is a compile
  error](types.md#a-part-of-an-array-is-a-view), and `.clone()` gives
  the array to pass.
- **A test fails when one of its checks does**, and goes on to its end.
  Each failed check writes what was expected and what was there.
- **`jolt test` runs the test files it is given**, and the ones under a
  folder it is given, or under the current folder when it is given
  nothing. Folders whose name starts with a dot, `target` and
  `node_modules` are left out. Its exit code is 0 when every test of
  every file passed.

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

| Module            | Contains                                                           |
| ----------------- | ------------------------------------------------------------------ |
| built in          | `string`, arrays, `Map`, `Set`, `Math`, `console`, `Result`, `Promise`, `Box`, `Shared`, `Weak`, `Channel`, `spawn`, `TaskGroup`, `isolate`, `StringPos`, `View` |
| `std/collections` | `Deque<T>`, `PriorityQueue<T>`, `Pool<T>`, `Handle`                |
| `std/crypto`      | `Sha256`, `Sha512`, `AesGcm`, `Ed25519`, `Hex`, `Base64`, `randomBytes` |
| `std/fs`          | Files and directories                                              |
| `std/http`        | Async HTTP/1.1 `fetch`, `serve`, `Request`, `Response`             |
| `std/io`          | `readLine`, `readAll`, `writeStdout`, `writeStderr`, `Utf8`        |
| `std/json`        | Parse into and print from typed values                             |
| `std/math`        | `wrap`, `clamp`, `safe` arithmetic helpers                         |
| `std/mem`         | `Pointer`, `Arena`, `Atomic`, `volatile`, allocators, `asm` (`unsafe` packages only) |
| `std/net`         | Non-blocking async TCP listeners and streams                       |
| `std/os`          | Arguments, environment, exit                                       |
| `std/path`        | Path manipulation helpers                                          |
| `std/process`     | Child process spawning and capture                                 |
| `std/random`      | [`random`](types.md#numbers)                                       |
| `std/regex`       | Linear-time `RegExp` matching, capture groups, and replacement     |
| `std/test`        | `test`, `expect`                                                   |
| `std/time`        | Clocks, `sleep`, `timeout`, `AbortController`, `AbortSignal`       |

`std/fs` reads and writes a file whole, as text, and waits for the system
while it does: its functions are called with no `await`. `std/net` and
`std/http` are non-blocking and async: `TcpListener.bind`, `accept`,
`TcpStream.connect`, `read`, `write`, `readBytes`, `writeBytes`, `fetch`,
and `serve` return promises and are called with `await`. Of `std/time`,
`sleep`, `timeout`, `TimeoutError`, `nowMs`, `monotonicMs`,
`AbortController`, and `AbortSignal` are built.

```ts
import { readText, writeText, exists, IoError } from "std/fs";

function copy(from: string, to: string): Result<void, IoError> {
  const text = try readText(from);
  try writeText(to, text);
  return Ok();
}
```

- `readText(path)` gives the text of the file, a `Result<string, IoError>`.
  A file that holds something other than text is an error.
- `writeText(path, text)` makes the file hold `text` and nothing else, and
  gives a `Result<void, IoError>`.
- `exists(path)` says whether there is a file or a folder at `path`.
- An `IoError` has the `path` that was asked for, a `kind`, and the
  `message` the system gave. The `kind` is what a program decides by, and
  the `message` is for a person to read:

  | `kind` | The failure |
  | ------ | ----------- |
  | `"not-found"` | Nothing is at the path, or a folder on the way to it is not there |
  | `"denied"` | The system does not let the program read or write there |
  | `"not-text"` | The file was read, and what it holds is not text |
  | `"other"` | Anything else, such as a path that names a folder |

- **The names say what the functions do**, which is not what the
  functions of the same job do in Node: they wait, and they deal in text.
  `readFile` and `writeFile` are no part of `std/fs`, and importing one is
  the compile error `unknown-name`, whose help names the function to
  import.

Method names follow JavaScript where a JavaScript equivalent exists: `push`,
`map`, `filter`, `includes`, `startsWith`, `padStart`, `Map.get`, `Set.has`.

## Embedding files

A file can be built into the executable with an import, using TypeScript's
import-attribute syntax. Go does the same with `go:embed`.

```ts
import schema from "./schema.sql" with { type: "text" };
import logo from "./logo.png" with { type: "bytes" };
```

The program then ships as one file with nothing to install beside it.

## One executable, any target

`jolt build` produces a single self-contained executable with no runtime to
install, as Go does. `--target` builds for a different operating system or
CPU from the same machine. LLVM, which the compiler is built on, can
produce code for every supported system from one install, and the `jolt`
tool ships with it.

## What a dependency is allowed to do

Memory safety stops a dependency from corrupting your program. It does not
stop a YAML parser from opening a network connection. Jolt closes that gap
with permissions, an idea taken from Deno and applied at compile time.

A dependency can compute, and nothing else, unless the application grants
more:

| Permission | Allows                                                    |
| ---------- | --------------------------------------------------------- |
| `fs`       | `std/fs`                                                  |
| `net`      | `std/net`                                                 |
| `os`       | `std/os`                                                  |
| `io`       | `console`, and reading standard input                     |
| `unsafe`   | `unsafe` code and `std/mem`                               |

```json
"dependencies": {
  "http": { "git": "...", "version": "1.2.0", "allow": ["net"] },
  "yaml": { "git": "...", "version": "0.4.0" }
}
```

Here `yaml` cannot touch files, the network, the environment, the terminal
or raw memory.

**A package cannot pass on more than it was given.** Everything `yaml`
depends on is limited to what `yaml` itself was granted, however those
packages are declared further down. So the application's `jolt.json` is the
one place that decides what each part of the program may reach.

- A package reached through two dependencies must be allowed by both.
- `unsafe` includes every other permission, because C code can do anything.
- An embedded file must be inside the package that imports it.
- Clocks and random numbers (`std/time`, `std/random`) need no permission.

If a later version starts importing `std/net`, the build fails and says so:

```
error: package `yaml` 0.5.0 imports `std/net`, which it is not allowed to use
  add "allow": ["net"] to its entry in jolt.json if you trust it with the network
```

This works because a package has no other way to reach the outside world:
nothing runs on import, module-level values are read-only so there is no
shared state to reach through, `console` is gated like any import, and without the `unsafe` permission it cannot call C.

The application's own code may use everything except `unsafe`, which it
turns on for itself with `"unsafe": true` in `jolt.json`. A program with no
such line, and no dependency granted `unsafe`, contains no unchecked code
outside the standard library.

A value the application hands to a dependency is still usable by it: a
package given an open `File` can write to it without the `fs` permission.
Permissions limit what a package can reach on its own, not what it is given.

## Publishing a library

A library is an ordinary package. There is no separate declaration file to
write or generate: the compiler reads the library's source, as Rust and Go
do.

Jolt works out from a function's body whether it reads, changes or keeps
each argument. If a library author edits a body so that this changes, code
that calls it may stop compiling, with an explanation. One change is silent:
a function that starts keeping an argument its caller never used again still
compiles, and now cleans the value up itself.

An author who wants to promise a signature writes it out, and the compiler
then holds the body to it:

```ts
export function archive(own user: User): void { ... }
export function find(inv: Inventory, sku: string): ref Item? { ... }
```

This is optional. It is good practice for the handful of functions that are
a library's public face.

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

## Open questions

- **A default public registry.** The CLI supports `file://` and `http(s)://`
  registries (`--registry`, `registry` in `jolt.json`, or `JOLT_REGISTRY`) with
  semver ranges, SHA-256 verification, and `jolt publish`, while a default
  hosted public registry is not yet operated.
- **Lazy globals.** Whether a module may declare a value that is created on
  first use.
