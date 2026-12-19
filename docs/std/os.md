[← `std/net`](net.md) · [`std` Index](README.md) · Next: [`std/path`](path.md)

# Module `std/os`

```ts
import { args, program, env, exit, os, arch, target } from "std/os";
```

`std/os` gives programs access to their command-line arguments, environment variables, exit status, and compile-time target platform identifiers. Reading environment variables via `env()` requires the `env` permission for third-party dependencies.

## Process arguments, environment, and exit

`args(): string[]` returns the arguments passed after the executable name (for `jolt run app.jt foo bar`, `args()` returns `["foo", "bar"]`). `program(): string` returns the executable path or invocation name (`argv[0]`).

`env(name: string): string?` looks up an environment variable and returns `null` when it is not defined. `exit(code: number): void` terminates the process immediately with the given integer exit code (0 indicates success).

## Target introspection

`os(): string` returns the target operating system (`"linux"`, `"macos"`, `"ios"`, `"windows"`, or `"android"`). `arch(): string` returns the target CPU architecture (`"x86_64"` or `"aarch64"`). `target(): string` combines both as `"${os()}/${arch()}"`. These values reflect the compiled target even when cross-compiling from a different host.

```ts
import { args, env, os, arch } from "std/os";

function main(): void {
  const name = args().at(0) ?? env("USER") ?? "world";
  console.log(`Hello, ${name} (${os()}/${arch()})`);
}
```

See [`std/process`](process.md) for spawning child processes, `cwd`, and `pid`, and [Cross-Compilation](../cross-compilation.md) for the full list of supported targets.
