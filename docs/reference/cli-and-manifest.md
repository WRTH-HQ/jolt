# CLI & Manifest

This page documents every `jolt` CLI subcommand and flag, the `jolt.json` manifest schema, `jolt.lock`, capability permissions, cross-compilation targets, build caching, `jolt fmt`, `jolt lsp`, and environment variables.

## Global flags

```bash
jolt <command> [...options] [...args]
jolt <file.jt> [...args]
jolt -v
```

- `--color auto|always|never`: Controls ANSI diagnostic colors (accepted before or after the subcommand, stopping at `--` or a `run` program path). `auto` (default) enables color on interactive terminals, disables when piped or when `NO_COLOR` is set, and forces color when `CLICOLOR_FORCE` or `FORCE_COLOR` is set.
- `-h`, `--help`: Prints help and exits with status `0` (running bare `jolt` with no arguments prints the same help).
- `-v`, `-V`, `--version`, `jolt version`: Prints the compiler version and exits.
- `jolt <file.jt> [args...]`: Shorthand for `jolt run <file.jt> [args...]`, forwarding trailing arguments to `Os.args()`.

## CLI subcommands

### Project and package management

| Command | Flags & Arguments | Purpose |
| --- | --- | --- |
| `jolt init` | `[<name>]` | Creates a new `jolt.json` project scaffold |
| `jolt add` | `[<name>] (<pkg>[@<range>] \| <url> \| <path> \| --path <dir> \| --git <url>) [--registry <url>] [--tag <ref>] [--allow <perms>]` | Adds a registry, git, or local path dependency to `jolt.json` and installs it |
| `jolt remove` | `<name>` | Removes a dependency from `jolt.json` and updates `jolt.lock` |
| `jolt install` | `[--frozen]` | Resolves and installs direct and transitive dependencies across the project or workspace and syncs `jolt.lock` (`--frozen` fails if `jolt.lock` is out of sync) |
| `jolt update` | `[<name>]` | Updates git and registry dependencies and rewrites `jolt.lock` |
| `jolt publish` | `[--registry <url>] [--dry-run]` | Packs and publishes the current package to a `file://` or `http(s)://` registry |
| `jolt tree` | *(none)* | Prints the resolved dependency graph and granted capabilities |
| `jolt audit` | `[--json] [--deny <perm>]` | Audits dependency capabilities and lockfile pinning; exits non-zero if unpinned or a denied capability is granted |

### Building, running, and checking

| Command | Flags & Arguments | Purpose |
| --- | --- | --- |
| `jolt run` | `[--runtime none] [--sanitize address\|undefined] [--no-cache] [<file>] [arg]...` | Builds and executes the program; forwards trailing args to `Os.args()`; exits with program code or `128 + signal` |
| `jolt build` | `[--release] [--static] [--pgo-gen \| --pgo-use <profdata>] [--sanitize address\|undefined] [--runtime none] [--target <triple>] [--cpu <name>] [--emit obj\|bc\|shared\|static] [--jobs <n>] [--no-cache] [--json] [-p <pkg>] [<file>] [-o <output>]` | Compiles a native executable, object file (`obj`), LLVM bitcode (`bc`), shared library (`shared`), or static archive (`static`) |
| `jolt check` | `[--runtime none] [--target <triple>] [--no-cache] [--json] [-p <pkg>] [<file>...]` | Runs lexer, parser, name resolver, type checker, ownership checker, and permission checks without linking |
| `jolt lint` | `[--dead] [--deny-warnings] [--json] [--runtime none] [--target <triple>] [-p <pkg>] [<file>...]` | Reports compiler warnings, dead code (`--dead`), unused items, empty `catch`, unnecessary `.clone()`, `@deprecated`, `self-comparison`, `redundant-boolean`, and `empty-branch` |
| `jolt fix` | `[--dry-run] [--runtime none] [--target <triple>] [-p <pkg>] [<file>...]` | Applies automatic compiler fix suggestions |

#### Key `jolt build` flags

