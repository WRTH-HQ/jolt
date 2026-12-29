# The `jolt` CLI and Package Manager

Jolt ships as a single executable, `jolt`, that handles building, running, testing, formatting, package management, cross-compilation, and editor integration via LSP. You do not need a separate build tool, bundler, or test runner.

## Everyday commands

To run a single file or the entry file of the current project, use `jolt run`:

```bash
jolt run src/main.jt arg1 arg2
jolt run
```

Any arguments after the `.jt` file are forwarded to the program and readable via `Os.args()` from `std/os`. Passing `--no-cache` forces a fresh compilation instead of reusing cached objects in `.jolt/cache/`.

To compile a standalone binary without running it, use `jolt build`:

```bash
jolt build src/main.jt -o app
jolt build --release src/main.jt -o app
```

Debug builds emit DWARF debug information and skip heavy LLVM optimization passes for fast edit-compile cycles. Release builds (`--release`) enable LLVM `-O3`, whole-program LTO, dead-code elimination, and core runtime bitcode inlining (`libjolt_core.bc`). By default, binaries target a portable baseline CPU so they run across machines of the same architecture; pass `--cpu native` (or a specific LLVM CPU name such as `--cpu x86-64-v3`) to opt into host or microarchitecture-specific instructions. For large projects, `--jobs <n>` splits LLVM code generation across `<n>` parallel codegen units. Pass `--static` on Linux to produce a statically linked executable (enabled automatically for `linux-*-musl` targets).

To catch memory errors and unsafe bugs during development or CI, pass `--sanitize=address` or `--sanitize=undefined` to `jolt build`, `jolt run`, or `jolt test`:

```bash
jolt run --sanitize=address src/main.jt
jolt test --sanitize=undefined
```

`--sanitize=address` instruments code with LLVM AddressSanitizer (`-fsanitize=address`) to detect out-of-bounds reads/writes and use-after-free in `unsafe` code and C FFI. `--sanitize=undefined` enables strict runtime traps for null pointer dereferences, misaligned pointer accesses, and disables bounds/overflow elision.

For hot workloads, use two-step Profile-Guided Optimization (PGO) with `--pgo-gen` and `--pgo-use`:

```bash
jolt build --release --pgo-gen src/main.jt -o app-gen
LLVM_PROFILE_FILE=app.profraw ./app-gen
llvm-profdata merge -output=app.profdata app.profraw
jolt build --release --pgo-use app.profdata src/main.jt -o app
```

During development, `jolt check` runs the lexer, parser, name resolver, type checker, ownership checker, and dependency permission checks without generating code or invoking the linker:

```bash
jolt check
jolt check src/parser.jt src/lexer.jt
```

Pass `--json` to `jolt check`, `jolt build`, or `jolt lint` to emit machine-readable JSON diagnostics (file, line, column, severity, code, message, notes, and fix suggestions) for CI pipelines, editors, and coding agents.

Diagnostic color output defaults to `--color auto` (colored on interactive terminals, plain when piped or when `NO_COLOR` is set, and forced when `CLICOLOR_FORCE` or `FORCE_COLOR` is set). Pass `--color always` or `--color never` before any subcommand to override it.

## Manifest (`jolt.json`) and lockfile (`jolt.lock`)

A Jolt project starts with a `jolt.json` file at its root, created by `jolt init [<name>]`:

```json
{
  "name": "my-service",
  "version": "0.1.0",
  "entry": "src/main.jt",
  "runtime": "default",
  "unsafe": false,
  "dependencies": {
    "router": {
      "git": "https://github.com/example/jolt-router.git",
      "tag": "v1.0.0",
      "allow": ["net"]
    },
    "utils": {
      "path": "../utils"
    }
  }
}
```

The `entry` field tells `jolt run` and `jolt build` which file contains `main`. Setting `runtime` to `"none"` switches the project to freestanding mode, which omits `libjolt_core` and statically rejects features that require the runtime allocator or task scheduler. Setting `unsafe` to `true` opts the package into `unsafe` blocks and C FFI; by default `unsafe` is `false` and the compiler rejects `unsafe` code in that package. You can also supply an optional `link` array of extra flags passed directly to the C linker (for example, `["-lz"]`).

Manage dependencies with `jolt add`, `jolt remove`, and `jolt install`:

```bash
jolt add ../utils
jolt add https://github.com/example/jolt-router.git
jolt add router https://github.com/example/jolt-router.git --tag v1.2.0 --allow net
jolt remove router
```

