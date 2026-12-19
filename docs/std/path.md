[← `std/os`](os.md) · [`std` Index](README.md) · Next: [`std/process`](process.md)

# Module `std/path`

```ts
import { join, normalize, basename, dirname, ext, isAbsolute } from "std/path";
```

`std/path` performs lexical path manipulation without touching the filesystem. On Windows targets it normalizes backslashes (`\`) to forward slashes (`/`) and recognizes drive-letter roots such as `C:/`, while on POSIX targets it treats `/` as the sole separator.

## Path operations

`join(base: string, part: string): string` combines two path segments and normalizes redundant separators; if `part` is already absolute, `join` returns normalized `part` directly. `normalize(path: string): string` collapses repeated slashes, removes `.` segments, and resolves `..` segments lexically.

To inspect parts of a path, `dirname(path: string): string` returns the parent directory, `basename(path: string): string` returns the final path segment, `ext(path: string): string` returns the file extension including its leading dot (or `""` if none), and `isAbsolute(path: string): boolean` tests whether the path starts from the filesystem root.

```ts
import { join, normalize, basename, dirname, ext, isAbsolute } from "std/path";

function main(): void {
  const full = join("/var/log", "../etc/jolt.json");
  const clean = normalize(full);
  console.log(`${clean} dir=${dirname(clean)} file=${basename(clean)} ext=${ext(clean)} abs=${isAbsolute(clean)}`);
}
```

Combine `std/path` with [`std/fs`](fs.md) when reading, creating, or traversing directories across platforms.
