[← `std/path`](path.md) · [`std` Index](README.md) · Next: [`std/random`](random.md)

# Module `std/process`

```ts
import { Command, Output, ProcessError, run, cwd, pid } from "std/process";
```

`std/process` spawns external executables across POSIX and Windows, captures their standard output and error streams, and queries the current working directory and process ID. Third-party dependencies require the `process` permission in `jolt.json`.

Failures return `Result<T, ProcessError>`, where `ProcessError` carries `kind: "not-found" | "denied" | "other"` and `message: string`.

## Running commands with `Command` and `run`

Build a child process invocation with `new Command(program: string)` (bare executable names are resolved through `PATH`). Append individual arguments with `arg(value: string)` or batches with `args(values: string[])`, override environment variables with `env(key, value)`, and change the child's working directory with `cwd(dir)`.

Calling `output(): Result<Output, ProcessError>` spawns the process, waits for it to exit, and returns an `Output` containing `status: number`, `stdout: string`, `stderr: string`, and `ok(): boolean` (true when `status === 0`). Note that a non-zero exit code from a successfully launched program returns `Ok(output)` with `output.ok() === false`; `Err(ProcessError)` is reserved for launch failures such as a missing executable.

For simple invocations that need no custom environment or working directory, `run(program: string, args: string[]): Result<Output, ProcessError>` runs the command in one call.

## Working directory and process ID

`cwd(): Result<string, ProcessError>` returns the current process's working directory, and `pid(): number` returns the operating-system process identifier of the running process.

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

See [`std/os`](os.md) for inspecting the current process's own arguments and environment variables.