When you pass a bare local path or Git URL without an explicit package name, Jolt infers the name from the directory or repository name. `jolt install` resolves direct and transitive dependencies across the project (or all workspace members) and writes a deterministic, sorted `jolt.lock` file recording exact commit hashes and paths. In CI environments, run `jolt install --frozen` to guarantee that `jolt.lock` matches `jolt.json` with no unexpected updates. Run `jolt update [<name>]` to pull the latest commits for git dependencies and rewrite `jolt.lock`, `jolt tree` to inspect the resolved dependency graph and granted permissions, and `jolt audit` to audit dependency capabilities and lockfile pinning.

## Multi-package workspaces

A root `jolt.json` can declare `"workspaces": ["packages/*"]` (supporting trailing `/*` globs or explicit member paths). Workspace members can reference sibling packages with `"shared": { "workspace": true }` under `"dependencies"`. From the workspace root:

- `jolt install`, `jolt update`, and `jolt tree` operate across all workspace members, hoisting git dependencies into the root `.jolt/packages/`.
- `jolt check` checks every member automatically when run with no file arguments.
- Pass `-p <name>` (or `--package <name>`) to `jolt build`, `jolt check`, or `jolt test` to target a single workspace member.

## Dependency permissions and auditing

Application code has access to the entire standard library, but third-party packages are sandboxed at compile time. Unless your `jolt.json` explicitly lists capabilities under a dependency's `"allow"` array (or you pass `--allow` to `jolt add`), the compiler refuses to compile any dependency that imports restricted APIs:

- `fs` grants access to `std/fs`.
- `net` grants access to `std/net` and `std/http`.
- `os` grants access to `std/os` and `std/process`.
- `io` grants access to `std/io`, `std/log`, and `console`.
- `unsafe` allows the dependency to use `unsafe` blocks, `std/mem`, and `@extern("C")` declarations.

Because permissions are checked during compilation, a dependency cannot quietly read files or open network sockets at runtime unless your manifest explicitly authorized it.

Run `jolt audit` to inspect every transitive dependency's source, lockfile status, and granted capabilities, or enforce a CI policy with `--deny` and `--json`:

```bash
jolt audit
jolt audit --deny unsafe --deny net
jolt audit --json
```

`jolt audit` exits non-zero if any dependency is missing from `jolt.lock` or is granted a capability blocked by `--deny`.

## Testing, benchmarking, docs, linting, and editor support

`jolt test` discovers every `*.test.jt` file under the current directory (or the paths / `-p <pkg>` you pass), compiles each test file, and reports pass/fail/skip results. Test files import `test`, `testAsync`, `describe`, `skip`, `bench`, `expect`, `Assert`, `Suite`, and `Test` from [`std/test`](../std/test.md) and do not define `main`. Pass `-k <pattern>` (`--filter`) to run matching tests, `--doc` to compile and execute fenced code blocks inside `///` doc comments (supporting `no_run`, `ignore`, and `compile_fail` fence tags), `--list` to list discovered tests, `--failed` to re-run only previously failed files, `--slowest <n>` to report slowest files, `--coverage` to print per-file function and branch coverage, `--deterministic` with optional `--seed <n>` to run async tests under a reproducible single-worker seeded scheduler, `--sanitize=address|undefined` to run tests under a sanitizer, `--fail-fast` (`-x`) to stop on the first failure, `--check-memory` to enable Jolt's leak and use-after-free detector, `--timing` to show per-test durations, or `--release` to compile optimized test binaries.

`jolt bench` discovers `*.bench.jt` files (or `*.test.jt` files containing `bench(...)`), builds them in `--release` mode, and prints `ns/op` and `ops/s`. Save a baseline with `--save baseline.json` and measure regressions or speedups against it with `--compare baseline.json`.

`jolt doc` parses `///` and `/** ... */` doc comments across exported declarations and generates searchable HTML (`--format html`, default) or Markdown (`--format md`) API documentation into `docs-api/` (or `-o <dir>`).

`jolt lint` reports compiler warnings including unused imports, unused variables, dead functions, empty `catch` blocks, unnecessary `.clone()`, `@deprecated` usage, identical-operand comparisons (`self-comparison`), redundant boolean comparisons (`redundant-boolean`, e.g. `x === true`), and empty `if`/`else` branches (`empty-branch`). Pass `--dead` for dead-code checks only, `--deny-warnings` to fail CI on warnings, or `--json` for machine-readable output. Run `jolt fix` (`--dry-run` to preview) to apply automatic fix suggestions (including simplifying redundant booleans and removing unused imports).

`jolt watch <check|test|run> [args...]` polls `.jt` and `jolt.json` files and re-runs the command automatically whenever a file changes (pass `--once` to execute a single pass). Combined with per-CGU incremental `.o` caching (`.jolt/cache/cgu/`) and comment/whitespace-invariant check caching (`.jolt/cache/check/`), single-function edits only re-optimize the affected codegen unit.

