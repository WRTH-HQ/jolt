[← `std/http`](http.md) · [`std` Index](README.md) · Next: [`std/json`](json.md)

# Module `std/io`

```ts
import {
  readLine,
  readAll,
  readAllBytes,
  writeStdout,
  writeStderr,
  TextEncoder,
  TextDecoder,
  IoError,
  Utf8Error,
} from "std/io";
```

`std/io` handles standard input, output, and error streams alongside UTF-8 conversion between `string` and `Bytes` (`u8[]`). Stream errors are reported through `IoError` (`kind: "eof" | "broken-pipe" | "not-text" | "other"`, `message: string`), and invalid UTF-8 decoding produces `Utf8Error` (`message: string`).

## Standard streams

Use `readLine(): Result<string?, IoError>` to read a single line from standard input with trailing `\n` or `\r\n` stripped; it returns `Ok(null)` once standard input reaches end-of-file. When piping entire inputs into a CLI tool, `readAll(): Result<string, IoError>` reads standard input to EOF as validated UTF-8 text, while `readAllBytes(): Result<Bytes, IoError>` preserves raw binary bytes.

Unlike `console.log`, which appends a newline and formats values, `writeStdout(text: string): Result<void, IoError>` and `writeStderr(text: string): Result<void, IoError>` write UTF-8 text verbatim to stdout and stderr.

## UTF-8 encoding and decoding

Because Jolt strings are guaranteed valid UTF-8 and are not indexed by raw byte offsets, converting to `Bytes` is the standard way to inspect or transform raw bytes. `TextEncoder.encode(text: string): Bytes` copies a string's UTF-8 bytes into a mutable `Bytes` buffer, and `TextDecoder.decode(bytes: Bytes): Result<string, Utf8Error>` validates UTF-8 and constructs a `string` from raw bytes.

```ts
import { TextEncoder, TextDecoder, writeStdout, IoError, Utf8Error } from "std/io";

function main(): Result<void, IoError | Utf8Error> {
  const bytes = TextEncoder.encode("Jolt UTF-8\n");
  const text = try TextDecoder.decode(bytes);
  try writeStdout(text);
  return Ok();
}
```

See [`std/fs`](fs.md) for file I/O and [`std/crypto`](crypto.md) for Hex and Base64 encoding of `Bytes`.
