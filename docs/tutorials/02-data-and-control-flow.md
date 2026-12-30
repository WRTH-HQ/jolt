# 2. Data & Control Flow

In this lesson, you will learn how Jolt stores values in variables, why systems languages provide fixed-width integers alongside floating-point numbers, how UTF-8 strings and growable arrays work, and how to organize code with functions, `if`/`else`, loops, and `switch`. By the end, you will build a complete score and grade calculator.

## Step 1: Variables with `const` and `let`

Every variable in Jolt has a single type known at compile time. You declare variables with `const` when the binding will never be reassigned, and `let` when it will change.

Create a file named `variables.jt`:

```ts
function main(): void {
  const course = "Systems 101";
  let passed = 0;
  passed += 1;
  passed += 1;

  const isPassing = passed >= 2;
  console.log(`${course}: ${passed} passed (${isPassing})`);
}
```

Run it with `jolt run variables.jt`:

```text
Systems 101: 2 passed (true)
```

Notice two things:

- **Type inference:** You did not have to write `: string` or `: boolean` because Jolt inferred each type from its initial value. Once inferred, a variable's type never changes (assigning `"two"` to `passed` is a compile error).
- **No silent conversions:** Unlike JavaScript, Jolt never converts numbers or strings into booleans automatically. Writing `if (passed)` is a compile error; write `if (passed !== 0)` instead. Similarly, `"5" * 2` is a compile error because `"5"` is a `string`, not a number.

## Step 2: Numbers and why integer sizes matter

In JavaScript and Python, you usually have one number type. In a systems language, you often care about the exact number of bytes a number occupies in memory and the exact range of values it can hold.

Every value in your computer's memory is stored as a sequence of bits (0s and 1s), grouped into 8-bit **bytes**:

- `number` (an alias for `f64`) is a 64-bit floating-point number (8 bytes). It handles decimals like `98.5` and everyday math smoothly.
- `f32` is a 32-bit floating-point number (4 bytes), useful when storing millions of coordinates or audio samples.
- **Unsigned integers** (`u8`, `u16`, `u32`, `u64`, `u128`) hold non-negative whole numbers. A `u8` uses 1 byte and holds `0` to `255` (ideal for a color channel, a byte from a file, or an exam score from 0 to 100). A `u16` uses 2 bytes and holds `0` to `65535` (such as a TCP port number).
- **Signed integers** (`i8`, `i16`, `i32`, `i64`, `i128`) hold negative and positive whole numbers. An `i32` uses 4 bytes and holds about `-2.1` billion to `+2.1` billion.
- `isize` and `usize` are 64-bit signed and unsigned pointer-sized integers used for memory offsets, byte counts, and addresses in low-level code.

Why not just use `number` everywhere? Suppose you store an image with 10 million pixels, each with red, green, and blue channels. Using `u8` (1 byte per channel) takes 30 MB of RAM. Using `number` (8 bytes per channel) takes 240 MB of RAM and eight times as much memory bandwidth. Choosing the right width also makes your intent explicit: a `u8` exam score cannot accidentally become `-5` or `999`.

Create `numbers.jt` to practice arithmetic with sized integers and `number`:

```ts
function main(): void {
  const scoreA: u8 = 88;
  const scoreB: u8 = 95;

  // Widen u8 to i32 before adding so the sum cannot overflow 255.
  const total: i32 = (scoreA as i32) + (scoreB as i32);
  const wholeAverage: i32 = total.div(2);
  const exactAverage: number = total / 2;
  const remainder: i32 = total % 2;

  console.log(
    `total=${total}, whole=${wholeAverage}, exact=${exactAverage}, rem=${remainder}`,
  );
}
```

Run `jolt run numbers.jt`:

```text
total=183, whole=91, exact=91.5, rem=1
```

Pay attention to three rules in `numbers.jt`:

