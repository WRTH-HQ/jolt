[← `std/crypto`](crypto.md) · [`std` Index](README.md) · [`std/http` →](http.md)

# Module `std/fs`

```ts
import {
  readText,
  writeText,
  readBytes,
  writeBytes,
  exists,
  isFile,
  isDir,
  createDir,
  readDir,
  removeFile,
  removeDir,
  IoError,
} from "std/fs";
```

**Permission required for third-party dependencies:** `fs`

Cross-platform file and directory operations backed by native OS calls on Linux, macOS, Windows, Android, and iOS. Every fallible operation returns `Result<T, IoError>`.

---

## Error Type

### Class `IoError`

| Field | Type | Description |
| --- | --- | --- |
| `path` | `string` | Path that triggered the error. |
| `kind` | `"not-found" \| "denied" \| "not-text" \| "other"` | Structured error category. |
| `message` | `string` | Detailed error description. |

- `"not-found"`: File or directory does not exist (`ENOENT`).
- `"denied"`: Insufficient permissions (`EACCES` / `EPERM`).
- `"not-text"`: File contains invalid UTF-8 bytes when read via `readText`.
- `"other"`: Any other OS I/O error.

---

## Reading & Writing Files

| Signature | Description |
| --- | --- |
| `readText(path: string): Result<string, IoError>` | Reads the entire file at `path` and validates UTF-8. |
| `writeText(path: string, text: string): Result<void, IoError>` | Creates or truncates `path` and writes UTF-8 `text`. |
| `readBytes(path: string): Result<Bytes, IoError>` | Reads the raw bytes of the file at `path`. |
| `writeBytes(path: string, data: Bytes): Result<void, IoError>` | Creates or truncates `path` and writes raw `data`. |
| `removeFile(path: string): Result<void, IoError>` | Deletes the file at `path`. |

---

## Directories & Metadata

| Signature | Description |
| --- | --- |
| `exists(path: string): boolean` | Returns `true` if any filesystem entry exists at `path`. |
| `isFile(path: string): boolean` | Returns `true` if `path` exists and is a regular file. |
| `isDir(path: string): boolean` | Returns `true` if `path` exists and is a directory. |
| `createDir(path: string): Result<void, IoError>` | Creates directory `path` (succeeds if it already exists). |
| `readDir(path: string): Result<string[], IoError>` | Lists entry names in directory `path` (excluding `.` and `..`). |
| `removeDir(path: string): Result<void, IoError>` | Removes an empty directory at `path`. |

---

## Example

```ts
import {
  createDir,
  writeText,
  readText,
  readDir,
  removeFile,
  removeDir,
  IoError,
} from "std/fs";
import { join } from "std/path";

function main(): Result<void, IoError> {
  const dir = "/tmp/jolt-fs-guide";
  const file = join(dir, "note.txt");

  try createDir(dir);
  try writeText(file, "hello from jolt");

  const entries = try readDir(dir);
  for (const name of entries) {
    console.log(name);
  }

  const content = try readText(file);
  console.log(content);

  try removeFile(file);
  try removeDir(dir);
  return Ok();
}
```

---

## See Also

- [`std/path`](path.md) — cross-platform path joining and normalization
- [`std/io`](io.md) — standard streams and UTF-8 codecs
- [Error Handling](../errors.md) — `try` and `catch`
