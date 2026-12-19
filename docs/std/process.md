[← `std/path`](path.md) · [`std` Index](README.md) · [`std/random` →](random.md)

# Module `std/process`

```ts
import { Command, Output, ProcessError, run, cwd, pid } from "std/process";
```

**Permission required for third-party dependencies:** `process`

Cross-platform subprocess execution (`posix_spawn` / `fork` + `exec` on POSIX, `CreateProcessA` on Windows), working-directory lookup, and process ID inspection.

---

## Error Type

### Class `ProcessError`

| Field | Type | Description |
| --- | --- | --- |
| `kind` | `"not-found" \| "denied" \| "other"` | Structured process failure category. |
| `message` | `string` | Human-readable error message. |

---

## Class `Output`

| Member | Type | Description |
| --- | --- | --- |
| `status` | `number` | Child process exit code (`0` on success). |
| `stdout` | `string` | Captured standard output. |
| `stderr` | `string` | Captured standard error. |
| `ok(): boolean` | Method | Returns `true` when `status === 0`. |

---

## Class `Command`

A builder for configuring and executing a child process.

| Signature | Description |
| --- | --- |
| `new Command(program: string)` | Creates a command for executable `program` (resolved via `PATH` if not a path). |
| `arg(value: string): void` | Appends a single argument. |
| `args(values: string[]): void` | Appends multiple arguments in order. |
| `env(key: string, value: string): void` | Sets an environment variable for the child process. |
| `cwd(dir: string): void` | Sets the working directory for the child process. |
| `output(): Result<Output, ProcessError>` | Spawns the process, waits for completion, and returns captured stdout/stderr/status. |

---

## Functions

| Signature | Description |
| --- | --- |
| `run(program: string, args: string[]): Result<Output, ProcessError>` | Convenience shorthand for building a `Command`, passing `args`, and calling `.output()`. |
| `cwd(): Result<string, ProcessError>` | Returns the current process's working directory. |
| `pid(): number` | Returns the current process ID. |

---

## Example

```ts
import { Command, cwd, pid, ProcessError } from "std/process";

function main(): Result<void, ProcessError> {
  const dir = try cwd();
  const cmd = new Command("jolt");
  cmd.arg("--version");
  const out = try cmd.output();

  console.log(`pid=${pid()} cwd=${dir} out=${out.stdout.trim()}`);
  return Ok();
}
```

---

## See Also

- [`std/os`](os.md) — current process arguments, environment, and `exit`