1. **Explicit casts with `as`:** Adding a `u8` directly to an `i32` is a compile error so you never mix signed and unsigned widths by accident. Cast explicitly with `scoreA as i32`.
2. **Whole-number division uses `.div()`:** In Jolt, `/` always performs floating-point division and returns `number`. For integer division that truncates toward zero, call `.div(2)`.
3. **Overflow checks in debug builds:** If you added `scoreA + scoreB` as `u8` (183 fits, while `200 + 100` does not), a debug or test build stops the program immediately with an `integer-overflow` bug instead of silently wrapping around.

## Step 3: UTF-8 strings and template literals

A `string` in Jolt is immutable, valid UTF-8 text. Template strings use backticks (`` `...` ``) and embed expressions inside `${...}`.

In UTF-8, English ASCII letters take 1 byte, while characters like `é` take 2 bytes and emoji like `⚡` take 3 bytes. If a language lets you write `s[1]` to grab byte 1, slicing in the middle of a multi-byte character produces corrupted text. To prevent that, Jolt does not allow integer indexing on strings (`s[1]` is a compile error). Instead, Jolt provides:

- `s.byteLength` for the UTF-8 byte count.
- `for (const ch of s)` to loop over Unicode characters one by one.
- `s.first(n)` and `s.last(n)` to take the first or last `n` characters.
- `StringPos` values returned by `s.indexOf(...)`, `s.start`, `s.next(pos)`, and `s.end` for safe slicing with `s.slice(from, to)`.

Create `strings.jt`:

```ts
function main(): void {
  const raw = "  café: 92  ";
  const cleaned = raw.trim();
  const colon = cleaned.indexOf(":");

  if (colon !== null) {
    const label = cleaned.slice(cleaned.start, colon);
    const valueText = cleaned.slice(cleaned.next(colon)).trim();
    console.log(
      `label=${label} (${label.byteLength} bytes), value=${valueText}`,
    );
  }

  let charCount: i32 = 0;
  for (const ch of "café") {
    charCount += 1;
    console.log(`char ${charCount}: ${ch}`);
  }
}
```

Run `jolt run strings.jt`:

```text
label=café (5 bytes), value=92
char 1: c
char 2: a
char 3: f
char 4: é
```

Notice that `"café"` has 4 characters and 5 bytes, and `for (const ch of "café")` cleanly yields `"é"` as a single character.

## Step 4: Arrays, stack vs heap, and loops

A growable array has type `T[]`, such as `u8[]` or `string[]`.

This is a good moment to understand **stack vs heap** memory:

- **The stack** is a small, very fast region of memory tied to function calls. Local variables with a fixed size known at compile time (like `let sum: i32 = 0` or `const score: u8 = 88`) live on the stack. When a function returns, its stack space vanishes in one CPU instruction.
- **The heap** is a larger pool of memory for data whose size can grow at runtime, such as a `u8[]` array that you call `.push(...)` on. When an array goes out of scope in Jolt, the compiler automatically frees its heap buffer for you (you will explore this in depth in [4. Ownership in Practice](04-ownership-in-practice.md)).

Jolt provides `for`, `for...of`, `while`, and `do...while` loops. Create `loops.jt` to try arrays and loops together:

```ts
function main(): void {
  const scores: u8[] = [72, 85, 91];
  scores.push(64);
  scores.push(98);

  // Iterate over elements directly with for...of.
  let total: i32 = 0;
  for (const score of scores) {
    total += score as i32;
  }

  // Indexed loop using scores.length.
  let highest: u8 = 0;
  for (let i = 0; i < scores.length; i += 1) {
    if (scores[i] > highest) {
      highest = scores[i];
    }
  }

  // while loop: count down how many scores are above 80.
  let index = scores.length - 1;
  let above80: i32 = 0;
  while (index >= 0) {
    if (scores[index] > 80) {
      above80 += 1;
    }
    index -= 1;
  }

  console.log(
    `count=${scores.length}, total=${total}, highest=${highest}, above80=${above80}`,
  );
}
```

Run `jolt run loops.jt`:

```text
count=5, total=410, highest=98, above80=3
```

