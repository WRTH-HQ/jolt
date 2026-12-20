[← `std/crypto`](crypto.md) · [`std` Index](README.md) · Next: [`std/http`](http.md)

# Module `std/fs`

```ts
import {
  File,
  FileInfo,
  IoError,
  Symlink,
  appendBytes,
  appendText,
  copyFile,
  createDir,
  createTempDir,
  exists,
  isDir,
  isFile,
  readBytes,
  readDir,
  readText,
  removeDir,
  removeFile,
  rename,
  stat,
  walk,
  writeBytes,
  writeText,
} from "std/fs";
```

`std/fs` provides filesystem operations backed directly by native POSIX and Win32 calls. Third-party dependencies require the `fs` permission in `jolt.json` to import this module.

Every operation that can fail returns `Result<T, IoError>`. `IoError` is shared with [`std/io`](io.md) and exposes `path: string`, `kind: "eof" | "broken-pipe" | "not-found" | "denied" | "not-text" | "other"`, and `message: string`. When reading UTF-8 text via `readText`, invalid byte sequences produce `kind === "not-text"`.

## Reading and writing files

`readText(path: string): Result<string, IoError>` reads the entire file into memory and validates UTF-8. Use `readBytes(path: string): Result<Bytes, IoError>` for binary data or files whose encoding is not UTF-8.

`writeText(path: string, text: string): Result<void, IoError>` and `writeBytes(path: string, data: Bytes): Result<void, IoError>` create the file if it does not exist, or truncate and overwrite it if it does. To append without truncating, use `appendText` or `appendBytes`.

`copyFile(fromPath: string, toPath: string): Result<void, IoError>` copies a file in 16 KiB chunks so large files do not have to fit in memory. `rename(fromPath: string, toPath: string): Result<void, IoError>` moves or atomically replaces a file, and `removeFile(path: string): Result<void, IoError>` unlinks a single file.

## Streaming with `File`

When working with large files, append-only logs, or random-access binary formats, open a `File` handle with `File.open(path, mode = "r")`, where `mode` is `"r"` (read-only), `"w"` (create or truncate for writing, also available as `File.create(path)`), `"a"` (append at end), or `"rw"` (read and write without truncating). Change file permissions with `File.chmod(path: string, mode: number): Result<void, IoError>` (for example `0o755` or `0o600`).

`File` implements [`Reader` and `Writer`](io.md) and exposes `read(maxBytes: number): Result<Bytes, IoError>` (returning an empty buffer at end of file), `readAll(): Result<Bytes, IoError>`, `write(data: Bytes): Result<void, IoError>`, `writeText(text: string): Result<void, IoError>`, `seek(offset: number, whence?: "start" | "current" | "end"): Result<number, IoError>`, `flush(): Result<void, IoError>`, and `close(): void`. Because `File` implements `[Symbol.dispose]()`, its file descriptor closes automatically when the handle goes out of scope.

## Directories, symlinks, and metadata

Query filesystem state without failing using `exists(path: string): boolean`, `isFile(path: string): boolean`, and `isDir(path: string): boolean`. For size, permissions, and modification time, call `stat(path: string): Result<FileInfo, IoError>`, where `FileInfo` carries `size: number`, `isFile: boolean`, `isDir: boolean`, `modifiedMs: number`, `isSymlink: boolean`, and `mode: number`.

Use `Symlink.create(target: string, linkPath: string): Result<void, IoError>` to create a symbolic link, `Symlink.read(linkPath: string): Result<string, IoError>` to read its target path, and `Symlink.stat(linkPath: string): Result<FileInfo, IoError>` to inspect the link itself without following it (`lstat`).

`createDir(path: string): Result<void, IoError>` creates a directory along with any missing parent directories, succeeding if it already exists. `createTempDir(prefix = "jolt-"): Result<string, IoError>` creates a unique temporary directory under the OS temp folder. `readDir(path: string): Result<string[], IoError>` returns the sorted entry names inside `path`, omitting `.` and `..`. `walk(path: string): Result<string[], IoError>` recursively collects all file paths under `path` in sorted order. `removeDir(path: string): Result<void, IoError>` removes a directory and its contents recursively without following directory symlinks.

```ts
import {
  File,
  IoError,
  appendText,
  createDir,
  readText,
  removeDir,
  stat,
  writeText,
} from "std/fs";
import { join } from "std/path";

function main(): Result<void, IoError> {
  const dir = "/tmp/jolt-fs-guide";
  const file = join(dir, "note.txt");

  try createDir(dir);
  try writeText(file, "hello from jolt\n");
  try appendText(file, "second line\n");

  const info = try stat(file);
  console.log(info.size);

  {
    const handle = try File.open(file);
    const firstChunk = try handle.read(5);
    console.log(firstChunk.length);
  }

  console.log(try readText(file));
  try removeDir(dir);
  return Ok();
}
```

Combine `std/fs` with [`std/path`](path.md) for portable path handling across POSIX and Windows. For error handling patterns with `try` and `catch`, see [Errors](../errors.md).
