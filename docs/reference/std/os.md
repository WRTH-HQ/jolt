# Module `std/os`

Process arguments, environment variables, standard directories, CPU count, OS shutdown signal handling, exit status, and compile-time target introspection. Third-party dependencies require the `os` permission in `jolt.json`.

## Import

```ts
import { Env, Os, Signal } from "std/os";
```

## Types

| Type | Definition |
| --- | --- |
| `Signal.Name` | `"SIGINT" \| "SIGTERM" \| "SIGHUP"` |
| `Signal.Listener` | Async OS signal subscription handle with `[Symbol.dispose]()` |

## Functions & Methods

### `Os`

| Signature | Description |
| --- | --- |
| `Os.args(): string[]` | Command-line arguments after the executable name (`argv[1..]`) |
| `Os.program(): string` | Executable path or invocation name (`argv[0]`) |
| `Os.exit(code: number): never` | Terminates the process immediately with `code` (without running cleanups) |
| `Os.homeDir(): string?` | User home directory (`HOME` on POSIX; `USERPROFILE` or `HOMEDRIVE` + `HOMEPATH` on Windows), or `null` |
| `Os.tempDir(): string` | System temp directory (`TMPDIR` or `/tmp` on POSIX; `TEMP`, `TMP`, or `C:\Windows\Temp` on Windows) |
| `Os.cpuCount(): number` | Logical CPU count available to the process |
| `Os.name(): string` | Compiled target OS: `"linux"`, `"macos"`, `"ios"`, `"windows"`, or `"android"` |
| `Os.arch(): string` | Compiled target CPU architecture: `"x86_64"` or `"aarch64"` |
| `Os.target(): string` | Combined target string `"${Os.name()}/${Os.arch()}"` |

### `Env`

| Signature | Description |
| --- | --- |
| `Env.get(name: string): string?` | Returns environment variable value or `null` if unset |
| `Env.set(name: string, value: string): boolean` | Sets environment variable; returns `false` if `name` is empty or contains `=` or NUL |
| `Env.remove(name: string): boolean` | Unsets environment variable; returns `false` on invalid `name` |

### `Signal`

Uses an async-signal-safe self-pipe integrated into the native reactor on POSIX and `SetConsoleCtrlHandler` on Windows. Subscriptions are reference-counted so default OS handlers are restored when the last listener stops or leaves scope.

| Signature | Description |
| --- | --- |
| `Signal.onShutdown(): Signal.Listener` | Watches `"SIGINT"` and `"SIGTERM"` |
| `Signal.listen(signals: Signal.Name[]): Signal.Listener` | Watches specified OS signals |
| `listener.signal: Abort.Signal` | Cooperative `Abort.Signal` from [`std/time`](time.md) whose `reason` becomes the received `Signal.Name` |
| `listener.wait(): Promise<Signal.Name?>` | Suspends until a watched signal arrives or the listener stops |
| `listener.received(): Signal.Name?` | Non-blocking check for received signal |
| `listener.stop(): void` / `listener.close(): Promise<void>` | Stops and unsubscribes listener (also consuming `Signal.Listener.close(own listener)`) |

## Example

```ts
import { Env, Os, Signal } from "std/os";

async function main(): Promise<void> {
  const name = Os.args().at(0) ?? Env.get("USER") ?? "world";
  console.log(
    `Hello, ${name} (${Os.target()}, ${Os.cpuCount()} CPUs, tmp=${Os.tempDir()})`,
  );

  const shutdown = Signal.onShutdown();
  shutdown.stop();
  await shutdown.close();
}
```
