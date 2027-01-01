# Module `std/time`

Wall-clock and monotonic clocks, async timers, deadlines, UTC `Time.DateTime`, IANA `Time.Zone` / `Time.Zoned`, and cooperative cancellation (`Abort.Controller`, `Abort.Signal`). No dependency permission required.

## Import

```ts
import { Abort, DateTimeError, Time, TimeoutError } from "std/time";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `TimeoutError` | Implements `Error`; returned by `Time.timeout` when the deadline expires |
| `DateTimeError` | Implements `Error`; returned by `Time.DateTime.fromUtc`, `Time.DateTime.parse`, `Time.Zoned.fromLocal`, and timezone lookups |
| `Time.Offset` | Timezone offset details (`offsetSeconds`, `offsetMinutes`, `isDst`, `abbreviation`) |

## `Time` namespace

### Clocks & timers

| Signature | Description |
| --- | --- |
| `Time.nowMs(): number` | Current Unix epoch wall-clock timestamp in milliseconds |
| `Time.monotonicMs(): number` | Monotonic clock in milliseconds (never jumps backward; use for durations) |
| `Time.sleep(milliseconds: number): Promise<void>` | Non-blocking async delay (`Time.sleep(0)` yields to other ready tasks) |
| `Time.timeout<T>(milliseconds: number, task: Promise<T>): Promise<Result<T, TimeoutError>>` | Races `task` against deadline; cancels `task` on expiration |

### `Time.DateTime` (UTC)

Fields: `year`, `month` (1..12), `day` (1..31), `hour` (0..23), `minute` (0..59), `second` (0..59), `millisecond` (0..999).

| Category | Members |
| --- | --- |
| Construction | `Time.DateTime.now()`, `Time.DateTime.fromMs(ms)`, `Time.DateTime.fromSeconds(sec)`, `Time.DateTime.fromUtc(y, m, d, h = 0, min = 0, s = 0, ms = 0): Result<Time.DateTime, DateTimeError>`, `Time.DateTime.parse(text): Result<Time.DateTime, DateTimeError>` (RFC 3339 with `Z` or `±HH:MM`) |
| Formatting | `toIso()` (RFC 3339 UTC), `toIsoMs()` (always with ms), `toHttpDate()` (RFC 9110 IMF-fixdate) |
| Inspection & arithmetic | `toMs()`, `toSeconds()`, `weekday()` (`0` = Sunday), `dayOfYear()` (1..366), `startOfDay()`, `addMs`, `addSeconds`, `addDays`, `addMonths`, `addYears`, `inZone(tz): Time.Zoned` |
| Calendar helpers | `Time.DateTime.isLeapYear(year)`, `Time.DateTime.daysInMonth(year, month)` |

### `Time.Zone` and `Time.Zoned`

| Type | Members |
| --- | --- |
| `Time.Zone` | Constructors: `Time.Zone.utc()`, `Time.Zone.fixed(offsetMinutes, name?): Result<Time.Zone, DateTimeError>`, `Time.Zone.local()`, `Time.Zone.named(ianaName): Result<Time.Zone, DateTimeError>` (reads system IANA TZif v2/v3 from `$TZDIR` or `/usr/share/zoneinfo/` with POSIX TZ fallback). Instance: `name`, `offsetAt(utcSeconds): Time.Offset`, `offsetSecondsAt(utcSeconds)`, `offsetMinutesAt(utcSeconds)`, `isDstAt(utcSeconds)`, `abbreviationAt(utcSeconds)` |
| `Time.Zoned` | Constructors: `Time.Zoned.now(tz)`, `Time.Zoned.fromMs(utcMs, tz)`, `Time.Zoned.fromUtc(dt, tz)`, `Time.Zoned.fromLocal(tz, y, m, d, h = 0, min = 0, s = 0, ms = 0): Result<Time.Zoned, DateTimeError>`. Fields: `year`, `month`, `day`, `hour`, `minute`, `second`, `millisecond`, `offsetSeconds`, `offsetMinutes`, `isDst`, `abbreviation`, `timeZoneName`. Methods: `toIso()` (`±HH:MM`), `toIsoZoned()` (`±HH:MM[Zone/Name]`), `toUtc(): Time.DateTime`, `toMs()`, `toSeconds()`, `weekday()`, `dayOfYear()`, `startOfDay()`, `inZone(tz)`, `addMs`, `addSeconds`, `addDays`, `addMonths`, `addYears` |

## `Abort` namespace

Both `Abort.Controller` and `Abort.Signal` implement `[Symbol.dispose]()` to release their underlying handle on scope exit:

| Type | Members |
| --- | --- |
| `Abort.Controller` | `new Abort.Controller()`, `signal: Abort.Signal`, `abort(reason: string = "aborted"): void` |
| `Abort.Signal` | `aborted: boolean`, `reason: string?`, `untilAborted(): Promise<void>` |

## Example

```ts
import { Abort, Time } from "std/time";

async function worker(signal: Abort.Signal): Promise<void> {
  await signal.untilAborted();
  console.log(`stopped: ${signal.reason ?? "unknown"}`);
}

async function main(): Promise<void> {
  const start = Time.monotonicMs();
  const stamp = Time.DateTime.now().toIso();
  const controller = new Abort.Controller();
  const task = worker(controller.signal);

  await Time.sleep(10);
  controller.abort("shutdown");
  await task;

  const elapsed = Time.monotonicMs() - start;
  console.log(`stamp=${stamp} elapsed=${elapsed >= 0}`);
}
```
