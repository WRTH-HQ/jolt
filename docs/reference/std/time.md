# Module `std/time`

Wall-clock and monotonic clocks, async timers, deadlines, UTC `DateTime`, IANA `TimeZone` / `ZonedDateTime`, and cooperative cancellation (`AbortController`, `AbortSignal`). No dependency permission required.

## Import

```ts
import {
  AbortController,
  AbortSignal,
  DateTime,
  DateTimeError,
  Time,
  TimeZone,
  TimeoutError,
  ZoneOffset,
  ZonedDateTime,
} from "std/time";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `TimeoutError` | Implements `Error`; returned by `Time.timeout` when the deadline expires |
| `DateTimeError` | Implements `Error`; returned by `DateTime.fromUtc`, `DateTime.parse`, and timezone lookups |
| `ZoneOffset` | Timezone offset details (`offsetSeconds`, `offsetMinutes`, `isDst`, `abbreviation`) |

## Functions & Methods

### `Time` namespace

| Signature | Description |
| --- | --- |
| `Time.nowMs(): number` | Current Unix epoch wall-clock timestamp in milliseconds |
| `Time.monotonicMs(): number` | Monotonic clock in milliseconds (never jumps backward; use for durations) |
| `Time.sleep(milliseconds: number): Promise<void>` | Non-blocking async delay (`Time.sleep(0)` yields to other ready tasks) |
| `Time.timeout<T>(milliseconds: number, task: Promise<T>): Promise<Result<T, TimeoutError>>` | Races `task` against deadline; cancels `task` on expiration |

### `DateTime` (UTC)

Fields: `year`, `month` (1..12), `day` (1..31), `hour` (0..23), `minute` (0..59), `second` (0..59), `millisecond` (0..999).

| Category | Members |
| --- | --- |
| Construction | `DateTime.now()`, `DateTime.fromMs(ms)`, `DateTime.fromSeconds(sec)`, `DateTime.fromUtc(y, m, d, h = 0, min = 0, s = 0, ms = 0): Result<DateTime, DateTimeError>`, `DateTime.parse(text): Result<DateTime, DateTimeError>` (RFC 3339 with `Z` or `±HH:MM`) |
| Formatting | `toIso()` (RFC 3339 UTC), `toIsoMs()` (always with ms), `toHttpDate()` (RFC 9110 IMF-fixdate) |
| Inspection & arithmetic | `toMs()`, `toSeconds()`, `weekday()` (`0` = Sunday), `dayOfYear()` (1..366), `startOfDay()`, `addMs`, `addSeconds`, `addDays`, `addMonths`, `addYears`, `inZone(tz): ZonedDateTime` |
| Calendar helpers | `DateTime.isLeapYear(year)`, `DateTime.daysInMonth(year, month)` |

### `TimeZone` and `ZonedDateTime`

| Type | Members |
| --- | --- |
| `TimeZone` | Constructors: `TimeZone.utc()`, `TimeZone.fixed(offsetMinutes, name?): Result<TimeZone, DateTimeError>`, `TimeZone.local()`, `TimeZone.named(ianaName): Result<TimeZone, DateTimeError>` (reads system IANA TZif v2/v3 from `$TZDIR` or `/usr/share/zoneinfo/` with POSIX TZ fallback). Instance: `name`, `offsetAt(utcSeconds): ZoneOffset`, `offsetSecondsAt(utcSeconds)`, `offsetMinutesAt(utcSeconds)`, `isDstAt(utcSeconds)`, `abbreviationAt(utcSeconds)` |
| `ZonedDateTime` | Constructors: `ZonedDateTime.now(tz)`, `ZonedDateTime.fromMs(utcMs, tz)`, `ZonedDateTime.fromUtc(dt, tz)`, `ZonedDateTime.fromLocal(tz, y, m, d, h = 0, min = 0, s = 0, ms = 0): Result<ZonedDateTime, DateTimeError>`. Fields: `year`, `month`, `day`, `hour`, `minute`, `second`, `millisecond`, `offsetSeconds`, `offsetMinutes`, `isDst`, `abbreviation`, `timeZoneName`. Methods: `toIso()` (`±HH:MM`), `toIsoZoned()` (`±HH:MM[Zone/Name]`), `toUtc(): DateTime`, `toMs()`, `toSeconds()`, `weekday()`, `dayOfYear()`, `startOfDay()`, `inZone(tz)`, `addMs`, `addSeconds`, `addDays`, `addMonths`, `addYears` |

### `AbortController` and `AbortSignal`

Both implement `[Symbol.dispose]()` to release their underlying handle on scope exit:

| Type | Members |
| --- | --- |
| `AbortController` | `new AbortController()`, `signal: AbortSignal`, `abort(reason: string = "aborted"): void` |
| `AbortSignal` | `aborted: boolean`, `reason: string?`, `untilAborted(): Promise<void>` |

## Example

```ts
import { AbortController, AbortSignal, DateTime, Time } from "std/time";

async function worker(signal: AbortSignal): Promise<void> {
  await signal.untilAborted();
  console.log(`stopped: ${signal.reason ?? "unknown"}`);
}

async function main(): Promise<void> {
  const start = Time.monotonicMs();
  const stamp = DateTime.now().toIso();
  const controller = new AbortController();
  const task = worker(controller.signal);

  await Time.sleep(10);
  controller.abort("shutdown");
  await task;

  const elapsed = Time.monotonicMs() - start;
  console.log(`stamp=${stamp} elapsed=${elapsed >= 0}`);
}
```
