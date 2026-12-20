[← `std/json`](json.md) · [`std` Index](README.md) · Next: [`std/math`](math.md)

# Module `std/log`

```ts
import { LogField, LogLevel, LogOptions, Logger, field, parseLogLevel } from "std/log";
```

`std/log` provides a structured, leveled logger writing timestamped text or JSON lines to `stderr`. Third-party dependencies require the `io` permission in `jolt.json` to import this module.

## Levels and formatting

`LogLevel` defines `Debug`, `Info`, `Warn`, `Error`, and `Off`. When `options.level` is `null`, `new Logger(options)` reads the `JOLT_LOG` environment variable (parsed via `parseLogLevel`) and defaults to `LogLevel.Info`.

- Set `format: "text"` (default) for human-readable `ISO-8601 LEVEL [name] message key=value` lines, or `format: "json"` for newline-delimited JSON logs.
- Call `withFields(fields: LogField[]): Logger` to create a child logger that attaches persistent structured context fields (such as request IDs) to every log entry.
- Use `debug`, `info`, `warn`, `error`, or `log(level, message, fields)` to emit entries, or `formatEntry` to render an entry string without writing to `stderr`.

```ts
import { LogLevel, Logger, field } from "std/log";

function main(): void {
  const log = new Logger({ level: LogLevel.Info, format: "json", name: "api" });
  const reqLog = log.withFields([field("reqId", "42")]);
  reqLog.info("request completed", [field("status", "200")]);
}
```
