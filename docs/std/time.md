[← `std/test`](test.md) · [`std` Index](README.md)

# Module `std/time`

```ts
import {
  AbortController,
  AbortSignal,
  DateTime,
  DateTimeError,
  TimeoutError,
  daysInMonth,
  isLeapYear,
  monotonicMs,
  nowMs,
  sleep,
  timeout,
} from "std/time";
```

`std/time` provides wall-clock and monotonic timestamps, UTC calendar and ISO-8601 date-time handling, non-blocking async timers, task deadlines, and cooperative cancellation through `AbortController` and `AbortSignal`.

## Clocks, `sleep`, and `timeout`

Use `nowMs(): number` when you need the current Unix epoch timestamp in milliseconds for logs, expiration dates, or external APIs. Use `monotonicMs(): number` whenever you measure elapsed durations or intervals, because the monotonic clock never jumps backwards when the system clock adjusts.

`sleep(milliseconds: number): Promise<void>` suspends the current async task without blocking worker threads, yielding the core to other runnable tasks. `timeout<T>(milliseconds: number, task: Promise<T>): Promise<Result<T, TimeoutError>>` races `task` against a deadline; if the deadline expires first, `timeout` cancels `task` cleanly and returns `Err(new TimeoutError())`.

## UTC `DateTime` and ISO-8601

`DateTime` represents a validated UTC timestamp with `year`, `month` (1–12), `day` (1–31), `hour` (0–23), `minute` (0–59), `second` (0–59), and `millisecond` (0–999). Construct one via `DateTime.now()`, `DateTime.fromUnixMs(ms)`, `DateTime.fromUnixSeconds(sec)`, `DateTime.fromUtc(year, month, day, hour = 0, minute = 0, second = 0, millisecond = 0): Result<DateTime, DateTimeError>`, or `DateTime.parseIso(text): Result<DateTime, DateTimeError>` (supporting RFC 3339 dates, fractional seconds, `Z`, and `±HH:MM` timezone offsets normalized to UTC).

Format timestamps with `toIso()` (RFC 3339 UTC), `toIsoMillis()` (always including milliseconds), or `toHttpDate()` (RFC 9110 IMF-fixdate for HTTP headers), convert back with `toUnixMs()` / `toUnixSeconds()` / `weekday()` (0 = Sunday), or shift by a duration with `addMs(deltaMs)` and `addSeconds(deltaSeconds)`. `isLeapYear(year)` and `daysInMonth(year, month)` are also exported directly.

## Cooperative cancellation

`AbortController` and `AbortSignal` coordinate cancellation across one or more concurrent tasks without abruptly killing them mid-operation. Create a controller with `new AbortController()`, pass its `controller.signal` to worker tasks, and call `controller.abort(reason = "aborted")` when shutdown begins.

Tasks holding an `AbortSignal` can poll `signal.aborted: boolean` and `signal.reason: string?`, or await `signal.untilAborted(): Promise<void>` inside `Promise.race` to wake immediately upon cancellation. Both `AbortController` and `AbortSignal` implement `[Symbol.dispose]()` to release their underlying handle when leaving scope.

```ts
import { AbortController, AbortSignal, DateTime, monotonicMs, sleep } from "std/time";

async function worker(signal: AbortSignal): Promise<void> {
  await signal.untilAborted();
  console.log(`stopped: ${signal.reason ?? "unknown"}`);
}

async function main(): Promise<void> {
  const start = monotonicMs();
  const stamp = DateTime.now().toIso();
  const controller = new AbortController();
  const task = worker(controller.signal);

  await sleep(10);
  controller.abort("shutdown");
  await task;

  const elapsed = monotonicMs() - start;
  console.log(`stamp=${stamp} elapsed=${elapsed >= 0}`);
}
```

See [Concurrency](../concurrency.md) for structured task lifetimes and cancellation semantics, and [`examples/job_scheduler.jt`](../../examples/job_scheduler.jt) for a multi-worker cancellation example.
