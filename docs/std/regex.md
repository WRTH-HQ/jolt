[← `std/random`](random.md) · [`std` Index](README.md) · Next: [`std/test`](test.md)

# Module `std/regex`

```ts
import { RegExp, Match, RegexError } from "std/regex";
```

`std/regex` implements a pure-Jolt PikeVM regular expression engine. Unlike backtracking engines that can stall exponentially on adversarial input, the PikeVM executes in $O(n \cdot m)$ worst-case time with respect to input length and pattern size, making it safe to run against untrusted input.

## Compiling and matching

Compile a pattern once with `RegExp.compile(pattern: string): Result<RegExp, RegexError>` and reuse the resulting `RegExp` across as many inputs as needed. Invalid pattern syntax produces `Err(RegexError)` with a descriptive `message: string`.

A compiled `RegExp` supports five operations:

- `test(text: string): boolean` checks whether the pattern matches anywhere in `text`.
- `match(text: string): Match?` returns the leftmost-first match, or `null` if none exists. A `Match` exposes the matched substring `text: string`, byte offsets `start: number` and `end: number`, and captured parenthesized subexpressions in `groups: string[]` (where `groups[0]` is the first capture group).
- `findAll(text: string): string[]` collects every non-overlapping match in `text`.
- `replace(text: string, replacement: string): string` replaces the first match, while `replaceAll(text, replacement)` replaces every non-overlapping match.

## Supported syntax

The pattern compiler supports `.` (any character except newline), anchors (`^`, `$`, `\b`, `\B`), greedy and non-greedy quantifiers (`*`, `+`, `?`, `*?`, `+?`, `??`), bounded repetitions (`{n}`, `{n,}`, `{n,m}`), capturing `(...)` and non-capturing `(?:...)` groups, alternation (`|`), character classes (`[abc]`, `[a-z]`, `[^0-9]`), and shorthand escapes (`\d`, `\D`, `\w`, `\W`, `\s`, `\S`).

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

For a full command-line tool built with `std/regex` and `std/fs`, see [`examples/jgrep.jt`](../../examples/jgrep.jt).
