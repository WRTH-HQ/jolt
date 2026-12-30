# Module `std/test`

Unit testing, panic verification, deterministic async schedule exploration, and micro-benchmarking primitives executed by `jolt test` and `jolt bench`. Place tests in `*.test.jt` and benchmarks in `*.bench.jt` (or `*.test.jt`) without defining `main()`. No dependency permission required.

## Import

```ts
import {
  Assert,
  Expectation,
  Suite,
  Test,
  bench,
  describe,
  expect,
  skip,
  test,
  testAsync,
} from "std/test";
```

## Functions & Methods

### Registration and suites

| Signature | Description |
| --- | --- |
| `test(name: string, body: () => void): void` | Registers a synchronous test |
| `testAsync(name: string, body: () => Promise<void>): void` | Registers an asynchronous test |
| `skip(name: string, body: () => void): void` | Registers a skipped placeholder test |
| `describe(name: string, body: () => void): void` | Groups nested tests with prefix `"group > name"` |
| `bench(name: string, body: () => void, minMs: number = 100): void` | Registers a release-mode micro-benchmark (`jolt bench` or `jolt test --bench`) |
| `new Suite(name: string)` | Suite with `beforeEach(fn)`, `afterEach(fn)`, `suite.test(...)`, `suite.testAsync(...)`, `suite.skip(...)` |

### `expect` (`Expectation<T>`)

Borrows any `Equatable` value without copying (pass `.clone()` when asserting on a `View<T>`):

| Method | Description |
| --- | --- |
| `toBe(expected)` / `toEqual(expected)` | Deep value equality (`===`) |
| `toNotBe(unexpected)` / `toNotEqual(unexpected)` | Deep value inequality (`!==`) |

### `Assert`

| Signature | Description |
| --- | --- |
| `Assert.ok(cond, msg?)` / `Assert.fail(msg)` | Boolean condition assertion and unconditional failure |
| `Assert.eq(actual, expected, msg?)` / `Assert.ne(actual, unexpected, msg?)` | Value equality / inequality |
| `Assert.gt`, `Assert.gte`, `Assert.lt`, `Assert.lte` | Ordering assertions |
| `Assert.closeTo(actual, expected, tolerance = 1e-6, msg?)` | Floating-point tolerance assertion |
| `Assert.contains(haystack, needle, msg?)` | Substring check |
| `Assert.isNull`, `Assert.notNull`, `Assert.isOk`, `Assert.isErr` | Optional and `Result` assertions |
| `Assert.panics(body, expectedSubstring = "")` | Runs `body` inside `isolate`, verifying it traps/panics (and matches optional substring) |

### Deterministic async scheduling (`Test`)

Runs async tasks on a single worker using a seeded PRNG to reproduce task interleavings (also controlled via `jolt test --deterministic --seed <n>`):

| Signature | Description |
| --- | --- |
| `Test.schedule(seed: u64, body: () => Promise<void>): Promise<void>` | Runs `body` deterministically under `seed`, restoring prior scheduler mode afterward |
| `Test.explore(seeds: u64, body: (seed: u64) => Promise<void>): Promise<void>` | Runs `body` across seeds `1..seeds` to exercise multiple interleavings |
| `Test.setDeterministic(enabled: boolean, seed: u64 = 1)` | Enables or disables deterministic mode directly |
| `Test.isDeterministic(): boolean` / `Test.seed(): u64` | Inspects active deterministic mode and seed |

## Example

```ts
import { Assert, Test, describe, expect, test, testAsync } from "std/test";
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

testAsync("explores async task interleavings deterministically", async () => {
  await Test.explore(16, async (_seed) => {
    const ch = new Channel<number>(1);
    const p1 = spawn(async () => {
      await ch.send(1);
    });
    const p2 = spawn(async () => {
      await ch.send(2);
    });
    const a = await ch.receive();
    const b = await ch.receive();
    await Promise.all([p1, p2]);
    Assert.eq((a ?? 0) + (b ?? 0), 3);
  });
});
```

See [CLI & Manifest](../cli-and-manifest.md) for all `jolt test` and `jolt bench` flags (`--filter`, `--doc`, `--coverage`, `--check-memory`, `--deterministic`, `--save`, `--compare`).