- `--release`: Enables LLVM `-O3`, whole-program LTO, dead-code elimination, and `libjolt_core.bc` bitcode inlining. Debug builds emit DWARF debug info and keep integer overflow traps enabled.
- `--static`: Produces a statically linked Linux binary (enabled automatically for `linux-*-musl`).
- `--cpu <name>`: Targets a specific LLVM CPU (such as `--cpu native` or `--cpu x86-64-v3`) instead of the portable baseline CPU.
- `--jobs <n>`: Splits LLVM code generation across `<n>` parallel codegen units (CGUs).
- `--sanitize address|undefined`: Instruments with AddressSanitizer (`address`) or strict null/alignment/bounds/overflow runtime traps (`undefined`).
- `--pgo-gen` / `--pgo-use <profdata>`: Two-step Profile-Guided Optimization using `llvm-profdata merge`.
- `--json`: Emits machine-readable JSON diagnostics (file, line, column, severity, code, message, notes, fixes).
- `-p <pkg>` (`--package <pkg>`): Targets a single workspace member.

### Testing, benchmarking, documentation, and tooling

| Command | Flags & Arguments | Purpose |
| --- | --- | --- |
| `jolt test` | `[-p <pkg>] [-k\|--filter <pat>] [--doc] [--list] [--failed] [--slowest <n>] [--coverage] [--sanitize address\|undefined] [--no-cache] [--fail-fast] [--check-memory] [--deterministic] [--seed <n>] [--bench] [--release] [--timing] [<path>...]` | Discovers and runs `*.test.jt` suites (and `///` doc-tests with `--doc`, supporting `no_run`, `ignore`, and `compile_fail` fence tags); defaults to the enclosing `jolt.json` project when no paths are given |
| `jolt bench` | `[-p <pkg>] [-k\|--filter <pat>] [--save <file>] [--compare <file>] [<path>...]` | Runs `*.bench.jt` or `bench(...)` benchmarks in `--release` mode; prints `ns/op` and `ops/s`; defaults to the enclosing `jolt.json` project |
| `jolt doc` | `[-o\|--out <dir>] [--format html\|md] [<path>...]` | Generates HTML (default) or Markdown API documentation from `///` and `/** ... */` comments into `docs-api/` or `<dir>`; defaults to the enclosing `jolt.json` project |
| `jolt watch` | `[--once] <check\|test\|run> [args...]` | Watches `.jt` and `jolt.json` files and re-runs the command on changes |
| `jolt fmt` | `[--check] [<path>...]` | Rewrites files in Jolt's single canonical layout (`--check` exits non-zero if any file would change); defaults to all `.jt` files in the enclosing `jolt.json` project |
| `jolt lsp` | *(none)* | Starts the built-in JSON-RPC Language Server on stdio |
| `jolt upgrade` | `[--version <tag>] [--force] [--dry-run]` | Upgrades the `jolt` toolchain to the latest or specified release tag |
| `jolt version` | *(none)* | Prints the compiler version (alias for `-v`, `-V`, `--version`) |
| `jolt help` | `[<command>]` | Displays general or per-command help |

## Manifest schema (`jolt.json`)

```json
{
  "name": "my-service",
  "version": "0.1.0",
  "entry": "src/main.jt",
  "registry": "https://registry.example.com",
  "runtime": "default",
  "unsafe": false,
  "link": ["-lz"],
  "workspaces": ["packages/*"],
  "dependencies": {
    "router": {
      "git": "https://github.com/example/jolt-router.git",
      "tag": "v1.0.0",
      "allow": ["net"]
    },
    "shared": { "workspace": true },
    "utils": { "path": "../utils" },
    "semver": "^1.0.0"
  }
}
```

### Top-level fields

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `name` | `string` | *(optional; required to publish)* | Package identifier |
| `version` | `string` | *(optional; semver required to publish)* | Package version |
| `entry` | `string` | *(none)* | Entry `.jt` file containing `main` (relative to manifest directory) |
| `registry` | `string` | *(none)* | Default registry URL (`file://` or `http(s)://`) for package install and publish |
| `runtime` | `"default" \| "none"` | `"default"` | `"none"` enables freestanding mode (no `libjolt_core`) |
| `unsafe` | `boolean` | `false` | Opts the root package into `unsafe` blocks and `@extern("C")` calls |
| `link` | `string[]` | `[]` | Extra flags passed directly to the C linker (e.g. `["-lz"]`) |
| `workspaces` | `string[]` | `[]` | Member paths or trailing `/*` globs (e.g. `["packages/*"]`) |
| `dependencies` | `Record<string, string \| DepSpec>` | `{}` | Direct dependencies (shorthand semver string or object spec) |

