---
name: test-guard
description: Rules for changing Jolt's tests. Use when a test fails, and before adding, editing or deleting any test.
---

# Test guard

Authority runs one way: the owner's decisions, then the docs, then the tests,
then the compiler. A test states what the docs say, and the compiler is made
to obey it. A change flows down that line and never up it.

## Every test

A test is a small Jolt program with four kinds of mark and nothing else:

```ts
// ownership #5: push while an element is borrowed
const first = users[0];
// error: borrowed-while-changed
users.push(newUser);
console.log(first.name);
```

- **The first line** names the rule and says what the test checks. The rule
  is the doc's file name, then `#` and the rule's number or letter, or its
  heading where rules are not numbered: `ownership #5`, `concurrency #A`,
  `types #strings`.
- **An `// error:` line** sits on its own line above the line the compiler
  must reject, and names the error.
- **A `// prints:` line** gives one line the program prints when it runs.
  It sits above the statement that prints it.

  ```ts
  // types #numbers: `/` between whole numbers
  function main() {
    // prints: 2.5
    console.log(10 / 4);
  }
  ```

- **A `// stops:` line** sits above the line a running program must stop
  at, and names the bug it stops with. A test has at most one.

  ```ts
  // types #numbers: `+` that does not fit its type
  function main() {
    let level: u8 = 250;
    // stops: integer-overflow
    level += 10;
  }
  ```

- **The verdict follows from the marks.** A test with `// error:` lines must
  be rejected with exactly those errors. A test with none must be accepted.
  A test with `// prints:` lines must also build, run to its end, and print
  exactly those lines in that order. With a `// stops:` line it must stop
  at that line with that bug in place of running to its end, having printed
  the `// prints:` lines and nothing else.
- Every other comment follows the [comments](../comments/SKILL.md) skill, so
  the program carries no narration.
- It makes one point, with the smallest program that shows it.
- It lives in the folder for its rule, `<doc>/<rule>/`, under one of two
  folders. Read the rule's folder in both first and add only the case that
  is missing.

  | Folder | Holds | The compiler takes it through |
  | ------ | ----- | ----------------------------- |
  | `tests/syntax/` | A piece of code that shows how a line is read. It may use names nothing declares | The parser |
  | `tests/programs/` | A whole program: declarations only at the top, every name declared | Every check it has, and a run when it has `// prints:` or `// stops:` lines |

  A new test is a whole program unless its point is how a line is read.
- A program made of more than one file keeps its other files in a folder
  named `parts` beside it, and imports from `./parts/...`. A file in
  `parts` is no test: it has no marks and is not run on its own.

## When a test fails

1. Read the doc rule the test names, then pick the row that is true.

   | What is true | Do this |
   | ------------ | ------- |
   | The test agrees with the docs | Fix the compiler. Leave the test as it is. |
   | The test disagrees with the docs, or does not check what its first line says | Fix the test, following "Changing a test". |
   | The docs changed on purpose and the test expects the old rule | Update or delete the test, following "Changing a test". |
   | The docs are silent, unclear or contradict themselves | Follow "Disputed". |

2. Done when the test passes through a compiler fix, or is changed with its
   doc sentence quoted and checked, or is on the disputed list.

## Changing a test

- **The reason is a sentence from the docs.** Quote it. What the compiler
  does is evidence about the compiler only.
- **Test changes get their own commit**, apart from compiler changes. A
  commit that changes the compiler may add tests.
- **Weakening needs a second opinion.** Removing or loosening an `// error:`
  line, which turns "must be rejected" into "must be accepted", changing a
  `// prints:` line to what the program happens to print, removing a
  `// stops:` line, or deleting a
  test, goes to a fresh agent that is given only the test, the doc rule
  and the proposed change. Make the
  change when it agrees. Treat the test as disputed when it disagrees or no
  second agent is available.
- **The commit message records it**, one line per test:
  `Test-change: <file>: <old> -> <new>, per <doc rule>`.

## Disputed

- Leave the test and the docs as they are. Add an entry to
  `tests/DISPUTED.md`: the test, what the docs say, and what you think the
  rule should be. Then carry on with other work.
- A disputed test still runs and is reported. It does not fail the build.
- Doc rules change by the owner's decision, recorded in `docs/explanation/design-decisions.md`.
  Propose a change there; the owner makes it.
- Stop and report when one run has changed or disputed more than five tests.
  That many usually means something larger was misunderstood.
