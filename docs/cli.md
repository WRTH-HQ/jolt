[← Documentation Home](README.md) · [`std` Reference](std/README.md) · [Cross-Compilation →](cross-compilation.md)

# The `jolt` CLI & Package Manager

A single `jolt` binary provides compiling, running, testing, formatting, package management, cross-compilation, and the Language Server Protocol (LSP).

---

## Command Reference

| Command | Description |
| --- | --- |
| `jolt init [<name>]` | Create a new project with `jolt.json` and `src/main.jt` |
| `jolt add [<name>] (<url> \| <path> \| --path <dir> \| --git <url>) [--tag <ref>] [--allow <perms>]` | Add a dependency to `jolt.json` and install it |
| `jolt remove <name>` | Remove a dependency from `jolt.json` and update `jolt.lock` |
| `jolt install [--frozen]` | Install dependencies and sync `jolt.lock` (`--frozen` fails if lockfile is out of date) |
| `jolt run [--runtime none] [--no-cache] [<file>] [arg]...` | Compile and run a program |
| `jolt build [options] [<file>] [-o <output>]` | Compile an executable, shared/static library, object file, or LLVM bitcode |
| `jolt test [path]...` | Discover and execute `*.test.jt` test suites |
| `jolt check [--runtime none] [<file>...]` | Run parser, type checker, ownership checker, and permissions check without linking |
| `jolt fmt [--check] <file>...` | Format `.jt` source files (`--check` exits non-zero if changes are needed) |
| `jolt lsp` | Start the JSON-RPC Language Server over stdio |
| `jolt --version` | Print the installed compiler version |

---

## Build Options (`jolt build`)

```bash
jolt build --release src/main.jt -o app
```

| Flag | Description |
| --- | --- |
| `--release` | Enable LLVM `-O3` optimizations, dead-code stripping, and thin/core bitcode inlining |
| `--target <triple>` | Cross-compile for another OS/architecture (see [Cross-Compilation](cross-compilation.md)) |
| `--emit obj\|bc\|shared\|static` | Emit a relocatable object (`.o`), LLVM bitcode (`.bc`), shared library (`.so`/`.dylib`/`.dll`), or static archive (`.a`) |
| `--jobs <n>` | Split LLVM codegen across `<n>` parallel codegen units (CGUs) |
| `--runtime none` | Freestanding mode: link no runtime core (for kernels, embedded, and pure C libraries) |
| `--no-cache` | Bypass the incremental `.jolt/cache/` object cache |
| `-o <output>` | Explicit output path |

---

## Manifest (`jolt.json`)

Every Jolt project is described by a `jolt.json` file at the project root:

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

### Fields

- `name` — Package identifier.
- `version` — SemVer string (`MAJOR.MINOR.PATCH`).
- `entry` — Entry `.jt` file for `jolt run` and `jolt build` when no file argument is passed.
- `runtime` — `"default"` (standard runtime core) or `"none"` (freestanding).
- `unsafe` — Boolean (`false` by default). Must be `true` to allow `unsafe` blocks in this package.
- `link` — Optional array of extra linker arguments (e.g. `["-lz"]`).
- `dependencies` — Map of local (`path`) or Git (`git` + optional `tag`/`rev`/`branch`) packages.

---

## Managing Dependencies

Add dependencies with shorthand paths or URLs (package name is inferred from the directory/repository name if omitted):

```bash
jolt add ../shared-models
jolt add https://github.com/example/jolt-router.git
jolt add router https://github.com/example/jolt-router.git --tag v1.2.0 --allow net
jolt remove router
```

Lock exact resolved revisions in `jolt.lock`:

```bash
jolt install           # resolve dependencies and write deterministic jolt.lock
jolt install --frozen  # CI mode: fail if jolt.lock does not match jolt.json
```

### Per-Dependency Permissions

Third-party dependencies cannot access the filesystem, network, environment, subprocesses, or `unsafe` code unless explicitly granted in `jolt.json` (`"allow"` or `--allow`):

- `fs` — `std/fs`
- `net` — `std/net`, `std/http`
- `env` — `std/os` environment access
- `process` — `std/process`
- `unsafe` — `unsafe` blocks and C FFI

---

## Testing, Formatting & Editor Support

### Running Tests

Any file ending in `.test.jt` is discovered automatically by `jolt test`:

```bash
jolt test
jolt test tests/parser.test.jt
```

### Formatting

Jolt enforces a single canonical style:

```bash
jolt fmt src/main.jt
jolt fmt --check src/main.jt
```

### VS Code & LSP

The VS Code extension in [`editors/vscode`](../editors/vscode) provides TextMate syntax highlighting and connects directly to `jolt lsp` for real-time diagnostics, hover types, go-to-definition, references, rename, document/workspace symbols, quick-fix code actions, and format-on-save.
