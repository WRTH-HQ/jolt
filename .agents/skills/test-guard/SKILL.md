---
name: test-guard
description: Rules for changing Jolt's tests. Use when a test fails, and before adding, editing or deleting any test.
---

# Test guard

Authority runs one way: the owner's decisions, then the docs, then the tests,
then the compiler. A test states what the docs say, and the compiler is made
to obey it. A change flows down that line and never up it.

## Every test

- A small Jolt program whose header names its doc rule and its verdict:

  ```ts
  // rule: ownership.md, rule 5
  // checks: pushing to an array while an element is borrowed
  // expect: reject
  // error: borrowed-while-changed, line 4
  ```

- It makes one point, with the smallest program that shows it.
- Below the header it follows the [comments](../comments/SKILL.md) skill:
  the `checks:` line says what the test is for, and the program carries no
  narration.
- It lives in the folder for its rule. Read that folder first and add only
  the case that is missing.

## When a test fails

1. Read the doc rule the test names, then pick the row that is true.

   | What is true | Do this |
   | ------------ | ------- |
   | The test agrees with the docs | Fix the compiler. Leave the test as it is. |
   | The test disagrees with the docs, or does not check what its `checks:` line says | Fix the test, following "Changing a test". |
   | The docs changed on purpose and the test expects the old rule | Update or delete the test, following "Changing a test". |
   | The docs are silent, unclear or contradict themselves | Follow "Disputed". |

2. Done when the test passes through a compiler fix, or is changed with its
   doc sentence quoted and checked, or is on the disputed list.

## Changing a test

- **The reason is a sentence from the docs.** Quote it. What the compiler
  does is evidence about the compiler only.
- **Test changes get their own commit**, apart from compiler changes. A
  commit that changes the compiler may add tests.
- **Weakening needs a second opinion.** Flipping `reject` to `accept`,
  loosening an `error:` line, or deleting a test goes to a fresh agent that
  is given only the test, the doc rule and the proposed change. Make the
  change when it agrees. Treat the test as disputed when it disagrees or no
  second agent is available.
- **The commit message records it**, one line per test:
  `Test-change: <file>: <old> -> <new>, per <doc rule>`.

## Disputed

- Leave the test and the docs as they are. Add an entry to
  `tests/DISPUTED.md`: the test, what the docs say, and what you think the
  rule should be. Then carry on with other work.
- A disputed test still runs and is reported. It does not fail the build.
- Doc rules change by the owner's decision, recorded in `docs/decisions.md`.
  Propose a change there; the owner makes it.
- Stop and report when one run has changed or disputed more than five tests.
  That many usually means something larger was misunderstood.
