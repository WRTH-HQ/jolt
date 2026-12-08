# Errors in Jolt

Status: design sketch. Nothing here is implemented yet.

Jolt keeps `throw`, `try`, `catch` and `finally`. What changes is underneath:
the compiler knows exactly which errors every function can throw, and a
thrown error is returned like an ordinary value instead of unwinding the
stack.

## Throwing and catching

Anything thrown must satisfy `Error`, which means having a `message: string`.

```ts
class ParseError implements Error {
  constructor(public message: string, public line: number) {}
}

function parseConfig(text: string): Config {
  if (text.length === 0) throw new ParseError("empty file", 1);
  ...
}

function readConfig(path: string): Config {
  const text = fs.readFile(path);     // can throw IoError
  return parseConfig(text);           // can throw ParseError
}

function main(): void {
  try {
    start(readConfig("app.conf"));
  } catch (e) {                       // e: IoError | ParseError
    if (e instanceof ParseError) {
      console.error(`line ${e.line}: ${e.message}`);
    } else {
      console.error(`cannot read config: ${e.message}`);
    }
  }
}
```

This is valid TypeScript apart from `implements Error`.

## What the compiler adds

- **It knows what each function throws.** The set is inferred from the body
  and shown on hover: `readConfig(path: string): Config throws IoError |
  ParseError`.
- **`catch (e)` is typed.** `e` is the union of everything the `try` block
  can throw, not `unknown`. Narrow it with `instanceof` or a `switch`.
- **A function that takes a callback** throws whatever the callback throws,
  so `lines.map((l) => parseLine(l))` passes `ParseError` through.
- **Uncaught errors** that reach `main` print the error and exit with a
  failure code.

You may write the clause yourself to pin it down. The compiler then checks
the body against it:

```ts
function readConfig(path: string): Config throws IoError | ParseError { ... }
```

Signatures with no body must declare what they throw. An unmarked one throws
nothing:

```ts
interface Parser {
  parse(text: string): Ast throws ParseError;
}
type Handler = (req: Request) => Response throws HttpError;
```

## Cost

A function that can throw returns either its result or the error, the way
Rust's `Result` does. `try` is a branch on that return value. There are no
unwinding tables and no cost on the success path beyond the branch.

## Cleanup

Every owned value is freed and every `[Symbol.dispose]()` runs when a scope
is left, whether by `return`, by `throw`, or by falling off the end. `finally`
exists for familiarity and is rarely needed.

```ts
function copy(from: string, to: string): void {
  const src = File.open(from);
  const dst = File.create(to);       // if this throws, `src` is closed
  dst.write(src.readAll());          // if this throws, both are closed
}
```

## Errors and bugs are different things

| Kind      | Examples                                             | What happens                        |
| --------- | ---------------------------------------------------- | ----------------------------------- |
| **Error** | File missing, bad input, network down                | `throw`; the caller can `catch` it  |
| **Bug**   | Index out of range, integer overflow, `!` on `null`, failed `assert` | The program stops with a message and stack trace |

Bugs cannot be caught with `try`. A program that has hit one is in a state
its author did not plan for, and carrying on is how memory-safe programs
still corrupt data.

## `null` or `throw`

- Return `T?` when "nothing there" is a normal answer: `map.get(key)`,
  `items.find(...)`.
- `throw` when the operation failed and the caller needs to know why.

## Open questions

- **Marking calls.** Whether a compiler flag should require `try` in front
  of each call that can throw, as Swift does, so failure points are visible
  when reading.
- **Bug isolation.** Whether a server may confine a bug to one task and keep
  serving, instead of stopping the whole program.
- **Stack traces on thrown errors.** Capturing one costs time on every
  `throw`; it may need to be opt-in.
