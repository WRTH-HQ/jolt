[← `std/os`](os.md) · [`std` Index](README.md) · [`std/process` →](process.md)

# Module `std/path`

```ts
import { join, normalize, basename, dirname, ext, isAbsolute } from "std/path";
```

Pure lexical path manipulation across POSIX and Windows targets (handles `/` separators, Windows `\` normalization, and drive-letter prefixes such as `C:/`).

---

## Functions

| Signature | Description |
| --- | --- |
| `join(base: string, part: string): string` | Joins `base` and `part` and normalizes separators. If `part` is absolute, returns normalized `part`. |
| `normalize(path: string): string` | Collapses redundant separators, `.` segments, and `..` segments. |
| `basename(path: string): string` | Returns the final path component (file or directory name). |
| `dirname(path: string): string` | Returns the parent directory portion of `path`. |
| `ext(path: string): string` | Returns the file extension including the leading `.`, or `""` if none. |
| `isAbsolute(path: string): boolean` | Returns `true` if `path` starts at the filesystem root (or a Windows drive root). |

---

## Example

```ts
import { join, normalize, basename, dirname, ext, isAbsolute } from "std/path";

function main(): void {
  const full = join("/var/log", "../etc/jolt.json");
  const clean = normalize(full);
  console.log(`${clean} dir=${dirname(clean)} file=${basename(clean)} ext=${ext(clean)} abs=${isAbsolute(clean)}`);
}
```

---

## See Also

- [`std/fs`](fs.md) — filesystem I/O operations
