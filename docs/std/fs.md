[← `std/crypto`](crypto.md) · [`std` Index](README.md) · Next: [`std/http`](http.md)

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

`std/fs` provides filesystem operations backed directly by native POSIX and Win32 calls. Third-party dependencies require the `fs` permission in `jolt.json` to import this module.

Every operation that can fail returns `Result<T, IoError>`. `IoError` exposes three fields: `path: string` (the path passed to the call), `kind: "not-found" | "denied" | "not-text" | "other"`, and `message: string`. When reading UTF-8 text via `readText`, invalid byte sequences produce `kind === "not-text"`.

## Reading and writing files

`readText(path: string): Result<string, IoError>` reads the entire file into memory and validates UTF-8. Use `readBytes(path: string): Result<Bytes, IoError>` for binary data or files whose encoding is not UTF-8.

`writeText(path: string, text: string): Result<void, IoError>` and `writeBytes(path: string, data: Bytes): Result<void, IoError>` create the file if it does not exist, or truncate and overwrite it if it does. `removeFile(path: string): Result<void, IoError>` unlinks a single file.

## Directories and metadata

Query filesystem state without failing using `exists(path: string): boolean`, `isFile(path: string): boolean`, and `isDir(path: string): boolean`. These predicates return `false` when the path does not exist or cannot be stat'd.

`createDir(path: string): Result<void, IoError>` creates a directory (succeeding if it already exists). `readDir(path: string): Result<string[], IoError>` returns the entry names inside `path`, omitting `.` and `..`. `removeDir(path: string): Result<void, IoError>` removes an empty directory.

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

Combine `std/fs` with [`std/path`](path.md) for portable path handling across POSIX and Windows. For error handling patterns with `try` and `catch`, see [Errors](../errors.md).