Because `scores.length` is signed, `index >= 0` and `index -= 1` work naturally even when `index` reaches `-1` (unlike unsigned lengths, which wrap around on underflow). If you ever index out of bounds with `scores[99]`, Jolt stops the program safely instead of reading arbitrary memory; use `scores.at(i)` when an index might be out of range and you want `null`.

## Step 5: Functions, `if`/`else`, and `switch`

A function starts with `function`, lists typed parameters, declares a return type, and returns a value on every path (unless its return type is `void`). Functions can appear anywhere at the top level of a file, including below `main`.

`switch` compares a value against `case` branches using `===` (value equality; Jolt does not have `==`). Unlike some languages, each `case` falls through until `break` or `return`, and every `case` has its own block scope.

## Step 6: Build a grade report calculator

Now let's combine everything from this lesson into a working program. Create `grades.jt`:

```ts
function letterGrade(score: u8): string {
  if (score >= 90) {
    return "A";
  } else if (score >= 80) {
    return "B";
  } else if (score >= 70) {
    return "C";
  } else if (score >= 60) {
    return "D";
  } else {
    return "F";
  }
}

function gradeRemark(letter: string): string {
  switch (letter) {
    case "A":
      return "excellent";
    case "B":
      return "good";
    case "C":
      return "satisfactory";
    case "D":
      return "needs review";
    default:
      return "retake required";
  }
}

function printReport(students: string[], scores: u8[]): void {
  if (scores.length === 0) {
    console.log("No scores recorded.");
    return;
  }

  let total: i32 = 0;
  let passed: i32 = 0;
  let minScore: u8 = scores[0];
  let maxScore: u8 = scores[0];

  for (let i: isize = 0; i < scores.length; i += 1) {
    const name = students[i];
    const score = scores[i];
    const letter = letterGrade(score);
    const remark = gradeRemark(letter);

    console.log(`${name.padEnd(8, " ")} ${score}  ${letter}  (${remark})`);

    total += score as i32;
    if (score >= 60) {
      passed += 1;
    }
    if (score < minScore) {
      minScore = score;
    }
    if (score > maxScore) {
      maxScore = score;
    }
  }

  const average = total / scores.length;
  console.log("---");
  console.log(`Students: ${scores.length} (${passed} passed)`);
  console.log(`Average:  ${average.toFixed(1)}`);
  console.log(`Range:    ${minScore} to ${maxScore}`);
}

function main(): void {
  const students = ["Ada", "Grace", "Linus", "Ken", "Barbara"];
  const scores: u8[] = [96, 84, 73, 55, 91];
  printReport(students, scores);
}
```

Format, check, and run `grades.jt`:

```bash
jolt fmt grades.jt
jolt check grades.jt
jolt run grades.jt
```

You should see:

```text
Ada      96  A  (excellent)
Grace    84  B  (good)
Linus    73  C  (satisfactory)
Ken      55  F  (retake required)
Barbara  91  A  (excellent)
---
Students: 5 (4 passed)
Average:  79.8
Range:    55 to 96
```

Try experimenting with `grades.jt`:

- Add a sixth student and score to the arrays and re-run.
- Change one score to `300` and run `jolt check grades.jt` to see Jolt catch out-of-range `u8` literals at compile time.

## What you learned

You used `const` and `let`, chose exact integer widths (`u8`, `i32`, `isize`) alongside `number`, worked safely with UTF-8 strings and `StringPos`, stored data in heap-allocated `T[]` arrays, and structured logic with functions, `if`/`else`, loops, and `switch`.

## Next steps

- Continue to [3. Types, Objects & Errors](03-types-objects-and-errors.md) to group related fields into objects and classes, represent missing values with `T?`, and handle bad input safely with `Result<T, E>`.
- For complete operator precedence, scoping, and loop rules, see [Syntax Reference](../reference/syntax.md).
- For every numeric method, string method, and collection type, see [Types Reference](../reference/types.md).
