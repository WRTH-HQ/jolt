# Module `std/path`

```ts
import { Path } from "std/path";
```

`std/path` performs lexical path manipulation without touching the filesystem. On Windows targets it normalizes backslashes (`\`) to forward slashes (`/`) and recognizes drive-letter roots such as `C:/`, while on POSIX targets it treats `/` as the sole separator.

## Path operations

`Path.join(base: string, part: string): string` combines two path segments and normalizes redundant separators; if `part` is already absolute, `Path.join` returns normalized `part` directly. `Path.normalize(path: string): string` collapses repeated slashes, removes `.` segments, and resolves `..` segments lexically.

To inspect parts of a path, `Path.dirname(path: string): string` returns the parent directory, `Path.basename(path: string): string` returns the final path segment, `Path.ext(path: string): string` returns the file extension including its leading dot (or `""` if none), and `Path.isAbsolute(path: string): boolean` tests whether the path starts from the filesystem root.

```ts
import { Path } from "std/path";

function main(): void {
  const full = Path.join("/var/log", "../etc/jolt.json");
  const clean = Path.normalize(full);
  console.log(
    `${clean} dir=${Path.dirname(clean)} file=${Path.basename(clean)} ext=${Path.ext(clean)} abs=${Path.isAbsolute(clean)}`,
  );
}
```

Combine `std/path` with [`std/fs`](fs.md) when reading, creating, or traversing directories across platforms.
