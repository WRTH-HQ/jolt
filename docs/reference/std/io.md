# Module `std/io`

Standard streams (`Stdin`, `Stdout`, `Stderr`), composable `Reader`/`Writer` interfaces (`Io`, `ByteBuffer`), and UTF-8 conversion (`Utf8`). Third-party dependencies require the `io` permission in `jolt.json` for standard streams.

## Import

```ts
import {
  ByteBuffer,
  Io,
  IoError,
  Reader,
  Stderr,
  Stdin,
  Stdout,
  Utf8,
  Utf8Error,
  Writer,
} from "std/io";
```

## Types, Interfaces & Errors

| Type | Definition / Fields |
| --- | --- |
| `IoError` | Implements `Error`; shared with [`std/fs`](fs.md). Fields: `kind: "eof" \| "broken-pipe" \| "not-found" \| "denied" \| "not-text" \| "other"`, `message: string`, `path: string` |
| `Utf8Error` | Implements `Error` (`message: string`); returned when decoding invalid UTF-8 bytes |
| `Reader` | `interface Reader { read(mut this, maxBytes: number): Result<Bytes, IoError>; }` (implemented by `File` and `ByteBuffer`) |
| `Writer` | `interface Writer { write(mut this, data: Bytes): Result<void, IoError>; }` (implemented by `File` and `ByteBuffer`) |

## Functions & Methods

### Standard streams (`Stdin`, `Stdout`, `Stderr`)

| Signature | Description |
| --- | --- |
| `Stdin.readLine(): Result<string?, IoError>` | Reads one line stripping trailing `\n` or `\r\n`; returns `Ok(null)` at EOF |
| `Stdin.readAll(): Result<string, IoError>` | Reads stdin to EOF as validated UTF-8 text |
| `Stdin.readAllBytes(): Result<Bytes, IoError>` | Reads stdin to EOF as raw bytes |
| `Stdout.write(text: string): Result<void, IoError>` | Writes UTF-8 text verbatim to stdout (no added newline) |
| `Stderr.write(text: string): Result<void, IoError>` | Writes UTF-8 text verbatim to stderr (no added newline) |

### `Io` utilities

| Signature | Description |
| --- | --- |
| `Io.copy(mut dst: Writer, mut src: Reader, chunkSize: number = 16384): Result<number, IoError>` | Streams all bytes from `src` to `dst`, returning total bytes copied |
| `Io.readAll(mut src: Reader): Result<Bytes, IoError>` | Drains `src` into `Bytes` |
| `Io.readText(mut src: Reader): Result<string, IoError>` | Drains `src` and validates UTF-8 text |
| `Io.readLines(mut src: Reader): Result<string[], IoError>` | Drains `src` and splits into lines with `\r\n` and `\n` stripped |

### `ByteBuffer`

In-memory stream implementing both `Reader` and `Writer`:

| Signature | Description |
| --- | --- |
| `new ByteBuffer()` | Creates an empty buffer |
| `ByteBuffer.fromBytes(bytes: Bytes): ByteBuffer` | Creates a buffer initialized with `bytes` |
| `ByteBuffer.fromText(text: string): ByteBuffer` | Creates a buffer initialized with UTF-8 bytes of `text` |
| `read(maxBytes: number): Result<Bytes, IoError>` | Reads up to `maxBytes` from current cursor |
| `write(data: Bytes): Result<void, IoError>` | Appends bytes |
| `writeText(text: string): Result<void, IoError>` | Appends UTF-8 text |
| `length`, `remaining` | Total buffered byte length and unread byte count |
| `rewind(): void`, `clear(): void` | Resets read cursor to `0`, or clears all bytes |
| `toBytes(): Bytes`, `toText(): Result<string, Utf8Error>` | Exports buffer contents as `Bytes` or validated UTF-8 `string` |

### `Utf8`

| Signature | Description |
| --- | --- |
| `Utf8.encode(text: string): Bytes` | Copies string's UTF-8 bytes into a mutable `Bytes` buffer |
| `Utf8.decode(bytes: Bytes): Result<string, Utf8Error>` | Validates UTF-8 and returns a `string` |

## Example

```ts
import { ByteBuffer, Io, Stdout, Utf8 } from "std/io";

function main(): Result<void, Error> {
  const src = ByteBuffer.fromText("alpha\nbeta\n");
  const dst = new ByteBuffer();
  const _n = try Io.copy(dst, src);
  const lines = try Io.readLines(dst);

  const bytes = Utf8.encode(`${lines.join(", ")}\n`);
  const text = try Utf8.decode(bytes);
  try Stdout.write(text);
  return Ok();
}
```
