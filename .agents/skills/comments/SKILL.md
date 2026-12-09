---
name: comments
description: When a code comment earns its place and when to leave it out. Use when writing or reviewing code in any language.
---

# Comments

A comment tells the reader something the code cannot. The default is no
comment.

## The test

Delete the comment in your head. If a reader who knows the language loses
nothing, leave it out. Apply this to every comment you write and every
comment in a diff you review.

## What earns a comment

- **Why**, when the reason is not visible: a choice that looks wrong but is
  right, a faster or simpler way that was tried and failed.
- **A rule the code relies on** and cannot show: "sorted by start position",
  "caller holds the lock".
- **A warning** about something that will bite the next person to change
  this.
- **A pointer** to the doc rule or issue the code implements:
  `// ownership #5`.
- **`// SAFETY:`** above every `unsafe` block, and doc comments on public
  items, as the [rust-guide](../rust-guide/SKILL.md) requires.

## Where everything else goes

| What you want to say | Where it belongs |
| -------------------- | ---------------- |
| What the next line does | The code. Pick a clearer name or pull the lines into a named function. |
| What a value means | Its name or its type. |
| What changed, and why now | The commit message. |
| A note to the person who asked for the change | Your reply to them. |
| Code that is no longer used | Delete it. Git keeps it. |
| A heading for a block of code | A function with that name. |
| Which milestone, step or release the code belongs to | The roadmap and the commit message. |

## Shape

- One line, a full sentence, on its own line above the code it is about.
- One comment per point. A function that needs several is a function to
  split.
- A `TODO` says what is missing and what would let it be done.
- No comment names a milestone, a step of the roadmap or a version number:
  not `// milestone 0`, `// step 2: ownership` or `// added in 0.1.x`. The
  plan changes and the code stays, so say what the code needs instead.
  A `TODO` reads "needs the type checker", not "milestone 1".

```rust
// Bad: says what the code already says.
// Loop over the tokens and count the braces.
let mut depth = 0; // the current depth
for token in tokens {
    if token.kind == TokenKind::OpenBrace {
        depth += 1; // increase depth
    }
}

// Good: one comment, carrying the one thing the code cannot.
// Braces inside a template string are text, so the lexer has already
// folded them into the string token and they never reach this count.
let mut depth = 0;
for token in tokens {
    if token.kind == TokenKind::OpenBrace {
        depth += 1;
    }
}
```

## In code that already exists

- Keep comments that are still true.
- Fix or remove a comment your change made false.
- Leave lines you did not change as they are.

## In tests

Tests follow this skill like all other code, Rust tests and Jolt test
programs alike.

A Jolt test program has four marks the test runner reads: its first line,
which names the rule and what the test checks, an `// error:` line above
each line that must be rejected, a `// prints:` line for each line the
program prints, and a `// stops:` line above the line a running program
stops at. All are data and all stay, each on its own line. See [test-guard](../test-guard/SKILL.md). Apart from those the
default is no comment: the first line already says what the test is for.
