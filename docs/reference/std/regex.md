# Module `std/regex`

Pure-Jolt linear-time PikeVM regular expression engine executing in `O(n * m)` worst-case time (immune to catastrophic backtracking). No dependency permission required.

## Import

```ts
import { Match, RegExp, RegexError } from "std/regex";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `RegexError` | Implements `Error` (`message: string`); returned by `RegExp.compile` on invalid syntax |
| `Match` | Match result: `text: string`, `start: number` (byte offset), `end: number` (byte offset), `groups: string[]` (`groups[0]` is the first capturing group) |

## Supported pattern syntax

- Wildcard: `.` (any character except newline)
- Anchors: `^`, `$`, `\b`, `\B`
- Quantifiers: greedy (`*`, `+`, `?`), non-greedy (`*?`, `+?`, `??`), bounded (`{n}`, `{n,}`, `{n,m}`)
- Groups and alternation: capturing `(...)`, non-capturing `(?:...)`, alternation `|`
- Character classes and escapes: `[abc]`, `[a-z]`, `[^0-9]`, `\d`, `\D`, `\w`, `\W`, `\s`, `\S`

## Functions & Methods

### `RegExp`

| Signature | Description |
| --- | --- |
| `RegExp.compile(pattern: string): Result<RegExp, RegexError>` | Compiles a reusable regular expression |
| `test(text: string): boolean` | Returns `true` if pattern matches anywhere in `text` |
| `match(text: string): Match?` | Returns leftmost-first `Match`, or `null` |
| `findAll(text: string): string[]` | Collects all non-overlapping matched substrings |
| `replace(text: string, replacement: string): string` | Replaces first match |
| `replaceAll(text: string, replacement: string): string` | Replaces every non-overlapping match |

## Example

```ts
import { RegExp } from "std/regex";

function main(): Result<void, Error> {
  const re = try RegExp.compile("([a-z]+)=([0-9]+)");
  const m = re.match("port=8080 host=local");
  if (m !== null) {
    console.log(`${m.text} key=${m.groups[0]} val=${m.groups[1]}`);
  }

  const nums = try RegExp.compile("\\d+");
  console.log(nums.replaceAll("a1 b22 c333", "#"));
  return Ok();
}
```
