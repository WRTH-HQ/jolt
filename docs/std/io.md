[← `std/http`](http.md) · [`std` Index](README.md) · [`std/json` →](json.md)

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

Standard input/output stream operations and UTF-8 conversion between `string` and `Bytes` (`u8[]`).

---

## Error Types

### Class `IoError`

| Field | Type | Description |
| --- | --- | --- |
| `kind` | `"eof" \| "broken-pipe" \| "not-text" \| "other"` | Failure classification. |
| `message` | `string` | Human-readable details. |

### Class `Utf8Error`

| Field | Type | Description |
| --- | --- | --- |
| `message` | `string` | Explanation of the invalid UTF-8 byte sequence. |

---

## Standard Streams

| Signature | Description |
| --- | --- |
| `readLine(): Result<string?, IoError>` | Reads one line from `stdin` (stripping trailing `\n` / `\r\n`). Returns `Ok(null)` on EOF. |
| `readAll(): Result<string, IoError>` | Reads all remaining bytes from `stdin` and validates UTF-8. |
| `readAllBytes(): Result<Bytes, IoError>` | Reads all remaining raw bytes from `stdin`. |
| `writeStdout(text: string): Result<void, IoError>` | Writes UTF-8 `text` directly to `stdout` without an automatic newline. |
| `writeStderr(text: string): Result<void, IoError>` | Writes UTF-8 `text` directly to `stderr` without an automatic newline. |

---

## UTF-8 Codecs

### Class `TextEncoder`

| Signature | Description |
| --- | --- |
| `TextEncoder.encode(text: string): Bytes` | Encodes a UTF-8 `string` into a `Bytes` (`u8[]`) buffer. |

### Class `TextDecoder`

| Signature | Description |
| --- | --- |
| `TextDecoder.decode(bytes: Bytes): Result<string, Utf8Error>` | Validates UTF-8 and decodes `bytes` into a `string`. |

---

## Example

```ts
import { TextEncoder, TextDecoder, writeStdout, IoError, Utf8Error } from "std/io";

function main(): Result<void, IoError | Utf8Error> {
  const bytes = TextEncoder.encode("Jolt UTF-8\n");
  const text = try TextDecoder.decode(bytes);
  try writeStdout(text);
  return Ok();
}
```

---

## See Also

- [`std/fs`](fs.md) — reading and writing files
- [`std/crypto`](crypto.md) — Hex and Base64 codecs for `Bytes`