`jolt fmt <file>...` rewrites Jolt source files in the language's single canonical layout. Pass `--check` in CI to exit with a non-zero status if any file is not formatted:

```bash
jolt fmt src/main.jt
jolt fmt --check src/main.jt
```

`jolt lsp` starts the built-in JSON-RPC Language Server over standard input and output. Open editor buffers are resolved via in-memory module overlays with a hot stdlib source cache and export-signature fingerprinting, so body-only edits skip re-analyzing dependents while unsaved API changes propagate diagnostics across open tabs immediately. The VS Code extension in [`editors/vscode`](../../editors/vscode) connects to `jolt lsp` automatically and provides syntax highlighting, semantic tokens, live error/lint/`@deprecated` diagnostics, hover types with `///` documentation, inlay type hints, signature help, go-to-definition, find references, prepare-rename and workspace rename, document and workspace symbols, quick-fix and stdlib auto-import code actions, completions, format-on-save, and one-click DWARF debugging with LLDB/GDB pretty-printers ([`tools/debug/jolt_lldb.py`](../../tools/debug/jolt_lldb.py) and [`tools/debug/jolt_gdb.py`](../../tools/debug/jolt_gdb.py)).

## Deprecating APIs (`@deprecated`)

Mark superseded functions, classes, interfaces, enums, type aliases, constants, or methods with `@deprecated` or `@deprecated("reason")`:

```ts
@deprecated("use parseConfigV2 instead")
export function parseConfig(raw: string): string {
  return raw;
}
```

Any call, reference, or import of a `@deprecated` declaration emits a compiler warning in `jolt check`, `jolt lint`, and `jolt lsp` (with strikethrough styling in editors). Run `jolt lint --deny-warnings` in CI to catch remaining uses of deprecated APIs before removing them.

## Complete command summary

| Command | Purpose |
| --- | --- |
| `jolt init [<name>]` | Scaffold a new `jolt.json` project |
| `jolt add [<name>] (<pkg>[@<range>] \| <url> \| <path> \| --path <dir> \| --git <url>) [--registry <url>] [--tag <ref>] [--allow <perms>]` | Add and install a registry, git, or path dependency |
| `jolt remove <name>` | Remove a dependency and update `jolt.lock` |
| `jolt install [--frozen]` | Install direct and transitive dependencies and sync `jolt.lock` |
| `jolt update [<name>]` | Refresh git and registry dependencies and rewrite `jolt.lock` |
| `jolt publish [--registry <url>] [--dry-run]` | Pack and publish the current package to a `file://` or `http(s)://` registry |
| `jolt tree` | Display the resolved dependency tree and permissions |
| `jolt audit [--json] [--deny <perm>]` | Audit dependency capabilities and lockfile pinning |
| `jolt run [--runtime none] [--sanitize address\|undefined] [--no-cache] [<file>] [arg]...` | Build and execute a program |
| `jolt build [--release] [--static] [--pgo-gen \| --pgo-use <profdata>] [--sanitize address\|undefined] [--runtime none] [--target <triple>] [--cpu <name>] [--emit obj\|bc\|shared\|static] [--jobs <n>] [--no-cache] [--json] [-p <pkg>] [<file>] [-o <output>]` | Build an executable, library, object, or bitcode file |
| `jolt test [-p <pkg>] [-k <pat>] [--doc] [--list] [--failed] [--slowest <n>] [--coverage] [--deterministic] [--seed <n>] [--sanitize address\|undefined] [--fail-fast] [--check-memory] [--release] [--timing] [path]...` | Run `*.test.jt` test suites, `///` doc-tests, and collect coverage |
| `jolt bench [-p <pkg>] [-k <pat>] [--save <file>] [--compare <file>] [path]...` | Run release benchmarks and compare against saved baselines |
| `jolt check [--runtime none] [--target <triple>] [--no-cache] [--json] [-p <pkg>] [<file>...]` | Type-check and ownership-check without linking (cached in `.jolt/cache/check/`) |
| `jolt lint [--dead] [--deny-warnings] [--json] [-p <pkg>] [<file>...]` | Report warnings, dead code, suspicious patterns, and `@deprecated` usage |
| `jolt fix [--dry-run] [-p <pkg>] [<file>...]` | Apply automatic compiler fix suggestions |
| `jolt doc [-o <dir>] [--format html\|md] [path]...` | Generate API documentation from `///` comments |
| `jolt watch [--once] <check\|test\|run> [args...]` | Re-run on `.jt` or `jolt.json` changes |
| `jolt fmt [--check] <file>...` | Format source files or verify formatting |
| `jolt lsp` | Start the Language Server on stdio |
| `jolt upgrade [--version <tag>] [--force] [--dry-run]` | Upgrade Jolt to the latest (or specified) release |
| `jolt --version` | Print the compiler version |
