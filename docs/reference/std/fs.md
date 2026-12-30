# Module `std/fs`

Native POSIX and Win32 filesystem operations, streaming RAII `File` handles, symbolic links, and metadata. Third-party dependencies require the `fs` permission in `jolt.json`.

## Import

```ts
import { File, FileInfo, Fs, IoError, Symlink } from "std/fs";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `IoError` | Implements `Error`; shared with [`std/io`](io.md). Fields: `path: string`, `kind: "eof" \| "broken-pipe" \| "not-found" \| "denied" \| "not-text" \| "other"`, `message: string` |
| `FileInfo` | Metadata record: `size: number`, `isFile: boolean`, `isDir: boolean`, `modifiedMs: number`, `isSymlink: boolean`, `mode: number` |

## Functions & Methods

### `Fs`

| Signature | Description |
| --- | --- |
| `Fs.readText(path: string): Result<string, IoError>` | Reads whole file and validates UTF-8 (`kind === "not-text"` on invalid UTF-8) |
| `Fs.readBytes(path: string): Result<Bytes, IoError>` | Reads whole file as raw bytes |
| `Fs.writeText(path: string, text: string): Result<void, IoError>` | Creates or truncates file and writes UTF-8 text |
| `Fs.writeBytes(path: string, data: Bytes): Result<void, IoError>` | Creates or truncates file and writes raw bytes |
| `Fs.appendText(path: string, text: string): Result<void, IoError>` | Appends UTF-8 text without truncating |
| `Fs.appendBytes(path: string, data: Bytes): Result<void, IoError>` | Appends raw bytes without truncating |
| `Fs.copy(fromPath: string, toPath: string): Result<void, IoError>` | Copies file in 16 KiB chunks |
| `Fs.rename(fromPath: string, toPath: string): Result<void, IoError>` | Moves or atomically replaces a file |
| `Fs.remove(path: string): Result<void, IoError>` | Unlinks a single file |
| `Fs.exists(path: string): boolean` | Returns `true` if path exists |
| `Fs.isFile(path: string): boolean` | Returns `true` if path is a regular file |
| `Fs.isDir(path: string): boolean` | Returns `true` if path is a directory |
| `Fs.stat(path: string): Result<FileInfo, IoError>` | Returns file metadata (follows symlinks) |
| `Fs.createDir(path: string): Result<void, IoError>` | Creates directory and missing parents; succeeds if already present |
| `Fs.createTempDir(prefix: string = "jolt-"): Result<string, IoError>` | Creates a unique temporary directory under the OS temp folder |
| `Fs.readDir(path: string): Result<string[], IoError>` | Returns sorted entry names omitting `.` and `..` |
| `Fs.walk(path: string): Result<string[], IoError>` | Recursively collects all file paths under `path` in sorted order |
| `Fs.removeDir(path: string): Result<void, IoError>` | Recursively removes directory and contents without following directory symlinks |

### `File`

Implements `Reader` and `Writer` from [`std/io`](io.md) and `[Symbol.dispose]()` for automatic descriptor cleanup on scope exit. On Linux, transfers `>= 64 KiB` transparently use batched `io_uring` with POSIX fallback.

| Signature | Description |
| --- | --- |
| `File.open(path: string, mode: string = "r"): Result<File, IoError>` | Opens file with mode `"r"` (read), `"w"` (create/truncate), `"a"` (append), or `"rw"` (read/write) |
| `File.create(path: string): Result<File, IoError>` | Creates or truncates file for writing |
| `File.chmod(path: string, mode: number): Result<void, IoError>` | Sets POSIX file permissions (e.g. `0o755`, `0o600`) |
| `File.close(own file: File): void` | Consumes and closes handle early (compile-time use-after-close prevention) |
| `read(maxBytes: number): Result<Bytes, IoError>` | Reads up to `maxBytes` (returns empty `Bytes` at EOF) |
| `readAll(): Result<Bytes, IoError>` | Reads remaining bytes to EOF |
| `write(data: Bytes): Result<void, IoError>` | Writes bytes |
| `writeText(text: string): Result<void, IoError>` | Writes UTF-8 text |
| `seek(offset: number, whence?: "start" \| "current" \| "end"): Result<number, IoError>` | Seeks file cursor and returns new byte offset |
| `flush(): Result<void, IoError>` | Flushes buffered writes |
| `close(): void` | Closes descriptor in place |

### `Symlink`

| Signature | Description |
| --- | --- |
| `Symlink.create(target: string, linkPath: string): Result<void, IoError>` | Creates symbolic link at `linkPath` pointing to `target` |
| `Symlink.read(linkPath: string): Result<string, IoError>` | Reads symbolic link target path |
| `Symlink.stat(linkPath: string): Result<FileInfo, IoError>` | Inspects link metadata without following it (`lstat`) |

## Example

```ts
import { File, Fs } from "std/fs";
import { Path } from "std/path";

function main(): Result<void, Error> {
  const dir = "/tmp/jolt-fs-ref";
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
