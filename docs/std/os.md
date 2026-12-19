[← `std/net`](net.md) · [`std` Index](README.md) · Next: [`std/path`](path.md)

# Module `std/os`

```ts
import {
  OsSignal,
  SignalListener,
  arch,
  args,
  cpuCount,
  env,
  exit,
  homeDir,
  onShutdown,
  onSignal,
  os,
  program,
  removeEnv,
  setEnv,
  target,
  tempDir,
} from "std/os";
```

`std/os` gives programs access to their command-line arguments, environment variables, standard user directories, CPU concurrency count, OS shutdown signals, exit status, and compile-time target platform identifiers. Reading or mutating environment variables requires the `env` permission for third-party dependencies.

## Process arguments, environment, and exit

`args(): string[]` returns the arguments passed after the executable name (for `jolt run app.jt foo bar`, `args()` returns `["foo", "bar"]`). `program(): string` returns the executable path or invocation name (`argv[0]`).

`env(name: string): string?` looks up an environment variable and returns `null` when it is not defined. Update or remove variables in the current process environment using `setEnv(name: string, value: string): boolean` and `removeEnv(name: string): boolean`; both return `false` if the name is empty or contains `=` or a NUL byte. `exit(code: number): void` terminates the process immediately with the given integer exit code (0 indicates success).

## Graceful shutdown and OS signals

Use `onShutdown(): SignalListener` to watch `"SIGINT"` and `"SIGTERM"` (or `onSignal(signals: OsSignal[]): SignalListener` to watch any combination of `"SIGINT"`, `"SIGTERM"`, and `"SIGHUP"`). On POSIX systems, signal delivery uses an async-signal-safe self-pipe bridged directly into Jolt's native I/O reactor (`epoll` / `kqueue`) so idle listeners consume no CPU. On Windows, `SetConsoleCtrlHandler` maps console interrupt events (`Ctrl+C`, `Ctrl+Break`) to `"SIGINT"` and close/shutdown events to `"SIGTERM"`.

Each `SignalListener` exposes an `AbortSignal` on `.signal` (whose `reason` becomes the received `OsSignal` name), `wait(): Promise<OsSignal?>` to suspend until a watched signal arrives or the listener stops, `received(): OsSignal?` for non-blocking inspection, and `stop()` / `async close()` to unsubscribe. Signal subscriptions are reference-counted: when the last listener for a signal stops or leaves scope (`[Symbol.dispose]`), Jolt restores the operating system's default handler so a second `Ctrl+C` during cleanup terminates the process immediately.

## Directories and hardware

`homeDir(): string?` returns the current user's home directory (`HOME` on POSIX; `USERPROFILE` or `HOMEDRIVE` + `HOMEPATH` on Windows), or `null` if none is set. `tempDir(): string` returns the operating system's temporary directory (`TMPDIR` or `/tmp` on POSIX; `TEMP`, `TMP`, or `C:\Windows\Temp` on Windows). `cpuCount(): number` returns the number of logical CPUs available to the process.

## Target introspection

`os(): string` returns the target operating system (`"linux"`, `"macos"`, `"ios"`, `"windows"`, or `"android"`). `arch(): string` returns the target CPU architecture (`"x86_64"` or `"aarch64"`). `target(): string` combines both as `"${os()}/${arch()}"`. These values reflect the compiled target even when cross-compiling from a different host.

```ts
import { arch, args, cpuCount, env, onShutdown, os, tempDir } from "std/os";

async function main(): Promise<void> {
  const name = args().at(0) ?? env("USER") ?? "world";
  console.log(`Hello, ${name} (${os()}/${arch()}, ${cpuCount()} CPUs, tmp=${tempDir()})`);

  const shutdown = onShutdown();
  shutdown.stop();
  await shutdown.close();
}
```

See [`std/process`](process.md) for spawning child processes, `cwd`, and `pid`, and [Cross-Compilation](../cross-compilation.md) for the full list of supported targets.
