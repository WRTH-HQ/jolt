# Packages and Workspaces

Practical recipes for configuring `jolt.json`, managing path, Git, and registry dependencies, auditing capability permissions, setting up multi-package workspaces, embedding static assets, and compiling platform-specific code.

## Create a project and manage dependencies

Scaffold a new project with `jolt init`:

```bash
jolt init my-service
```

That creates a `jolt.json` manifest at the project root:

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

Use `jolt add`, `jolt install`, `jolt update`, `jolt remove`, `jolt tree`, and `jolt publish` to manage dependencies and `jolt.lock`:

```bash
jolt add ../utils
jolt add router https://github.com/example/jolt-router.git --tag v1.2.0 --allow net
jolt add json-schema@^1.0.0 --registry https://registry.example.com
jolt install
jolt install --frozen
jolt update
jolt update router
jolt remove router
jolt tree
jolt publish --dry-run
jolt publish --registry https://registry.example.com
```

- `jolt install` resolves direct and transitive dependencies and writes a deterministic `jolt.lock` recording exact commit hashes and paths.
- Run `jolt install --frozen` in CI to fail if `jolt.lock` is out of date with `jolt.json`.
- `jolt tree` prints the resolved dependency graph along with each dependency's granted permissions.

## Sandbox dependencies with capability permissions

Your application can import any safe `std/*` module, while third-party dependencies start with zero I/O privileges (pure computation only). Grant capabilities explicitly with `--allow` on `jolt add` or `"allow": [...]` in `jolt.json`:

- `fs`: grants `std/fs`.
- `net`: grants `std/net` and `std/http`.
- `os`: grants `std/os` and `std/process`.
- `io`: grants `std/io`, `std/log`, and `console`.
- `unsafe`: allows `unsafe` blocks, `std/mem`, and `@extern("C")`.

Transitive dependencies receive only the intersection of permissions granted along every path from the root manifest, so a sub-dependency cannot escalate privileges.

Audit all transitive dependencies and enforce CI policies with `jolt audit`:

```bash
jolt audit
jolt audit --deny unsafe --deny net
jolt audit --json
```

`jolt audit` exits non-zero if any dependency is missing from `jolt.lock` or holds a capability blocked by `--deny`.

## Organize a multi-package workspace

Group related binaries and libraries under one root `jolt.json` using `"workspaces"` (supporting explicit paths or trailing `/*` globs):

```json
{
  "name": "acme-monorepo",
  "workspaces": ["packages/*"]
}
```

In a member manifest such as `packages/api/jolt.json`, reference a sibling package with `"workspace": true`:

```json
{
  "name": "api",
  "version": "0.1.0",
  "entry": "src/main.jt",
  "dependencies": {
    "shared": { "workspace": true }
  }
}
```

From the workspace root:

```bash
jolt install
jolt check
jolt build -p api --release
jolt test -p shared
jolt tree
```

- `jolt install`, `jolt update`, and `jolt tree` operate across every workspace member and hoist Git dependencies into the root `.jolt/packages/`.
- `jolt check` with no file arguments checks all members.
- Pass `-p <name>` (`--package <name>`) to `jolt build`, `jolt check`, `jolt test`, `jolt bench`, `jolt lint`, or `jolt fix` to target a single member.

## Embed static assets into the executable

Import text or binary files directly into your compiled binary using `import ... with { type: "text" | "bytes" }`. The file is read and validated at compile time, so the final binary needs no external asset files at runtime.

```ts
import schema from "./schema.sql" with { type: "text" };
import logo from "./logo.png" with { type: "bytes" };

function describeAssets(): string {
  return `schema=${schema.byteLength}B logo=${logo.length}B`;
}
```

- `type: "text"` validates UTF-8 at compile time and binds a `string`.
- `type: "bytes"` binds a `Bytes` (`u8[]`).
- Embedded files must use a relative path inside the importing package.

## Write platform-specific code with `@target`

Annotate top-level declarations, `import` statements, or `export { ... }` lists with `@target(...)` to select implementations per operating system or CPU architecture:

```ts
@target("linux", "macos")
const LINE_ENDING = "\n";

@target("windows")
const LINE_ENDING = "\r\n";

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

function main(): void {
  console.log(`line=${LINE_ENDING.byteLength} cache=${cacheLineBytes()}`);
}
```

Supported target names (prefix with `!` to negate):

- Operating systems: `"linux"`, `"macos"`, `"windows"`, `"android"`, `"ios"`, `"unix"` (any non-Windows OS).
- CPUs: `"x86_64"`, `"aarch64"`.

Within one `@target(...)`, positive OS names are ORed, positive CPU names are ORed, negated names are ANDed, and OS and CPU filters are ANDed together. Inactive branches are dropped before module loading and type checking, so platform-specific imports only need to exist on their target. Verify another platform without linking by running:

```bash
jolt check --target windows-x64 src/main.jt
jolt check --target macos-arm64 src/main.jt
```

## Mark deprecated public APIs

Mark superseded public functions, classes, types, interfaces, enums, constants, or methods with `@deprecated`:

```ts
@deprecated("use parsePortV2 instead")
export function parsePort(raw: string): u16? {
  return u16.parse(raw, 10);
}
```

Callers see a compiler warning in `jolt check`, `jolt lint`, and editors. Enforce clean migrations in CI with `jolt lint --deny-warnings`.

## Next steps

- Complete CLI and `jolt.json` schema: [CLI and Manifest Reference](../reference/cli-and-manifest.md)
- All compiler attributes (`@target`, `@deprecated`, `@mustUse`, `@linear`): [Attributes Reference](../reference/attributes.md)
- Cross-compiling packages for other platforms: [Cross-Compilation and C FFI](cross-compile-and-c-ffi.md)