### Dependency object fields (`DepSpec`)

Specify at most one source (`path`, `git`, or `workspace`); otherwise `version` / `registry` resolves from a package registry.

| Field | Type | Description |
| --- | --- | --- |
| `path` | `string` | Local directory path (relative to manifest or absolute) |
| `git` | `string` | Git repository URL |
| `tag` / `branch` / `rev` | `string` | Git reference to check out |
| `workspace` | `boolean` | `true` to resolve a sibling workspace member by name |
| `version` | `string` | Semver version or range (for registry dependencies) |
| `registry` | `string` | Override registry URL for this dependency |
| `allow` | `Permission[]` | Capabilities granted to the dependency (`fs`, `net`, `os`, `io`, `unsafe`) |

### Lockfile (`jolt.lock`)

Generated and updated by `jolt install`, `jolt add`, `jolt remove`, and `jolt update`. Records deterministic, sorted resolved paths, registry versions, and exact git commit hashes across the project or workspace. Verified in CI with `jolt install --frozen` and `jolt audit`.

## Capability permissions

The root application can import any safe `std/*` module (and opts into `unsafe` with `"unsafe": true`). Third-party dependencies can perform pure computation only unless granted capabilities via `"allow"` in `jolt.json`.

| Permission | Grants access to |
| --- | --- |
| `fs` | `std/fs` |
| `net` | `std/net`, `std/http` |
| `os` | `std/os`, `std/process` |
| `io` | `console`, `std/io` standard streams, `std/log` |
| `unsafe` | `unsafe` blocks, `std/mem`, `@extern("C")`, and implies all other permissions |

- Transitive dependencies receive the intersection of permissions along every dependency path from the root manifest (no privilege escalation).
- `std/time`, `std/random`, `std/math`, `std/json`, `std/regex`, `std/crypto`, `std/compress`, `std/collections`, `std/iter`, `std/path`, and `std/cli` require no permission.
- Permissions gate imports, not values passed as arguments (capability passing).

## Cross-compilation targets

Pass a short alias or any full LLVM target triple to `--target <triple>` in `jolt build`, `jolt check`, `jolt lint`, or `jolt fix`:

| Alias | LLVM target triple | Runtime backend |
| --- | --- | --- |
| `linux-x64` | `x86_64-unknown-linux-gnu` | Linux glibc (`epoll`, POSIX, `getrandom`) |
| `linux-arm64` | `aarch64-unknown-linux-gnu` | Linux glibc (`epoll`, POSIX, `getrandom`) |
| `linux-x64-musl` | `x86_64-unknown-linux-musl` | Linux musl static (`-static` automatic) |
| `linux-arm64-musl` | `aarch64-unknown-linux-musl` | Linux musl static (`-static` automatic) |
| `macos-arm64` | `arm64-apple-darwin` | Darwin (`kqueue`, POSIX, `arc4random_buf`) |
| `macos-x64` | `x86_64-apple-darwin` | Darwin (`kqueue`, POSIX, `arc4random_buf`) |
| `ios-arm64` | `arm64-apple-ios15.0` | Darwin / iOS |
| `ios-sim-arm64` | `arm64-apple-ios15.0-simulator` | Darwin / iOS Simulator |
| `windows-x64` | `x86_64-w64-windows-gnu` | Native Win32 (`WSAPoll`, `CreateThread`, `BCryptGenRandom`) |
| `windows-arm64` | `aarch64-w64-windows-gnu` | Native Win32 |
| `android-arm64` | `aarch64-linux-android24` | Android Bionic (`epoll`) |
| `android-x64` | `x86_64-linux-android24` | Android Bionic (`epoll`) |
| `wasm32` | `wasm32-unknown-unknown` | Freestanding WebAssembly (use `--runtime none`) |
| `wasm32-wasi` | `wasm32-unknown-wasi` | WebAssembly System Interface (uses `WASI_SYSROOT`) |

