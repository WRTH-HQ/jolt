[← `std/random`](random.md) · [`std` Index](README.md) · [`std/test` →](test.md)

# Module `std/regex`

```ts
import { RegExp, Match, RegexError } from "std/regex";
```

A pure-Jolt linear-time PikeVM regular expression engine. Matching runs in $O(n \cdot m)$ worst-case time with respect to input length and pattern size — immune to exponential backtracking (ReDoS).

---

## Error Type

### Class `RegexError`

| Field | Type | Description |
| --- | --- | --- |
| `message` | `string` | Description of the pattern syntax error. |

---

## Class `Match`

| Field | Type | Description |
| --- | --- | --- |
| `text` | `string` | Matched substring. |
| `start` | `number` | Start byte offset of the match in the input string. |
| `end` | `number` | Exclusive end byte offset of the match. |
| `groups` | `string[]` | Captured parenthesized groups (index `0` is the first capture group). |

---

## Class `RegExp`

| Signature | Description |
| --- | --- |
| `static compile(pattern: string): Result<RegExp, RegexError>` | Compiles a regex pattern into bytecode. |
| `test(text: string): boolean` | Returns `true` if `pattern` matches anywhere in `text`. |
| `match(text: string): Match?` | Returns the leftmost-first `Match` (with capture groups), or `null`. |
| `findAll(text: string): string[]` | Returns every non-overlapping match in `text`. |
| `replace(text: string, replacement: string): string` | Replaces the first match in `text` with `replacement`. |
| `replaceAll(text: string, replacement: string): string` | Replaces every non-overlapping match in `text` with `replacement`. |

---

## Supported Pattern Syntax

| Syntax | Meaning |
| --- | --- |
| `.` | Any character except `\n` |
| `^`, `$` | Start / end of input |
| `\b`, `\B` | Word boundary / non-word boundary |
| `*`, `+`, `?`, `*?`, `+?`, `??` | Greedy and non-greedy quantifiers |
| `{n}`, `{n,}`, `{n,m}` | Bounded repetition |
| `(...)`, `(?:...)` | Capturing and non-capturing groups |
| `a\|b` | Alternation |
| `[abc]`, `[a-z]`, `[^0-9]` | Character classes and negated classes |
| `\d`, `\D`, `\w`, `\W`, `\s`, `\S` | Shorthand character classes |

---

## Example

```ts
import { RegExp, RegexError } from "std/regex";

function main(): Result<void, RegexError> {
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

---

## See Also

- [`examples/jgrep.jt`](../../examples/jgrep.jt) — recursive regex search CLI
