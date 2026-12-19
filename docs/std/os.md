[← `std/net`](net.md) · [`std` Index](README.md) · [`std/path` →](path.md)

# Module `std/os`

```ts
import { args, program, env, exit, os, arch, target } from "std/os";
```

**Permission required for third-party dependencies:** `env` (for `env()`)

Process arguments, environment variables, process termination, and compile-time target platform inspection.

---

## Process Functions

| Signature | Description |
| --- | --- |
| `args(): string[]` | Command-line arguments passed to the program (excluding the executable name). |
| `program(): string` | Path or invocation name of the current executable (`argv[0]`). |
| `env(name: string): string?` | Returns the value of environment variable `name`, or `null` if unset. |
| `exit(code: number): void` | Immediately terminates the process with exit status `code`. |

---

## Target Introspection

| Signature | Description |
| --- | --- |
| `os(): string` | Target operating system (`"linux"`, `"macos"`, `"ios"`, `"windows"`, `"android"`). |
| `arch(): string` | Target CPU architecture (`"x86_64"`, `"aarch64"`). |
| `target(): string` | Full target identifier (`"${os()}/${arch()}"`). |

---

## Example

```ts
import { args, env, os, arch } from "std/os";

function main(): void {
  const name = args().at(0) ?? env("USER") ?? "world";
  console.log(`Hello, ${name} (${os()}/${arch()})`);
}
```

---

## See Also

- [`std/process`](process.md) — spawning child processes, `cwd`, and `pid`
- [Cross-Compilation](../cross-compilation.md) — supported targets
