# Module `std/os`

```ts
import { Env, Os, OsSignal, Signal, SignalListener } from "std/os";
```

`std/os` gives programs access to their command-line arguments, environment variables, standard user directories, CPU concurrency count, OS shutdown signals, exit status, and compile-time target platform identifiers. Third-party dependencies require the `os` permission in `jolt.json` to import this module.

## Process arguments, environment, and exit

`Os.args(): string[]` returns the arguments passed after the executable name (for `jolt run app.jt foo bar`, `Os.args()` returns `["foo", "bar"]`). `Os.program(): string` returns the executable path or invocation name (`argv[0]`).

`Env.get(name: string): string?` looks up an environment variable and returns `null` when it is not defined. Update or remove variables in the current process environment using `Env.set(name: string, value: string): boolean` and `Env.remove(name: string): boolean`; both return `false` if the name is empty or contains `=` or a NUL byte. `Os.exit(code: number): never` terminates the process immediately with the given integer exit code (0 indicates success).

## Graceful shutdown and OS signals

Use `Signal.onShutdown(): SignalListener` to watch `"SIGINT"` and `"SIGTERM"` (or `Signal.listen(signals: OsSignal[]): SignalListener` to watch any combination of `"SIGINT"`, `"SIGTERM"`, and `"SIGHUP"`). On POSIX systems, signal delivery uses an async-signal-safe self-pipe bridged directly into Jolt's native I/O reactor (`io_uring` / `epoll` / `kqueue`) so idle listeners consume no CPU. On Windows, `SetConsoleCtrlHandler` maps console interrupt events (`Ctrl+C`, `Ctrl+Break`) to `"SIGINT"` and close/shutdown events to `"SIGTERM"`.

Each `SignalListener` exposes an `AbortSignal` on `.signal` (whose `reason` becomes the received `OsSignal` name), `wait(): Promise<OsSignal?>` to suspend until a watched signal arrives or the listener stops, `received(): OsSignal?` for non-blocking inspection, and `stop()` / `async close()` (plus consuming `await SignalListener.close(listener)`) to unsubscribe. Signal subscriptions are reference-counted: when the last listener for a signal stops or leaves scope (`[Symbol.dispose]`), Jolt restores the operating system's default handler so a second `Ctrl+C` during cleanup terminates the process immediately.

## Directories and hardware

`Os.homeDir(): string?` returns the current user's home directory (`HOME` on POSIX; `USERPROFILE` or `HOMEDRIVE` + `HOMEPATH` on Windows), or `null` if none is set. `Os.tempDir(): string` returns the operating system's temporary directory (`TMPDIR` or `/tmp` on POSIX; `TEMP`, `TMP`, or `C:\Windows\Temp` on Windows). `Os.cpuCount(): number` returns the number of logical CPUs available to the process.

## Target introspection

`Os.name(): string` returns the target operating system (`"linux"`, `"macos"`, `"ios"`, `"windows"`, or `"android"`). `Os.arch(): string` returns the target CPU architecture (`"x86_64"` or `"aarch64"`). `Os.target(): string` combines both as `"${Os.name()}/${Os.arch()}"`. These values reflect the compiled target even when cross-compiling from a different host.

```ts
import { Env, Os, Signal } from "std/os";

async function main(): Promise<void> {
  const name = Os.args().at(0) ?? Env.get("USER") ?? "world";
  console.log(
    `Hello, ${name} (${Os.name()}/${Os.arch()}, ${Os.cpuCount()} CPUs, tmp=${Os.tempDir()})`,
  );

  const shutdown = Signal.onShutdown();
  shutdown.stop();
  await shutdown.close();
}
```

See [`std/process`](process.md) for spawning child processes, `Process.cwd`, and `Process.pid`, and [Cross-Compilation](../tooling/cross-compilation.md) for the full list of supported targets.