Auto-detected cross-linkers include `musl-gcc`, `*-linux-musl-gcc`, `*-linux-gnu-gcc`, `x86_64-w64-mingw32-gcc`, `zig cc`, `ANDROID_NDK_HOME`, `wasm-ld` / `ld.lld`, and `llvm-ar-21 --format=darwin` for Apple static archives.

## Build cache, `jolt fmt`, and `jolt lsp`

### Build cache (`.jolt/cache/`)

- `.jolt/cache/check/`: Comment- and whitespace-invariant type/ownership check cache.
- `.jolt/cache/cgu/`: Per-codegen-unit incremental `.o` cache so single-function edits only re-optimize the affected CGU.
- `.jolt/packages/`: Installed git and registry dependencies (hoisted at workspace root).
- Pass `--no-cache` to bypass cached check and object artifacts.

### `jolt fmt`

Single canonical layout with zero configuration:

- 2-space indentation, 80-column wrap target, semicolons on statements.
- Lists stay on one line if they fit, or break to one item per line with a trailing comma; class, interface, and enum members are always one per line.
- Preserves up to one consecutive blank line and exact spelling of string, number, and template literals.
- Re-parses its own output and verifies AST equivalence before writing; leaves files with syntax errors or unsafe mid-expression comments untouched.

### `jolt lsp`

Built-in JSON-RPC Language Server over stdio with in-memory module overlays, hot stdlib source cache, and export-signature fingerprinting. Provides syntax/semantic tokens, live error/lint/`@deprecated` diagnostics, hover types with `///` docs, inlay type/ownership hints, signature help, go-to-definition, find references, workspace rename, document/workspace symbols, quick-fix and stdlib auto-import actions, completions, and format-on-save.

You do not normally run `jolt lsp` by hand — editors launch and stop it automatically (for VS Code, install `code --install-extension wrth-hq.jolt`).

## Environment variables

| Variable | Used by | Purpose |
| --- | --- | --- |
| `JOLT_STD_DIR` | Compiler | Override path to `lib/std` standard library sources |
| `JOLT_RUNTIME_LIB` | Compiler / Linker | Override path to `libjolt_core.a` |
| `JOLT_RUNTIME_BC` | Compiler / Linker | Override path to `libjolt_core.bc` (used for `--release` LTO inlining) |
| `JOLT_CC` | Linker | Override C compiler / linker executable |
| `JOLT_AR` | Linker | Override static library archiver executable |
| `JOLT_WASM_LD` | Linker | Override WebAssembly linker (`wasm-ld` or `ld.lld`) |
| `JOLT_REGISTRY` | Package manager | Default package registry URL |
| `JOLT_REGISTRY_TOKEN` | Package manager | Bearer authentication token for `jolt publish` |
| `JOLT_INSTALL` / `JOLT_HOME` | `jolt upgrade` | Override installation directory |
| `JOLT_CHECK_MEMORY` | Runtime / `jolt test` | Enable leak and use-after-free detector (`1`) |
| `JOLT_BACKTRACE` | Runtime | Print stack backtrace on runtime bugs (`1`) |
| `JOLT_NO_IO_URING` | Runtime (`std/net`) | Force `epoll` instead of `io_uring` on Linux (`1`) |
| `JOLT_LOG` | Runtime (`console`, `std/log`) | Log filter level: `trace`, `debug`, `info` (default), `warn`, or `off` |
| `JOLT_COV_OUT` | Instrumented test binary | Output path for coverage data |
| `JOLT_TEST_FILTER`, `JOLT_TEST_FAIL_FAST`, `JOLT_TEST_DETERMINISTIC`, `JOLT_TEST_SEED`, `JOLT_TEST_BENCH`, `JOLT_TEST_TIMING`, `JOLT_TEST_COLOR` | `jolt test` / `jolt bench` | Internal test runner flags forwarded to compiled test binaries |
| `NO_COLOR`, `CLICOLOR_FORCE`, `FORCE_COLOR` | CLI | Standard terminal color overrides |
| `ANDROID_NDK_HOME`, `ANDROID_NDK_ROOT`, `ANDROID_NDK_LATEST_HOME` | Cross-linker | Android NDK toolchain location |
| `WASI_SYSROOT` | Cross-linker | WASI SDK sysroot path for `wasm32-wasi` |
