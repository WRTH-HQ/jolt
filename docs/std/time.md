[← `std/test`](test.md) · [`std` Index](README.md)

# Module `std/time`

```ts
import {
  nowMs,
  monotonicMs,
  sleep,
  timeout,
  TimeoutError,
  AbortController,
  AbortSignal,
} from "std/time";
```

Wall-clock and monotonic timers, non-blocking async `sleep`, task timeouts, and cooperative cancellation via `AbortController` / `AbortSignal`.

---

## Clocks & Timers

| Signature | Description |
| --- | --- |
| `nowMs(): number` | Current Unix epoch time in milliseconds (wall clock; may jump on NTP adjustment). |
| `monotonicMs(): number` | Monotonically increasing clock in milliseconds (safe for measuring elapsed durations). |
| `sleep(milliseconds: number): Promise<void>` | Suspends the current async task without blocking worker threads. |
| `timeout<T>(milliseconds: number, task: Promise<T>): Promise<Result<T, TimeoutError>>` | Awaits `task`, returning `Err(TimeoutError)` and cancelling `task` if the deadline expires first. |

### Class `TimeoutError`

Marker error class returned by `timeout(...)` when a task exceeds its deadline.

---

## Cooperative Cancellation

### Class `AbortController`

| Member | Type | Description |
| --- | --- | --- |
| `new AbortController()` | Constructor | Creates a new cancellation controller and linked signal. |
| `get signal(): AbortSignal` | Getter | Returns a cloneable handle to the linked `AbortSignal`. |
| `abort(reason?: string): void` | Method | Marks the signal aborted (default reason `"aborted"`) and wakes any tasks awaiting `untilAborted()`. |
| `[Symbol.dispose](): void` | Method | Releases the underlying signal handle at scope exit. |

### Class `AbortSignal`

| Member | Type | Description |
| --- | --- | --- |
| `get aborted(): boolean` | Getter | `true` once `controller.abort()` has been called. |
| `get reason(): string?` | Getter | Cancellation reason string, or `null` if not aborted. |
| `untilAborted(): Promise<void>` | Method | Resolves as soon as the signal is aborted (immediately if already aborted). |
| `[Symbol.dispose](): void` | Method | Releases the signal handle at scope exit. |

---

## Example

```ts
import { monotonicMs, sleep, AbortController, AbortSignal } from "std/time";

async function worker(signal: AbortSignal): Promise<void> {
  await signal.untilAborted();
  console.log(`stopped: ${signal.reason ?? "unknown"}`);
}

async function main(): Promise<void> {
  const start = monotonicMs();
  const controller = new AbortController();
  const task = worker(controller.signal);

  await sleep(10);
  controller.abort("shutdown");
  await task;

  const elapsed = monotonicMs() - start;
  console.log(`elapsed=${elapsed >= 0}`);
}
```

---

## See Also

- [Concurrency](../concurrency.md) — structured task lifetimes, `Promise.race`, and cancellation
- [`examples/job_scheduler.jt`](../../examples/job_scheduler.jt)
