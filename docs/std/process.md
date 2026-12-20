[← `std/path`](path.md) · [`std` Index](README.md) · Next: [`std/random`](random.md)

# Module `std/process`

```ts
import { Child, Command, Output, ProcessError, cwd, pid, run, setCwd } from "std/process";
```

`std/process` spawns external executables across POSIX and Windows, captures or streams their standard I/O pipes, and queries or updates the current working directory and process ID. Third-party dependencies require the `process` permission in `jolt.json`.

Failures return `Result<T, ProcessError>`, where `ProcessError` carries `kind: "not-found" | "denied" | "other"` and `message: string`.

## Running commands with `Command` and `run`

Build a child process invocation with `new Command(program: string)` (bare executable names are resolved through `PATH`). Append individual arguments with `arg(value: string)` or batches with `args(values: string[])`, override environment variables with `env(key, value)`, and change the child's working directory with `cwd(dir)`.

`Command` offers three execution modes depending on how you want to handle standard I/O. Calling `output(): Result<Output, ProcessError>` captures stdout and stderr into memory and returns an `Output` containing `status: number`, `stdout: string`, `stderr: string`, and `ok(): boolean`. Calling `status(): Result<number, ProcessError>` inherits the parent process's stdin, stdout, and stderr directly without buffering and returns the exit status, which suits interactive tools and build scripts. A non-zero exit code from a successfully launched program returns `Ok(...)`; `Err(ProcessError)` is reserved for launch failures such as a missing executable.

For simple invocations that need no custom environment or working directory, `run(program: string, args: string[]): Result<Output, ProcessError>` runs the command in one call.

## Streaming child I/O with `spawn` and `Child`

Calling `cmd.spawn(): Result<Child, ProcessError>` launches the child with piped stdin, stdout, and stderr and returns immediately. A `Child` handle provides `id(): number`, `writeStdin(data: Bytes)` and `writeStdinText(text: string)`, `closeStdin(): void` (to send EOF to the child), `readStdout(maxBytes)` and `readStderr(maxBytes)`, `readStdoutAll()` and `readStderrAll()`, `wait(): Result<number, ProcessError>`, and `kill(): Result<void, ProcessError>`. Because `Child` implements `[Symbol.dispose]()`, any remaining pipe handles are closed and the child is reaped when the handle leaves scope.

## Working directory and process ID

`cwd(): Result<string, ProcessError>` returns the current process's working directory, `setCwd(dir: string): Result<void, ProcessError>` changes it, and `pid(): number` returns the operating-system process identifier of the running process.

```ts
import { Command, ProcessError, cwd, pid } from "std/process";

function main(): Result<void, ProcessError> {
  const dir = try cwd();
  const cmd = new Command("jolt");
  cmd.arg("--version");
  const out = try cmd.output();

  console.log(`pid=${pid()} cwd=${dir} out=${out.stdout.trim()}`);
  return Ok();
}
```

See [`std/os`](os.md) for inspecting the current process's own arguments and environment variables.
