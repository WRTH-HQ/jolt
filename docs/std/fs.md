# Module `std/fs`

```ts
import { File, FileInfo, Fs, Symlink } from "std/fs";
```

`std/fs` provides filesystem operations backed directly by native POSIX and Win32 calls. Third-party dependencies require the `fs` permission in `jolt.json` to import this module.

Every operation that can fail returns `Result<T, IoError>`. `IoError` is shared with [`std/io`](io.md) and exposes `path: string`, `kind: "eof" | "broken-pipe" | "not-found" | "denied" | "not-text" | "other"`, and `message: string`. When reading UTF-8 text via `Fs.readText`, invalid byte sequences produce `kind === "not-text"`.

## Reading and writing files

`Fs.readText(path: string): Result<string, IoError>` reads the entire file into memory and validates UTF-8. Use `Fs.readBytes(path: string): Result<Bytes, IoError>` for binary data or files whose encoding is not UTF-8.

`Fs.writeText(path: string, text: string): Result<void, IoError>` and `Fs.writeBytes(path: string, data: Bytes): Result<void, IoError>` create the file if it does not exist, or truncate and overwrite it if it does. To append without truncating, use `Fs.appendText` or `Fs.appendBytes`.

`Fs.copy(fromPath: string, toPath: string): Result<void, IoError>` copies a file in 16 KiB chunks so large files do not have to fit in memory. `Fs.rename(fromPath: string, toPath: string): Result<void, IoError>` moves or atomically replaces a file, and `Fs.remove(path: string): Result<void, IoError>` unlinks a single file.

## Streaming with `File`

When working with large files, append-only logs, or random-access binary formats, open a `File` handle with `File.open(path, mode = "r")`, where `mode` is `"r"` (read-only), `"w"` (create or truncate for writing, also available as `File.create(path)`), `"a"` (append at end), or `"rw"` (read and write without truncating). Change file permissions with `File.chmod(path: string, mode: number): Result<void, IoError>` (for example `0o755` or `0o600`).

`File` implements [`Reader` and `Writer`](io.md) and exposes `read(maxBytes: number): Result<Bytes, IoError>` (returning an empty buffer at end of file), `readAll(): Result<Bytes, IoError>`, `write(data: Bytes): Result<void, IoError>`, `writeText(text: string): Result<void, IoError>`, `seek(offset: number, whence?: "start" | "current" | "end"): Result<number, IoError>`, `flush(): Result<void, IoError>`, and `close(): void`. To close early and enforce at compile time that the handle cannot be used afterwards, call `File.close(file)` (which moves `file` into an `own` parameter so any later access fails with `used-after-move`). Because `File` implements `[Symbol.dispose]()`, its file descriptor also closes automatically when the handle goes out of scope. On Linux, large reads and writes (`>= 64 KiB`) transparently use batched `io_uring` transfers with automatic POSIX fallback.

## Directories, symlinks, and metadata

Query filesystem state without failing using `Fs.exists(path: string): boolean`, `Fs.isFile(path: string): boolean`, and `Fs.isDir(path: string): boolean`. For size, permissions, and modification time, call `Fs.stat(path: string): Result<FileInfo, IoError>`, where `FileInfo` carries `size: number`, `isFile: boolean`, `isDir: boolean`, `modifiedMs: number`, `isSymlink: boolean`, and `mode: number`.

Use `Symlink.create(target: string, linkPath: string): Result<void, IoError>` to create a symbolic link, `Symlink.read(linkPath: string): Result<string, IoError>` to read its target path, and `Symlink.stat(linkPath: string): Result<FileInfo, IoError>` to inspect the link itself without following it (`lstat`).

`Fs.createDir(path: string): Result<void, IoError>` creates a directory along with any missing parent directories, succeeding if it already exists. `Fs.createTempDir(prefix = "jolt-"): Result<string, IoError>` creates a unique temporary directory under the OS temp folder. `Fs.readDir(path: string): Result<string[], IoError>` returns the sorted entry names inside `path`, omitting `.` and `..`. `Fs.walk(path: string): Result<string[], IoError>` recursively collects all file paths under `path` in sorted order. `Fs.removeDir(path: string): Result<void, IoError>` removes a directory and its contents recursively without following directory symlinks.

```ts
import { File, Fs } from "std/fs";
import { Path } from "std/path";

function main(): Result<void, Error> {
  const dir = "/tmp/jolt-fs-guide";
  const file = Path.join(dir, "note.txt");

  try Fs.createDir(dir);
  try Fs.writeText(file, "hello from jolt\n");
  try Fs.appendText(file, "second line\n");

  const info = try Fs.stat(file);
  console.log(info.size);

  {
    const handle = try File.open(file);
    const firstChunk = try handle.read(5);
    console.log(firstChunk.length);
  }

  console.log(try Fs.readText(file));
  try Fs.removeDir(dir);
  return Ok();
}
```

Combine `std/fs` with [`std/path`](path.md) for portable path handling across POSIX and Windows. For error handling patterns with `try` and `catch`, see [Errors](../guide/errors.md).
