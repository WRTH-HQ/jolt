# Module `std/process`

Spawning external executables across POSIX and Windows, capturing or streaming child pipes, and querying or changing process working directory and PID. Third-party dependencies require the `os` permission in `jolt.json`.

## Import

```ts
import { Child, Command, Output, Process, ProcessError } from "std/process";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `ProcessError` | Implements `Error`; fields: `kind: "not-found" \| "denied" \| "other"`, `message: string`. Returned for launch failures (a non-zero exit code from a launched process returns `Ok`) |
| `Output` | Captured process result: `status: number`, `stdout: string`, `stderr: string`, `ok(): boolean` |

## Functions & Methods

### `Process`

| Signature | Description |
| --- | --- |
| `Process.run(program: string, args: string[]): Result<Output, ProcessError>` | Executes `program` with `args` and captures stdout/stderr |
| `Process.cwd(): Result<string, ProcessError>` | Returns current working directory |
| `Process.setCwd(dir: string): Result<void, ProcessError>` | Changes current working directory |
| `Process.pid(): number` | Returns OS process ID of the current process |

### `Command`

| Signature | Description |
| --- | --- |
| `new Command(program: string)` | Creates command builder (resolves bare names via `PATH`) |
| `arg(value: string)` / `args(values: string[])` | Appends one or more arguments |
| `env(key: string, value: string)` | Sets/overrides environment variable for the child |
| `cwd(dir: string)` | Sets child working directory |
| `output(): Result<Output, ProcessError>` | Runs command capturing stdout and stderr |
| `status(): Result<number, ProcessError>` | Runs command inheriting parent stdio and returns exit status |
| `spawn(): Result<Child, ProcessError>` | Launches child immediately with piped stdin, stdout, and stderr |

### `Child`

Implements `[Symbol.dispose]()` to close remaining pipe handles and reap the child process on scope exit:

| Signature | Description |
| --- | --- |
| `id(): number` | Child OS process ID |
| `writeStdin(data: Bytes)` / `writeStdinText(text: string)` | Writes to child's stdin pipe |
| `closeStdin(): void` | Closes stdin pipe (sends EOF to child) |
| `readStdout(maxBytes)` / `readStderr(maxBytes)` | Reads chunk from child stdout or stderr |
| `readStdoutAll()` / `readStderrAll()` | Drains child stdout or stderr to EOF |
| `wait(): Result<number, ProcessError>` | Waits for child exit and returns exit status |
| `kill(): Result<void, ProcessError>` | Terminates child process |

## Example

```ts
import { Command, Process } from "std/process";

function main(): Result<void, Error> {
  const dir = try Process.cwd();
  const cmd = new Command("jolt");
  cmd.arg("--version");
  const out = try cmd.output();

  console.log(`pid=${Process.pid()} cwd=${dir} out=${out.stdout.trim()}`);
  return Ok();
}
```
