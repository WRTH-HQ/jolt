[← `std/http`](http.md) · [`std` Index](README.md) · Next: [`std/json`](json.md)

# Module `std/io`

```ts
import {
  ByteBuffer,
  Io,
  IoError,
  Reader,
  Utf8,
  Utf8Error,
  Writer,
  readAll,
  readAllBytes,
  readLine,
  writeStderr,
  writeStdout,
} from "std/io";
```

`std/io` handles standard input, output, and error streams, composable `Reader` and `Writer` interfaces (`Io`, `ByteBuffer`), and UTF-8 conversion between `string` and `Bytes` (`u8[]`). Stream and filesystem errors share one `IoError` class (`kind: "eof" | "broken-pipe" | "not-found" | "denied" | "not-text" | "other"`, `message: string`, `path: string`), and invalid UTF-8 decoding produces `Utf8Error` (`message: string`).

## Standard streams

Use `readLine(): Result<string?, IoError>` to read a single line from standard input with trailing `\n` or `\r\n` stripped; it returns `Ok(null)` once standard input reaches end-of-file. When piping entire inputs into a CLI tool, `readAll(): Result<string, IoError>` reads standard input to EOF as validated UTF-8 text, while `readAllBytes(): Result<Bytes, IoError>` preserves raw binary bytes.

Unlike `console.log`, which appends a newline and formats values, `writeStdout(text: string): Result<void, IoError>` and `writeStderr(text: string): Result<void, IoError>` write UTF-8 text verbatim to stdout and stderr.

## Composable I/O (`Reader`, `Writer`, `Io`, `ByteBuffer`)

`Reader` (`read(mut this, maxBytes: number): Result<Bytes, IoError>`) and `Writer` (`write(mut this, data: Bytes): Result<void, IoError>`) are implemented by `File` in [`std/fs`](fs.md) and by `ByteBuffer` for in-memory byte streams.

Use `Io.copy(dst, src, chunkSize = 16384): Result<number, IoError>` to stream bytes from any `Reader` into any `Writer`, `Io.readAll(src)` to drain a `Reader` into `Bytes`, `Io.readText(src)` to drain and validate UTF-8 text, and `Io.readLines(src)` to split into lines with `\r\n` and `\n` stripped. `ByteBuffer` supports `ByteBuffer.fromBytes(bytes)`, `ByteBuffer.fromText(text)`, `read`, `write`, `writeText`, `length`, `remaining`, `rewind`, `clear`, `toBytes`, and `toText`.

## UTF-8 encoding and decoding

Because Jolt strings are guaranteed valid UTF-8 and are not indexed by raw byte offsets, converting to `Bytes` is the standard way to inspect or transform raw bytes. `Utf8.encode(text: string): Bytes` copies a string's UTF-8 bytes into a mutable `Bytes` buffer, and `Utf8.decode(bytes: Bytes): Result<string, Utf8Error>` validates UTF-8 and constructs a `string` from raw bytes.

```ts
import { ByteBuffer, Io, IoError, Utf8, Utf8Error, writeStdout } from "std/io";

function main(): Result<void, IoError | Utf8Error> {
  const src = ByteBuffer.fromText("alpha\nbeta\n");
  const dst = new ByteBuffer();
  const _n = try Io.copy(dst, src);
  const lines = try Io.readLines(dst);

  const bytes = Utf8.encode(`${lines.join(", ")}\n`);
  const text = try Utf8.decode(bytes);
  try writeStdout(text);
  return Ok();
}
```

See [`std/fs`](fs.md) for file I/O and [`std/crypto`](crypto.md) for Hex and Base64 encoding of `Bytes`.
