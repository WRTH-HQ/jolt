# Testing and Debugging

Practical recipes for writing unit, async, and doc tests, hunting memory and concurrency bugs, measuring coverage and benchmarks, and keeping code clean with `jolt fmt`, `jolt lint`, `jolt fix`, and `jolt watch`.

## Write unit and async tests in `*.test.jt`

Put tests in files ending in `.test.jt` next to your source files. Test files do not define `main()`; `jolt test` discovers them and generates the test runner automatically.

```ts
import { Assert, Suite, describe, expect, skip, test, testAsync } from "std/test";
import { Path } from "std/path";
import { Time } from "std/time";

describe("path utilities", () => {
  test("joins segments cleanly", () => {
    expect(Path.join("src", "main.jt")).toBe("src/main.jt");
    expect(Path.ext("src/main.jt")).toNotBe(".ts");
    Assert.contains(Path.join("src", "main.jt"), "main.jt");
  });

  test("verifies expected panics", () => {
    Assert.panics(() => {
      panic("invalid state");
    }, "invalid state");
  });

  skip("pending feature", () => {
    Assert.ok(false);
  });
});

testAsync("enforces a timeout", async () => {
  const res = await Time.timeout(10, Time.sleep(500));
  Assert.isErr(res);
});
```

Because `===` in Jolt compares objects, arrays, and strings by value, both `toBe` and `toEqual` check deep equality without copying. Use `Suite` when a group of tests needs `beforeEach` or `afterEach` hooks.

## Filter, list, and re-run tests

Run the full suite or target specific files and test names with `jolt test`:

```bash
jolt test
jolt test -k "joins segments"
jolt test --list
jolt test --failed
jolt test --fail-fast
jolt test --timing --slowest 5
```

- `-k <pattern>` (`--filter <pattern>`) runs only tests whose name matches `<pattern>`.
- `--list` prints discovered test names without running them.
- `--failed` re-runs only files that failed in the previous run.
- `--fail-fast` (`-x`) stops after the first failure.
- `--timing` prints per-test durations, and `--slowest <n>` prints the `<n>` slowest test files.

## Test code examples inside `///` doc comments

Pass `--doc` to compile and run fenced code blocks written inside `///` documentation comments:

```bash
jolt test --doc
jolt test --doc -k parsePort
```

Mark doc-test code fences with `no_run` (type-check and compile only), `ignore` (skip), or `compile_fail` (expect a compile error).

## Catch leaks, use-after-free, and unsafe memory bugs

Jolt provides two complementary runtime checks for memory bugs:

1. **Built-in leak and use-after-free detector (`--check-memory`)**: verifies that every heap allocation is freed before exit and catches use-after-free bugs in test runs.
2. **LLVM sanitizers (`--sanitize address` and `--sanitize undefined`)**: AddressSanitizer detects out-of-bounds reads/writes and use-after-free in `unsafe` code and C FFI; `--sanitize undefined` traps null or misaligned pointer dereferences and disables bounds/overflow elision.

```bash
jolt test --check-memory
jolt test --sanitize address
jolt test --sanitize undefined
jolt run --sanitize address src/main.jt
```

## Reproduce flaky async bugs deterministically

Race conditions and schedule-dependent async bugs are hard to reproduce on a multi-threaded work-stealing scheduler. Run `jolt test --deterministic` to force a single-worker seeded scheduler where a given `--seed` replays the exact same task interleaving every time:

```bash
jolt test --deterministic --seed 42
```

Inside a test file, use `Test.explore(seeds, body)` to run a concurrent scenario across many seeds in one test:

```ts
import { Assert, Test, testAsync } from "std/test";

testAsync("drains concurrent channel sends across schedules", async () => {
  await Test.explore(16, async (_seed) => {
    const ch = new Channel<number>(1);
    const p1 = spawn(async () => {
      await ch.send(10);
    });
    const p2 = spawn(async () => {
      await ch.send(20);
    });
    const a = await ch.receive();
    const b = await ch.receive();
    await Promise.all([p1, p2]);
    Assert.eq((a ?? 0) + (b ?? 0), 30);
  });
});
```

When a seed fails, pass that exact number to `Test.schedule(seed, body)` or `jolt test --deterministic --seed <n>` to debug it reliably.

## Collect test coverage

Pass `--coverage` to `jolt test` to measure per-file function and branch coverage:

```bash
jolt test --coverage
jolt test --coverage src/parser.test.jt
```

## Run benchmarks and compare against a baseline

Put micro-benchmarks in `*.bench.jt` (or alongside tests in `*.test.jt`) using `bench(name, body, minMs = 100)`:

```ts
import { bench } from "std/test";

bench("sum 1000 integers", () => {
  let total = 0;
  for (let i = 0; i < 1000; i += 1) {
    total += i;
  }
  if (total === 0) {
    panic("unreachable");
  }
});
```

Normal `jolt test` skips `bench(...)` entries. Run them in `--release` mode with `jolt test --bench` or `jolt bench`, and track regressions with `--save` and `--compare`:

```bash
jolt test --bench
jolt bench --save baseline.json
jolt bench --compare baseline.json
```

## Format, lint, auto-fix, and watch files

Keep code formatted and catch dead code, unused imports, unnecessary `.clone()`, empty `catch` blocks, and `@deprecated` calls before pushing:

```bash
jolt fmt src/main.jt
jolt fmt --check src/main.jt
jolt lint
jolt lint --dead --deny-warnings
jolt fix --dry-run
jolt fix
```

Pass `--json` to `jolt check`, `jolt build`, or `jolt lint` when integrating diagnostics into CI or scripts.

During active development, use `jolt watch` to re-run `check`, `test`, or `run` automatically whenever a `.jt` file or `jolt.json` changes:

```bash
jolt watch check
jolt watch test -k parser
jolt watch run src/main.jt
```

## Debug native binaries with LLDB or GDB

Debug builds (`jolt build` without `--release`) emit DWARF debug info automatically. Load Jolt's pretty-printers in LLDB or GDB to inspect strings, arrays, maps, and `Result` values cleanly:

```bash
jolt build src/main.jt -o app
lldb -o "command script import tools/debug/jolt_lldb.py" ./app
gdb -ex "source tools/debug/jolt_gdb.py" ./app
```

## Next steps

- All assertion helpers and `Suite` / `Test` methods: [`std/test` reference](../reference/std/test.md)
- Complete CLI flag reference: [CLI and Manifest Reference](../reference/cli-and-manifest.md)
- Performance tuning and PGO: [Optimize Memory and Speed](optimize-memory-and-speed.md)
