# Module `std/path`

Cross-platform lexical path manipulation without filesystem access. On Windows targets, backslashes (`\`) are normalized to `/` and drive-letter roots (such as `C:/`) are recognized; on POSIX targets, `/` is the sole separator. No dependency permission required.

## Import

```ts
import { Path } from "std/path";
```

## Functions & Methods

### `Path`

| Signature | Description |
| --- | --- |
| `Path.join(base: string, part: string): string` | Joins two path segments and normalizes separators (returns normalized `part` if `part` is absolute) |
| `Path.normalize(path: string): string` | Collapses repeated slashes, removes `.`, and resolves `..` lexically |
| `Path.dirname(path: string): string` | Returns parent directory segment |
| `Path.basename(path: string): string` | Returns final path segment |
| `Path.ext(path: string): string` | Returns file extension including leading `.`, or `""` if none |
| `Path.isAbsolute(path: string): boolean` | Returns `true` if `path` starts from a filesystem root |

## Example

```ts
import { Path } from "std/path";

function main(): void {
  const full = Path.join("/var/log", "../etc/jolt.json");
  const clean = Path.normalize(full);
  console.log(
    `${clean} dir=${Path.dirname(clean)} file=${Path.basename(clean)} ` +
    `ext=${Path.ext(clean)} abs=${Path.isAbsolute(clean)}`,
  );
}
```
