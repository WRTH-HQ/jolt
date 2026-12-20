[← `std/regex`](regex.md) · [`std` Index](README.md) · Next: [`std/time`](time.md)

# Module `std/test`

```ts
import { test, expect } from "std/test";
```

`std/test` provides the built-in unit testing primitives executed by `jolt test`. Place tests in files whose names end in `.test.jt`; `jolt test` discovers those files automatically and generates the test runner entry point, so test files do not define `main()`.

## Writing tests and assertions

Register a test case with `test(name: string, body: () => void)`. Inside the callback, wrap any `Equatable` value with `expect<T extends Equatable>(value: T): Expectation<T>` and compare it using `toBe(expected: T)` or `toEqual(expected: T)`. Because `===` in Jolt compares objects, arrays, and strings by value rather than reference identity, both methods check deep structural equality and report the mismatch if the assertion fails.

```ts
import { test, expect } from "std/test";
import { join, ext } from "std/path";

test("path helpers normalize segments", () => {
  expect(join("src", "main.jt")).toBe("src/main.jt");
  expect(ext("src/main.jt")).toBe(".jt");
});
```

Run every test file in the project with `jolt test`, or pass a specific file or directory path such as `jolt test src/path.test.jt`. See [CLI: Testing](../cli.md#testing-formatting-and-editor-support) and [Projects: Tests](../projects.md#tests) for details.
