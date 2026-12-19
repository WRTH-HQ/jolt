[← `std/regex`](regex.md) · [`std` Index](README.md) · [`std/time` →](time.md)

# Module `std/test`

```ts
import { test, expect } from "std/test";
```

Built-in unit testing primitives executed by `jolt test`. Place tests in files ending with `.test.jt`; `jolt test` discovers and runs every `test(...)` block automatically without requiring a `main()` function.

---

## Functions & Assertions

| Signature | Description |
| --- | --- |
| `test(name: string, body: () => void): void` | Registers a named test case. |
| `expect<T extends Equatable>(value: T): Expectation<T>` | Wraps `value` for assertions. |

### Class `Expectation<T extends Equatable>`

| Signature | Description |
| --- | --- |
| `toBe(expected: T): void` | Asserts `value === expected` (deep value equality in Jolt) and fails the test with a diff if unequal. |
| `toEqual(expected: T): void` | Alias for value equality comparison against `expected`. |

---

## Example

```ts
import { test, expect } from "std/test";
import { join, ext } from "std/path";

test("path helpers normalize segments", () => {
  expect(join("src", "main.jt")).toBe("src/main.jt");
  expect(ext("src/main.jt")).toBe(".jt");
});
```

Run with:

```bash
jolt test
jolt test src/path.test.jt
```

---

## See Also

- [The `jolt` CLI: Running Tests](../cli.md#running-tests)
- [Projects: Tests](../projects.md#tests)
