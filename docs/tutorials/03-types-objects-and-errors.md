# 3. Types, Objects & Errors

In the last lesson, we kept student names and scores in two separate parallel arrays (`students` and `scores`), which is fragile because the two arrays can easily drift out of sync. In this lesson, you will group related data into object types, classes, interfaces, enums, optionals, and generics, and handle invalid input safely with `Result<T, E>` instead of crashing.

By the end, you will build a complete expense line parser and ledger summary program.

## Step 1: Object types and optional values (`T?` and `null`)

A `type` declaration defines a fixed shape of named fields. In Jolt, plain objects are stored **inline** rather than allocating a separate heap block for every object. An array of 1,000 `Expense` objects sits in one contiguous block of memory, which is fast for the CPU cache to scan.

Sometimes a field is genuinely absent, such as an optional note on an expense. Jolt has one absent value: `null` (there is no `undefined`). Mark a nullable field with `?`:

```ts
type Expense = {
  title: string;
  amount: number;
  note: string?;
};

function formatExpense(e: Expense): string {
  const extra = e.note !== null ? ` [${e.note}]` : "";
  return `${e.title}: $${e.amount.toFixed(2)}${extra}`;
}

function main(): void {
  const coffee: Expense = { title: "Coffee", amount: 4.5, note: "morning latte" };
  const bus: Expense = { title: "Bus fare", amount: 2.25 };

  console.log(formatExpense(coffee));
  console.log(formatExpense(bus));
  console.log(`bus note fallback: ${bus.note ?? "none"}`);
}
```

Save this as `objects.jt` and run `jolt run objects.jt`:

```text
Coffee: $4.50 [morning latte]
Bus fare: $2.25
bus note fallback: none
```

Notice how `T?` keeps null bugs out of your program:

- Optional fields (`note: string?`) can be omitted in an object literal; they default to `null`.
- You cannot interpolate a `string?` directly into `` `${bus.note}` `` or call `bus.note.trim()` without checking it first. Either narrow with `if (e.note !== null)`, use optional chaining `e.note?.trim()`, or provide a fallback with `e.note ?? "none"`.

## Step 2: Enums for fixed categories

If an expense category were stored as a plain `string`, a typo like `"fod"` would compile silently. An `enum` defines a closed set of named values. Because the compiler knows every possible variant, a `switch` over an `enum` is checked for exhaustiveness: if you add a new variant later, the compiler points out every `switch` that needs to handle it.

```ts
enum Category {
  Food = "food",
  Transport = "transport",
  Supplies = "supplies",
}

function categoryLabel(cat: Category): string {
  switch (cat) {
    case Category.Food:
      return "Food & Drink";
    case Category.Transport:
      return "Transport";
    case Category.Supplies:
      return "Supplies";
  }
}

function main(): void {
  console.log(categoryLabel(Category.Food));
  console.log(categoryLabel(Category.Transport));
}
```

Notice there is no `default:` branch in `categoryLabel`, yet the compiler accepts it because every `Category` member is covered.

Jolt supports three ways to write an `enum`:

- **String enum** (shown above): each member holds a string value.
- **Plain numeric enum**: omit the values and Jolt numbers them `0, 1, 2, ...` automatically (just like TypeScript), stored as `number`.
- **Sized integer enum**: add a backing integer type like `: u8`, `: i8`, or `: u16` when you want exact byte size in a struct, binary protocol, or C interface:

```ts
enum Priority {
  Low,
  Medium,
  High,
}

enum PacketKind: u8 {
  Ping = 1,
  Data = 2,
  Close = 3,
}

function main(): void {
  const p = Priority.High;
  const kind = PacketKind.Data;
  console.log(`priority=${p}, packet=${kind}`);
}
```

