# Module `std/log`

Structured, leveled logger writing timestamped text or JSON lines to `stderr`. Third-party dependencies require the `io` permission in `jolt.json`.

## Import

```ts
import { Log } from "std/log";
```

## Types & Enums

| Type | Values / Fields |
| --- | --- |
| `Log.Level` | Enum: `Log.Level.Debug`, `Log.Level.Info`, `Log.Level.Warn`, `Log.Level.Error`, `Log.Level.Off` |
| `Log.Field` | Structured key-value pair created via `Log.field(key, value)` |
| `Log.Options` | `{ level?: Log.Level?; format?: "text" \| "json"; name?: string }` (`level: null` reads `JOLT_LOG`, defaulting to `Log.Level.Info`; default `format` is `"text"`) |

## Functions & Methods

### `Log`

| Signature | Description |
| --- | --- |
| `Log.field(key: string, value: string): Log.Field` | Constructs a structured log field |
| `Log.parseLevel(text: string): Log.Level?` | Parses a level name (such as from `JOLT_LOG`) |

### `Log.Logger`

| Signature | Description |
| --- | --- |
| `new Log.Logger(options: Log.Options)` | Creates a logger writing to `stderr` (`ISO-8601 LEVEL [name] msg k=v` for `"text"`, newline-delimited JSON for `"json"`) |
| `withFields(fields: Log.Field[]): Log.Logger` | Returns a child logger attaching persistent fields to every entry |
| `debug(message: string, fields?: Log.Field[]): void` | Logs at `Log.Level.Debug` |
| `info(message: string, fields?: Log.Field[]): void` | Logs at `Log.Level.Info` |
| `warn(message: string, fields?: Log.Field[]): void` | Logs at `Log.Level.Warn` |
| `error(message: string, fields?: Log.Field[]): void` | Logs at `Log.Level.Error` |
| `log(level: Log.Level, message: string, fields?: Log.Field[]): void` | Logs at explicit `level` |
| `formatEntry(level: Log.Level, message: string, fields?: Log.Field[]): string` | Formats a log entry without writing to `stderr` |

## Example

```ts
import { Log } from "std/log";

function main(): void {
  const log = new Log.Logger({ level: Log.Level.Info, format: "json", name: "api" });
  const reqLog = log.withFields([Log.field("reqId", "42")]);
  reqLog.info("request completed", [Log.field("status", "200")]);
}
```
