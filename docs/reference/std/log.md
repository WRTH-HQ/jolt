# Module `std/log`

Structured, leveled logger writing timestamped text or JSON lines to `stderr`. Third-party dependencies require the `io` permission in `jolt.json`.

## Import

```ts
import { Log, LogField, LogLevel, LogOptions, Logger } from "std/log";
```

## Types & Enums

| Type | Values / Fields |
| --- | --- |
| `LogLevel` | Enum: `LogLevel.Debug`, `LogLevel.Info`, `LogLevel.Warn`, `LogLevel.Error`, `LogLevel.Off` |
| `LogField` | Structured key-value pair created via `Log.field(key, value)` |
| `LogOptions` | `{ level?: LogLevel?; format?: "text" \| "json"; name?: string }` (`level: null` reads `JOLT_LOG`, defaulting to `LogLevel.Info`; default `format` is `"text"`) |

## Functions & Methods

### `Log`

| Signature | Description |
| --- | --- |
| `Log.field(key: string, value: string): LogField` | Constructs a structured log field |
| `Log.parseLevel(text: string): LogLevel?` | Parses a level name (such as from `JOLT_LOG`) |

### `Logger`

| Signature | Description |
| --- | --- |
| `new Logger(options: LogOptions)` | Creates a logger writing to `stderr` (`ISO-8601 LEVEL [name] msg k=v` for `"text"`, newline-delimited JSON for `"json"`) |
| `withFields(fields: LogField[]): Logger` | Returns a child logger attaching persistent fields to every entry |
| `debug(message: string, fields?: LogField[]): void` | Logs at `LogLevel.Debug` |
| `info(message: string, fields?: LogField[]): void` | Logs at `LogLevel.Info` |
| `warn(message: string, fields?: LogField[]): void` | Logs at `LogLevel.Warn` |
| `error(message: string, fields?: LogField[]): void` | Logs at `LogLevel.Error` |
| `log(level: LogLevel, message: string, fields?: LogField[]): void` | Logs at explicit `level` |
| `formatEntry(level: LogLevel, message: string, fields?: LogField[]): string` | Formats a log entry without writing to `stderr` |

## Example

```ts
import { Log, LogLevel, Logger } from "std/log";

function main(): void {
  const log = new Logger({ level: LogLevel.Info, format: "json", name: "api" });
  const reqLog = log.withFields([Log.field("reqId", "42")]);
  reqLog.info("request completed", [Log.field("status", "200")]);
}
```