See [Types & Collections](../reference/types.md#enums) for the full list of backing integer types.

## Step 3: Classes and interfaces

When you want to bundle data with private invariants and methods, use a `class`. Like plain objects, class instances are stored inline (`new Ledger()` does not allocate on the heap unless its fields do, such as a growable array).

Jolt does not have class inheritance (`extends` between classes). Instead, you share behavior through **interfaces** and composition. An `interface` lists the public fields and methods a type must provide, and `implements` asks the compiler to verify conformance right at the class definition.

```ts
interface Summarizable {
  summary(): string;
}

class BudgetCounter implements Summarizable {
  private total: number = 0;
  private count: i32 = 0;

  add(amount: number): void {
    this.total += amount;
    this.count += 1;
  }

  summary(): string {
    return `${this.count} items totaling $${this.total.toFixed(2)}`;
  }
}

function printSummary(item: Summarizable): void {
  console.log(item.summary());
}

function main(): void {
  const counter = new BudgetCounter();
  counter.add(4.5);
  counter.add(12.0);
  printSummary(counter);
}
```

Because `printSummary` is called with a concrete `BudgetCounter`, Jolt specializes `printSummary` at compile time with zero runtime indirection.

## Step 4: Generics

Suppose you want a helper function that counts how many elements in any array match a condition, whether the array holds numbers, strings, or `Expense` objects. Writing a generic function with a type parameter `<T>` lets you write the logic once. Jolt compiles a specialized native version for each concrete type you use (this is called **monomorphization**), so generics have no runtime boxing overhead.

```ts
function countWhere<T>(items: T[], check: (item: T) => boolean): i32 {
  let count: i32 = 0;
  for (const item of items) {
    if (check(item)) {
      count += 1;
    }
  }
  return count;
}

function main(): void {
  const nums: i32[] = [3, 12, 7, 25, 9];
  const words = ["tea", "espresso", "bus", "notebook"];

  console.log("numbers >= 10:", countWhere(nums, (n) => n >= 10));
  console.log("long words:", countWhere(words, (w) => w.byteLength > 4));
}
```

When a generic function needs to compare values with `===` or `<`, constrain the type parameter with a built-in interface such as `<T extends Equatable>` or `<T extends Comparable>`.

## Step 5: Handling errors safely with `Result<T, E>`

In many languages, functions signal failure by throwing exceptions. If a caller forgets to wrap a call in a `try/catch` block, the program crashes at runtime.

Jolt has no exceptions and no `throw` statement. A function that can fail returns `Result<T, E>`, where `T` is the success type and `E` is the error type:

- Return `Ok(value)` when the operation succeeds.
- Return `Err(error)` when it fails.
- Every error class can implement the built-in `Error` interface (`readonly message: string`).

The compiler refuses to let you ignore a `Result`. At the call site, you choose between two keywords:

- **`try expr`:** If `expr` is `Ok(v)`, unwrap `v`. If it is `Err(e)`, return `Err(e)` immediately from the current function.
- **`expr catch ...`:** Handle the error right here, either by supplying a fallback value (`parsePort(s) catch 8080`), running an early-exit block (`catch (e) { ...; return; }`), or computing a fallback with an arrow (`catch (e) => ...`).

```ts
class ParseError implements Error {
  constructor(
    public readonly message: string,
    public readonly line: i32,
  ) {}
}

function parseAmount(raw: string, line: i32): Result<number, ParseError> {
  const parsed = number.parse(raw.trim());
  if (parsed === null) {
    return Err(new ParseError(`invalid amount "${raw.trim()}"`, line));
  }
  if (parsed <= 0) {
    return Err(new ParseError("amount must be positive", line));
  }
  return Ok(parsed);
}

function parseWithTax(raw: string, line: i32): Result<number, ParseError> {
  const base = try parseAmount(raw, line);
  return Ok(base * 1.1);
}

function main(): void {
  const safeValue = parseWithTax("20.00", 1) catch 0;
  console.log(`with tax: $${safeValue.toFixed(2)}`);

  const bad = parseWithTax("free", 2) catch (e) {
    console.log(`line ${e.line}: ${e.message}`);
    return;
  };
  console.log(bad);
}
```

Run this snippet and you will see:

```text
with tax: $22.00
line 2: invalid amount "free"
```

Notice what happened in `parseWithTax`: `try parseAmount(raw, line)` passed the `ParseError` straight up to the caller without boilerplate `if (!res.ok) return res;` checks. And in `main`, `catch` handled the error cleanly without crashing.

## Step 6: Build the expense parser

Let's bring objects, optionals, enums, classes, interfaces, generics, and `Result<T, E>` together into a complete expense parser. Each input line has the format `title,amount,category[,note]`.

Create `expenses.jt`:

```ts
enum Category {
  Food = "food",
  Transport = "transport",
  Supplies = "supplies",
}

type Expense = {
  title: string;
  amount: number;
  category: Category;
  note: string?;
};

class ParseError implements Error {
  constructor(
    public readonly message: string,
    public readonly line: i32,
  ) {}
}

interface Reportable {
  report(): string;
}

function countMatching<T>(items: T[], predicate: (item: T) => boolean): i32 {
  let count: i32 = 0;
  for (const item of items) {
    if (predicate(item)) {
      count += 1;
    }
  }
  return count;
}

function parseCategory(raw: string, line: i32): Result<Category, ParseError> {
  switch (raw.trim().toLowerCase()) {
    case "food":
      return Ok(Category.Food);
    case "transport":
      return Ok(Category.Transport);
    case "supplies":
      return Ok(Category.Supplies);
    default:
      return Err(new ParseError(`unknown category "${raw.trim()}"`, line));
  }
}

function parseExpenseLine(raw: string, line: i32): Result<Expense, ParseError> {
  const parts = raw.split(",");
  if (parts.length < 3 || parts.length > 4) {
    return Err(new ParseError("expected title,amount,category[,note]", line));
  }

  const title = parts[0].trim();
  if (title === "") {
    return Err(new ParseError("title cannot be empty", line));
  }

  const amount = number.parse(parts[1].trim());
  if (amount === null || amount <= 0) {
    return Err(new ParseError(`invalid amount "${parts[1].trim()}"`, line));
  }

  const category = try parseCategory(parts[2], line);

  let note: string? = null;
  const rawNote = parts.at(3);
  if (rawNote !== null && rawNote.trim() !== "") {
    note = rawNote.trim();
  }

  return Ok({ title, amount, category, note });
}

class Ledger implements Reportable {
  private entries: Expense[] = [];

  record(entry: Expense): void {
    this.entries.push(entry);
  }

  totalFor(cat: Category): number {
    let sum = 0;
    for (const e of this.entries) {
      if (e.category === cat) {
        sum += e.amount;
      }
    }
    return sum;
  }

  report(): string {
    let grandTotal = 0;
    for (const e of this.entries) {
      grandTotal += e.amount;
    }
    const noted = countMatching(this.entries, (e) => e.note !== null);
    return [
      `Recorded ${this.entries.length} expenses (${noted} with notes)`,
      `  Food:      $${this.totalFor(Category.Food).toFixed(2)}`,
      `  Transport: $${this.totalFor(Category.Transport).toFixed(2)}`,
      `  Supplies:  $${this.totalFor(Category.Supplies).toFixed(2)}`,
      `  Total:     $${grandTotal.toFixed(2)}`,
    ].join("\n");
  }
}

function main(): void {
  const lines = [
    "Coffee, 4.50, food, morning latte",
    "Metro pass, 2.75, transport",
    "Bad line without commas",
    "Notebook, 6.20, supplies, graph paper",
    "Lunch, -3.00, food",
    "Mystery, 9.99, magic",
  ];

  const ledger = new Ledger();
  let lineNo: i32 = 0;

  for (const line of lines) {
    lineNo += 1;
    const parsed = parseExpenseLine(line, lineNo);
    if (!parsed.ok) {
      console.log(`Skipped line ${parsed.error.line}: ${parsed.error.message}`);
      continue;
    }
    const entry = parsed.value;
    const noteText = entry.note !== null ? ` (${entry.note})` : "";
    console.log(`Added: ${entry.title} - $${entry.amount.toFixed(2)}${noteText}`);
    ledger.record(entry);
  }

  console.log("---");
  console.log(ledger.report());
}
```

Run `jolt check expenses.jt` and `jolt run expenses.jt`:

```text
Added: Coffee - $4.50 (morning latte)
Added: Metro pass - $2.75
Skipped line 3: expected title,amount,category[,note]
Added: Notebook - $6.20 (graph paper)
Skipped line 5: invalid amount "-3.00"
Skipped line 6: unknown category "magic"
---
Recorded 3 expenses (2 with notes)
  Food:      $4.50
  Transport: $2.75
  Supplies:  $6.20
  Total:     $13.45
```

Every malformed line is caught, reported with its exact line number, and skipped without crashing the program.

## What you learned

You modeled structured data with `type`, `class`, `interface`, `enum`, `T?`, and generics, and handled recoverable failures explicitly with `Result<T, E>`, `Ok`, `Err`, `try`, `catch`, and `.ok`.

## Next steps

- Continue to [4. Ownership in Practice](04-ownership-in-practice.md) to see how Jolt tracks ownership of objects like `entry` in `ledger.record(entry)` and frees memory automatically without a garbage collector.
- For the design behind `Result` vs runtime bugs, read [Errors and Safety](../explanation/errors-and-safety.md).
- For full details on types and error rules, see [Types Reference](../reference/types.md) and [Errors and Concurrency Reference](../reference/errors-and-concurrency.md).
