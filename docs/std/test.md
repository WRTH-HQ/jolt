# Module `std/test`

```ts
import {
  Assert,
  Expectation,
  Suite,
  bench,
  describe,
  expect,
  skip,
  test,
  testAsync,
} from "std/test";
```

`std/test` provides unit testing, panic containment, and micro-benchmarking primitives executed by `jolt test` and `jolt bench`. Place tests in `*.test.jt` files and benchmarks in `*.bench.jt` (or `*.test.jt`) files; the CLI discovers them automatically and generates the entry point, so test and benchmark files do not define `main()`.

## Organizing and running tests

Register synchronous tests with `test(name: string, body: () => void)`, asynchronous tests with `testAsync(name: string, body: () => Promise<void>)`, and skipped placeholders with `skip(name: string, body: () => void)`. Group related tests with `describe(name: string, body: () => void)` (which prefixes nested test names as `group > name`). When a group needs per-test setup and teardown, instantiate a `Suite(name)` and attach `beforeEach(fn)` / `afterEach(fn)` hooks with `suite.test(...)`, `suite.testAsync(...)`, and `suite.skip(...)`.

Register micro-benchmarks with `bench(name: string, body: () => void, minMs = 100)`. Benchmarks are skipped during normal `jolt test` runs and execute in optimized `--release` mode when you run `jolt bench` (or `jolt test --bench`). Save a baseline with `jolt bench --save baseline.json` and check for regressions or speedups with `jolt bench --compare baseline.json`.

## Assertions (`expect` and `Assert`)

Wrap any `Equatable` value with `expect(value)` to compare without copying (`toBe`, `toEqual`, `toNotBe`, `toNotEqual`). Because `===` in Jolt compares objects, arrays, and strings structurally by value, `toBe` and `toEqual` both perform deep equality checks.

For richer assertions, use `Assert`:

- Boolean and equality: `Assert.ok(cond, msg?)`, `Assert.fail(msg)`, `Assert.eq(actual, expected, msg?)`, `Assert.ne(actual, unexpected, msg?)`.
- Ordering and floats: `Assert.gt`, `Assert.gte`, `Assert.lt`, `Assert.lte`, `Assert.closeTo(actual, expected, tolerance = 1e-6, msg?)`.
- Strings, optionals, and results: `Assert.contains(haystack, needle, msg?)`, `Assert.isNull`, `Assert.notNull`, `Assert.isOk`, `Assert.isErr`.
- Panic and trap verification: `Assert.panics(body, expectedSubstring = "")` executes `body` inside Jolt's `isolate` boundary, catching panics, integer overflows, and out-of-bounds traps cleanly and verifying an optional message substring.

```ts
import { Assert, describe, expect, test } from "std/test";
import { Path } from "std/path";

describe("path helpers", () => {
  test("normalize segments", () => {
    expect(Path.join("src", "main.jt")).toBe("src/main.jt");
    expect(Path.ext("src/main.jt")).toNotBe(".rs");
    Assert.contains(Path.join("src", "main.jt"), "main.jt");
  });

  test("catches panics inside isolate", () => {
    Assert.panics(() => {
      panic("boom");
    }, "boom");
  });
});
```

Run tests with `jolt test`, filter by name with `-k <pattern>` (`--filter`), inspect discovered tests with `--list`, re-run only failed files with `--failed`, find bottlenecks with `--slowest <n>`, collect per-file function and branch coverage with `--coverage`, stop on first failure with `--fail-fast` (`-x`), print per-test durations with `--timing`, detect leaks and use-after-free bugs with `--check-memory`, or run benchmarks with `jolt bench`. See [CLI: Testing and benchmarking](../tooling/cli.md#testing-benchmarking-docs-linting-and-editor-support) and [Projects: Tests](../guide/projects.md#tests) for details.
