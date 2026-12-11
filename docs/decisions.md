# Design decisions

Status: design sketch. Nothing here is implemented yet.

This is the record of what Jolt is, what has been decided, and why. When two
documents disagree, this one wins.

## Purpose

Jolt lets a JavaScript or TypeScript developer write system software:
command-line tools, servers, databases, drivers, runtimes. It should feel
like home to read and write, be memory safe and resource safe without a
garbage collector, and run close to the speed of Rust.

## Principles

Every decision below is tested against these five, in this order.

1. **A TypeScript developer is welcome, and Jolt is its own language.**
   Jolt uses TypeScript's syntax, and the method names that developer types
   from memory: `map`, `filter`, `push`, `split`, `trim`, `includes`,
   `Map`, `Set`, `Math`, `console`. That is all "looks like TypeScript"
   means. Jolt is a low-level language. It does not copy Node's runtime or
   JavaScript's historical quirks, and it hides nothing that a high-level
   language hides: no allocation, no global state, and no failure inside a
   value.
2. **A familiar spelling that would behave differently is a compile
   error**, with a message that says what to write instead. The same code
   must never silently do something else. The known exceptions are listed
   under [where the same code differs](#where-the-same-code-still-differs).
3. **Safe by default.** Memory bugs, data races and leaked resources are
   prevented by the compiler. The escape hatch is opt-in per package.
4. **Costs are visible.** Heap allocation always shows in a type name, and
   objects are never copied unless the code says `.clone()`. A part of
   something is a borrow of it, not a copy.
5. **One way to do each thing.** A small language is easier to learn than a
   flexible one.

## Agreed with the project owner

These are fixed. Later design work builds on them and does not reopen them.

| Area            | Decision                                                                  |
| --------------- | ------------------------------------------------------------------------- |
| Syntax          | TypeScript syntax wherever possible                                       |
| Memory          | No garbage collector; ownership and borrowing                             |
| Primitive types | `string`, `number` (an `f64`), `boolean`, plus `i8`…`i64`, `u8`…`u64`, `f32`, `f64` |
| Removed types   | No `any`, `unknown` or `undefined`; `null` stays                          |
| Optional        | `x: string?`, not `x?: string`                                            |
| `!`             | Kept: `x!` on an optional, checked at run time                            |
| Generics        | TypeScript syntax, compiled per concrete type                             |
| Errors          | `Result<T, E>`, with `try f()` and `f() catch ...`; no exceptions          |
| Equality        | `===` compares contents; `==` is removed                                  |
| Concurrency     | TypeScript syntax, Go-style tasks and channels, Rust-style safety: `async`/`await`, `spawn`, `Channel<T>`, `Shared<T>` |
| `Promise.all`   | Stops at the first failure; there is no `tryAll`                          |
| References      | Borrows work as in Rust for parameters, locals and results, with no annotations |
| `unsafe`        | Allowed only in packages that opt in                                      |
| Backend         | LLVM from the start, not C output first. See [roadmap](roadmap.md)        |
| Compiler        | Written in Rust first, rewritten in Jolt once Jolt can compile it. See [roadmap](roadmap.md) |
| Compiler architecture | Deep modules connected by queries, and one implementation of each piece of logic. See [roadmap](roadmap.md#deep-modules-connected-by-queries) |
| Compiler messages | As exact as the Rust compiler's: what is wrong, where, the other places involved, and the fix. Written in Jolt's own terms; a message never mentions another language. See [roadmap](roadmap.md#compiler-messages) |
| Versions        | `0.M.R`: `M` is the milestone, `R` counts releases inside it. `1.0.0` is not tied to a milestone: the owner declares it when the language is stable. See [roadmap](roadmap.md#versions) |
| What "looks like TypeScript" means | TypeScript's syntax and the method names a TypeScript developer types from memory, and nothing more. Jolt is its own low-level language: no copy of Node's runtime, none of JavaScript's historical quirks, no hidden allocation, no hidden global state, no failure hidden inside a value. A familiar spelling that would behave differently is a compile error with a fix. See [the library, corrected](#the-library-corrected) |

### The library, corrected

The owner's correction to what step 4 built, after its first version
followed Node too closely. Each row is applied in a release of its own, and
[the roadmap](roadmap.md#where-the-work-stands) says which are built. Until
a row is built, the rows under [designer decisions](#designer-decisions)
that it replaces say what the compiler does.

| Area | Decision |
| ---- | -------- |
| Program arguments | `args()` from `std/os` gives the arguments alone, and `program()` the path of the program. There is no list with the tool and the program in front. `process.argv` is a compile error whose help names `args()` |
| Text to number | `number.parse(text)` gives a `number?`, and `i32.parse(text)`, `u8.parse(text, 16)` and the other sized types a `T?`. The whole string must be the number: no spaces, no text after it, no empty string, and a whole number that does not fit its type is `null`. A `T?` and not a `Result`, because there is one way to fail and `??` gives a default. `Number(x)`, `parseInt` and `parseFloat` are compile errors that name the new call |
| No `process` | Arguments, exit and environment come from an import: `args`, `program`, `exit` and `env` in `std/os`. There is no `process` name, and any `process.x` is a compile error that names the import |
| `console` | Jolt's print and log, there with no import. `console.log` writes a line to standard output and `console.error` one to standard error. `console.warn`, `console.info`, `console.debug` and `console.trace` write log lines with a level, `trace` the lowest, and no stack trace. `debug` and `trace` are off unless `JOLT_LOG` turns them on. Arguments are always worked out |
| Values as text | A simple, stable format of Jolt's own, and not the text Node's inspector writes: one line, a value written the way it is written in code. `Map`, `Set`, `Ok` and `Err` print in it |
| A part of an array | A view, never a copy. `slice` gives a `View<T>` for every element type, with no allocation. `filter` gives a lazy view, which has no `length` and no `[i]`, and has `count()`. `find`, `at` and `Map.get` give the element where it is. The original cannot change length or be replaced while a view is in use. A copy is asked for with `.clone()` |
| Writing through a view | Needs a `mut` view, written with `mut` in front of the expression that makes it: `const part = mut numbers.slice(1, 3)`. Without it, `part[0] = 99` is a compile error whose help offers `.clone()` or a `mut` view. A `mut` view is exclusive: while it is in use the original is neither read nor written through another name. Changing a field of an object reached through a view needs no `mut`, as for any second name |
| A view of an array with no name | Cannot be kept past its statement: a compile error, with the fix to name the array first or add `.clone()` |
| `NaN` and `Infinity` | Not names on their own. `Number.NaN`, `Number.POSITIVE_INFINITY` and `Number.NEGATIVE_INFINITY` stay, and the bare names are a compile error with that fix |
| `Math.random` | Keeps state the program cannot see, so it is `random` from `std/random`, and `Math.random()` is a compile error with that fix |
| `std/fs` | `readText(path)`, `writeText(path, text)` and `exists(path)`: names of their own for functions that wait and deal in text. `readFile` and `writeFile` are a compile error on import, with the fix. An `IoError` has a `kind`, one of `"not-found"`, `"denied"`, `"not-text"` and `"other"` |
| A number as text | One text wherever a number is written, and `-0` is written `-0`. `toFixed` always writes fixed digits |
| Counts | A count that is not a whole number from zero up is the bug `invalid-count`: `repeat(2.9)`, `padStart(3.5)`, `first(-2)`, `toFixed(1.5)`. `at(-1)` and `slice(-2)` go on counting from the end |
| `Math.round` | Stays as it is, a number halfway between two going to the one above, as Jolt's own rule |
| A part of a string | Shares the bytes of the string it is cut from: `slice`, `trim`, `split`, `first`, `last` and `charAt` copy nothing |
| `Map.keys`, `Map.values`, `Set.values` | Views, not new arrays |
| `expect(value)` | Borrows the value |
| `sort` with a function | One working buffer inside the runtime, which the docs name |
| `Map` and `Set` | Find a key through a hash table |
| Kept | The array and string method names, `Map`, `Set`, `Math`, `test` and `expect`, `toFixed`, and the differences already there: `indexOf` gives `null`, `sort()` needs a function for numbers, `replace` does not read `$&`, `StringPos`, `reduce` needs a value to start from |

## The `mut`, `own` and `ref` question

These three words mark how a function uses an argument (`mut` changes it,
`own` keeps it) and whether a result is a borrow (`ref`). The question was
whether they should exist at all, and if so under what names. It was examined
from eight directions.

| Angle            | Question                                    | Finding |
| ---------------- | ------------------------------------------- | ------- |
| **Necessity**    | Can the compiler always work it out?        | No. An interface method, a stored callback type and a C declaration have no body to read. Reading every implementation instead fails for libraries, where implementations are written later by someone else. |
| **Frequency**    | How often does a developer type them?       | Rarely. They are needed in the three places above, and on a function that takes an argument over and hands it back. Ordinary functions, methods, locals and callbacks passed as arguments are all inferred. |
| **Familiarity**  | Will a TypeScript developer recognise them? | `mut` reads as "mutate", a word the JS world already uses (state mutation, GraphQL mutations). A modifier before a parameter name matches `constructor(private x: T)`. |
| **Alternatives** | Is there a better spelling?                 | Type-style (`Mut<T>`, `Owned<T>`) looks like a type that could go in a field, which it cannot. Swift's `inout` / `consuming` are longer. `take` is ambiguous, since every function "takes" parameters. `move` and `keep` were close; `own` wins because the concept is called ownership everywhere else. |
| **Reading**      | Does a signature read as a sentence?        | `write(mut this, own chunk: Bytes)` reads "changes this, owns chunk". |
| **Tooling**      | How does a developer learn them?            | The editor shows inferred modes with the same words (`archive(own u)`), so they are learned by reading before they are ever typed. |
| **Safety**       | What does an unmarked parameter mean?       | The least access: read-only. Forgetting a word can only make a signature stricter, never unsafe. |
| **Evolution**    | What if this turns out wrong?               | Adding a word later is easy; removing one breaks code. So the set is kept at three and nothing else is added. |

**Decision: keep `mut`, `own` and `ref`, and narrow where they are needed.**

- **Written** on interface methods, function types stored in fields, and C
  declarations. Also `own` on a function that takes an argument over and
  returns it or part of it, since returning part of a parameter is otherwise
  a borrow.
- **Inferred** everywhere else, including exported functions.
- **The same three words describe closures.** A function type is unmarked
  (the closure only reads what it captured), `mut` (it changes it) or `own`
  (it gives it away, so it runs once). Nothing new was added for closures.
- **Callbacks passed as arguments take their modes from the closure.**
  `items.forEach((x) => { x.count += 1; })` works without `forEach`
  declaring anything, because the compiler builds `forEach` for that closure.
- **Exported functions are inferred like any other.** A library author who
  wants to promise a signature writes the words on it, and the compiler
  holds the body to them. There is no generated declaration file: the
  compiler reads library source directly, as Rust and Go do.

## Designer decisions

Made after the owner handed over the remaining design. Each lists the
principle it follows.

| Topic | Decision | Why |
| ----- | -------- | --- |
| Integers with `number` | An integer converts to `number` automatically when mixed with one, and a smaller integer to a larger one of the same kind. Everything else needs `as`. | `sum / items.length` must work (1). Widening is exact up to 2^53, the same limit TypeScript has. |
| Division | `/` always gives a `number`. Whole-number division is `a.div(b)`. | `items.length / 2` gives `2.5` in TypeScript and must not quietly give `2` here (2). |
| `as` | Checked: a value that does not fit, or is not a whole number, stops the program. | No silent truncation (3). |
| Indexing with a `number` | Allowed; a value that is not whole stops the program, like an index out of range. | Every signature ported from TypeScript says `number` for an index. |
| Bit operators | Need a sized integer type the code names, `usize` and `isize` included. An error on `number` and on inferred integers. A shift may be by an inferred integer. | TypeScript works at 32 bits; no other width matches it silently (2). |
| Shape parameters | Field types must match exactly; only public fields count. | TypeScript lets a `{ kind: string }` parameter relabel a union (3). |
| Constructors | Every field is set before `this` is used. | No uninitialised memory (3). |
| Number literals | `let i = 0` takes its type from how `i` is used, and is a `number` if nothing decides. | The ordinary `for (let i = 0; i < arr.length; i++)` loop must compile (1). |
| Lengths and indices | Signed (`isize`), as in Go and Swift. | `arr.length - 1` on an empty array, counting down to `i >= 0` and `a.length - b.length` must behave as in TypeScript, not stop the program (2). |
| Division by zero | `/` gives `Infinity` or `NaN`, as in TypeScript. `.div` and `%` on integers stop the program. | `/` is the TypeScript operator and keeps its behaviour (2). |
| Arithmetic on `f32` | Two `f32` values give an `f32`, also with `/`. | `/` gives a `number` so that whole numbers are never cut short without a word (2), and an `f32` divided by an `f32` is cut by nothing. An `as f32` after every division would be the cost of a rule with no use here. |
| `f32` and the other number types | An `f32` becomes a `number` unasked. From a `number`, and to or from an integer, `as` is written; to an `f32` it gives the nearest one and stops nothing. | Only the first of these loses nothing. Rounding is what an `f32` is chosen for, so `as f32` does not stop the program as `as i32` does, and a value too large is `Infinity` as `Math.fround` gives (1). |
| A literal as an `f32` | A number literal given to an `f32`, or beside one in an operator, is an `f32`. Any other `number` needs `as`. | `const gain: f32 = 0.5` and `gain * 2` must not need a conversion (1). A literal says nothing about its size, so nothing is lost without being seen (2). |
| An `f32` as text | The fewest digits that read back as the same `f32`: `0.1`, not `0.10000000149011612`. | The longer text is the `number` nearest to it, which is another value. Each number type is written as itself. |
| Searches | `indexOf` and similar return `null` when nothing is found, not `-1`. | Comparing with `-1` becomes a compile error instead of a check that is easy to get wrong (2). |
| Truthiness | A condition must be a `boolean` or an optional object. `if (count)` and `if (name)` are errors. | `0` and `""` being false is a known bug source, and an error is better than a guess (2). |
| `arr[i]` and `arr.at(i)` | `arr[i]` out of range is a bug and stops the program. `arr.at(i)` returns `T?`. | TypeScript returns `undefined`, which Jolt does not have (2). `at` already exists in JavaScript. |
| Strings | UTF-8. A character is one Unicode code point. `s.length` and `s[i]` are errors. A position in a string is a `StringPos` that comes from a search or a step, never a plain number. | JavaScript counts UTF-16 units, so any numeric position would differ silently (2). |
| Absent and `null` | One thing. A left-out `T?` field is `null`; a spread never puts a `null` over a value; a default applies to `null`; there is no optional of an optional. | Jolt has one "no value". The remaining differences are in the table below. |
| `null` checks on a plain `T` | `x!`, `x?.y`, `x ?? y`, `x ??= y` and `x === null` are compile errors when the type of `x` is not a `T?`. | Code that can never run hides a mistake about what `x` is (3). TypeScript rejects the comparison and leaves the rest to a lint rule. |
| A `T?` as text | `console.log` prints `null`. `+` beside a string and `${}` do not take a `T?`. | `"Hello " + name` printing `Hello null` is a bug nobody asked for (2). |
| `null` as a first value | `let x = null` is an error; the type is written, as in `let x: number? = null`. | `null` alone gives the variable no type, and every type has a fixed layout. |
| `switch` cases | Each case is a block of its own, so a `let` in one case is not visible in the next. | A case that is jumped to would read a variable that never got its value (3). The error is at compile time, so nothing differs silently (2). |
| `T \| null` | Accepted, and the same type as `T?`. | Every TypeScript file writes it (1). |
| A module-level constant started with a whole-number literal | `const LIMIT = 10` at the top of a file is a `number`. An integer type is written: `const LIMIT: u8 = 10`. | A local variable takes its type from its first use, a few lines below it. A constant is used by every function in the file, and a type decided by whichever comes first would change when two functions swap places (2). |
| `typeof` on the number types | `"number"` for each of them, and a union holds one number type at most. | A second name such as `"i32"` would be a silent difference for code that checks for `"number"` (2). With one name, two number types in a union could not be told apart. |
| The type of `typeof x` | The set of the strings it can give for `x`: `"number" \| "string"` for a `string \| number`. | A misspelt name, and a check that can never be true, are found while compiling (2). TypeScript accepts both. |
| `typeof null` | `"object"`, as in JavaScript, and so one of the strings `typeof` can give for a `T?`. | Any other answer would be a silent difference for code that checks with `typeof` (2), and a compile error would turn away `typeof x === "string"` on a value that may be `null`, which TypeScript code is full of (1). |
| A union before a check | `===`, printing and joining into a string work. Arithmetic, `<` and the rest ask for a check. | These three mean the same for every type a union holds, so nothing is hidden (4). `x + 1` would add for one type and join for the other. |
| What tells the objects of a union apart | A field that each of them has, with a different string in each. The compiler finds it, and a union without one is a compile error. | The check has to be a real one at run time, so there must be something to check (3). TypeScript accepts such a union and then cannot narrow it. |
| An object lent as a wider type | A `User` given to a parameter that takes a `User?`, or a `Circle` given to one that takes a `Shape`, is moved into a place of the wider type for the call and moved back after it. | The function is compiled once, for the layout its parameter has. Nothing else can reach the object during the call, so the move changes nothing a program can see. It costs one copy each way; a place already kept as the wider type is lent as it is (4). |
| A check that was already made | `typeof x` and `s.kind` are read as the whole union says, so asking again inside a branch is not an error. | Code that checks twice is common after a refactoring, and TypeScript accepts it (1). |
| `let x;` with no type and no value | A compile error. `let x: number;` is accepted, and read only where every way to the read has given it a value. | TypeScript makes such an `x` an `any`, which Jolt does not have. The check for a value is TypeScript's own, and here a miss would read memory nothing wrote (3). |
| A string literal as a first value | `const order = "asc"` is a `string`. A fixed set of strings is a type only where one is written: `const order: Order = "asc"`. | TypeScript gives `const` the literal's type and `let` a `string`, and one literal with two types depending on the keyword is a rule to learn (5). The error names the type to write. |
| `true` and `false` as a field's type | The field is a `boolean` that always holds that value, and two objects with `ok: true` and `ok: false` are told apart by it. `true` and `false` are not types anywhere else. | `{ ok: true; ... } \| { ok: false; ... }` is everyday TypeScript (1). A type of one `boolean` has no other use, so it is not a type of its own (5). |
| The label of a union of objects | A number that stands for the object, the same in every union that holds it. It is not the value of the field that tells the objects apart. | Two unions of the same objects can be told apart by different fields, and a function is lent a union in the place where it is kept (3). With one number for each object, that place reads the same as either union. |
| Enums | A member is a number or a string written out, and a number is not a value of an `enum`. A `switch` on one covers every member. | TypeScript takes any number for an `enum` of numbers, which lets a value with no name in (3). The `switch` rule is the one unions have (2). |
| An `enum` with a type | `enum Level: u8 { ... }` stores its values as the integer type written after the name, and a `Level` is used as that type where a number is asked for. The type is an integer type, each member is a whole number that fits it, and no member is a string. With no type written an `enum` is as before. | The owner's proposal. A systems language says how many bytes a value takes, in an object, in a file and in a call to C. TypeScript has no such form, so no code means one thing there and another here (2). `: number` and `: string` are not taken, because leaving the type out says them (5). A member that does not fit is found while compiling (3). |
| `===` with an `enum` | An `enum` value is compared only with a value of its own `enum`. Beside a number or a string, written out or held by a variable, `===` is a compile error whose help names the member. | A number is not a value of an `enum`, so the comparison would be the one place where it is treated as one (5). The name says what is meant. |
| Names of the language's types | A `type`, `interface`, `class` or `enum` cannot be named `number`, `string`, `boolean`, `void`, `never`, `f32`, `f64` or as an integer type. | A file where `number` means something else reads as TypeScript and behaves as something else (2). |
| `export` inside a function | A compile error: only a declaration at the top of a module is exported. | Nothing outside the function can reach the declaration, so the word would promise what cannot happen (2). |
| A layout nested too deep | `jolt fmt` leaves a file as it is, with an error, when the brackets its layout adds would take the code over the nesting limit. | The formatter never writes a file the compiler then refuses (3). |
| A parameter with a default | The type may be left out when the default is a number, a string, `true` or `false`. A call gives the parameter as a `T?`, and the function works the default out itself, after the parameters before it. | A signature is read without reading the function's body, so only a literal gives a type there (4). `null` stands where TypeScript has `undefined`, as agreed. |
| A union of objects and other types | `Point \| string` is one union. `typeof` says `"object"` for an object, and a field is read once that check has shown one. Each type has one number as its label in every union. | It is everyday TypeScript (1), and one label for each type keeps a union readable as any wider one (3). |
| A whole number as a field's type | The field is a `number` that always holds that number, from 0 to 4294967295, and objects with `code: 200` and `code: 404` are told apart by it. A number is not a type anywhere else. | Replies and versions are told apart this way in everyday TypeScript (1). A type of one number has no other use, so it is not a type of its own (5). |
| A check on a set of strings | `===` with one of its strings leaves that string where it is true and the other strings where it is false. Giving a variable one of the strings does not: a `let order: Order = "asc"` is still an `Order`. | The checks are everyday TypeScript (1). After `let order: Order = "asc"`, TypeScript rejects `order === "desc"` until the next assignment, which surprises more than it helps, and a narrower type changes no result (2). |
| A set of strings beside other types | `"auto" \| number` holds one of the strings or a number. `===` with one of the strings narrows, and `"auto" \| string` is `string`. | Everyday TypeScript for options such as a width (1). The string stays a small integer inside the union (4). |
| A field that every object of a union has | Read and assigned before a check when it has one type in all of them. With different types it needs the check first. | Everyday TypeScript, as `event.time` (1). TypeScript gives the differing case a union type, which would cost a check at each read; an error asks for the check once (4). |
| Unions | The field that tells the cases apart cannot be assigned. | Assigning it would relabel the data without changing it (3). |
| Views | `view(a, b)` gives a `View<T>`, a window that can change the original and cannot grow. | Zero-copy access to part of a buffer without confusing it with an array. |
| `Map` and `Set` | Keep insertion order, as in JavaScript. Keys match by contents. | Iteration order is something programs come to depend on (2). Content keys follow from `===`. |
| `sort()` | Needs a comparison function, except on strings. | JavaScript sorts numbers as text by default: `[10, 9].sort()` gives `[10, 9]`. An error is better than either answer (2). |
| Closures | One model: a closure is an object whose fields are what it captured, and calling it is a method call that reads it, changes it (`mut`) or uses it up (`own`). A function that takes a callback is checked with the closure it is given. Two extra rules: a borrow handed to a callback cannot leave it, and a kept closure takes its variables. | Replaces six separate rules, four of which had holes. Running once, one task at a time and stateful stored functions all follow from the ordinary rules for objects (5). |
| Values that hold a borrow | Views, iterators and borrowing closures may be locals and arguments, and views and iterators may be results. They are never kept. | One rule instead of three (5). |
| What a view is in the compiler | A value of two words, where its first element is and how many it has, that holds no count of the array. A view with no name is in use until the expression that makes it is worked out. `View<T>` is written as the type of a parameter, a `const` or a result. | The borrow rules keep the array as it is, so a view costs nothing to make or to pass (4). |
| What `mut` in front makes | `mut` goes in front of a call of `slice` or of an array, which gives a `mut` view of all of it. `slice` on a `mut` view gives a plain view unless `mut` is written again. A method of an array that changes its elements where they are, `reverse` or `sort`, is given the array as a `mut` view of all of it with no `mut` written. | The word is written where a view that writes is made, and nowhere else (5). Calling `numbers.sort(...)` on the array itself already says the array changes. |
| A view as a result | A function whose result type is `View<T>` returns a borrow by the rule for borrowed results, and gives the view itself, two words, to its caller. Every `return` gives a view of what the function was passed, and a view of an array of its own is `view-outlives-array`. A view given back of an array with no name cannot be kept past its statement, as for `slice`. A result is a plain view: a `mut` view is not a result yet. | One rule for a view however it is made (5), and a view of freed memory cannot be written (3). |
| What a view of an array allows | While a plain view is in use, what leaves the array it is of where it is, with the elements it has, is allowed: `[i] = value`, `reverse`, `sort`, passing it where a `mut` view is taken, and any change inside an element. A change that lets go of the array the view is of is not: replacing or growing that array, also where it is an element or a field of something else. | The view holds a start and a count, and neither goes stale (3). |
| A borrow that may be `null` | A function whose result is a `T?` and that returns a borrow gives its caller the address of the object, or no address for `null`. A name for it holds that address. Read as a value before it is checked, it is a copy that holds its own strings. Passing it, before it is checked for `null`, to a function that changes it is not built. | An element of an array has no room for a `null` beside it, so the object is lent as it is and nothing is copied or allocated (4). |
| `value?.clone()` | A copy of the object where there is one, and `null` where there is none. | It is the fix for keeping what `find`, `at` and `Map.get` lend (5). |
| What `expect(value)` gives | The value where it is kept, under the type `Expectation<T>`. That class has the value as its one field, so the two are laid out alike and the library returns the one as the other: a borrow like any that a function returns of what it is passed, checked by the same rules. For a value that holds no object the `Expectation` is built with a copy of it. Only the library can return a value as the class that holds it. | Nothing is allocated and nothing is copied (4). A class cannot hold a borrow, so an object that points at the value is not there to build. Outside the library it would make an object without its constructor (3). |
| A view as a type parameter | A compile error at the call, `type-arguments`, whose help is `.clone()`. | A `T` can be stored in a field or an array, and a view cannot (3). Before, the error came from inside the function that was called. |
| The hash table of `Map` and `Set` | The entries stay in arrays, in the order they came. Beside them is the hash of each and a table of slots, each free or holding the number of an entry. A key is looked for from the slot its hash leads to, slot after slot, up to a free one. The table has a power of two of slots, doubles when three in four are taken, and is written in Jolt in the library. `delete` closes the gap in the arrays and fills the table again. | `keys()` and `values()` are views of whole arrays, as the owner's row says, and the order is the order of the arrays, so the table adds nothing to it (5). A gap left in place would show in those views, so `delete` pays one pass. |
| The hash of a key | The compiler makes it from the parts of the value that `===` compares: the runtime hashes a number, a string and a pair, and an object is its fields in order. `0` and `-0` have one hash. It is one function, the same in every run, with no key chosen when the program starts. The library reaches it as `key.hash()`, which a program cannot write. | Keys that are equal must land in one slot (3). A key per run is state the program cannot see, and the order of a `Map` does not come from the hash, so it would buy only a defence against keys picked to collide, which make a `Map` slow and not wrong. Whether programs get `hash()` is the owner's to say. |
| A task that `spawn` starts | Is a task of its own from its first line: the function does not run on the task that called `spawn`. The task is put in the line of those that can go on, and while tasks run on one thread its turn comes when the task that started it next waits. One that is let go of before its turn never starts. | `spawn` is how code says "not on this task". Running the first part of the function on the caller, as a call of an `async` function does, would keep a long function there for all of it, on one core now and on many later (4). |
| What `spawn` makes for a function that is not `async` | One task block. It holds the variables the function uses from around it, or the function where a variable held it, and its code calls the function, which is compiled once. | One allocation, which the `Promise<T>` names (4). A block for the function and another for its task would be two for one `spawn`. |
| A variable that a task takes along | Holds nothing from there, as after any other move, so the task holds the object alone and its first `push` grows the array where it is. | The same reason as for a move in the generated code: a copy the program did not ask for, at a line that only moves (4). |
| A view and a function that outlasts its array | A function that uses a view from around it is not kept, and does not go with a task that no `await` waits for. It is the error `moved-out-of-borrow`, found by the ownership check and shown where the function uses the view. A view passed to such a task is the same error. Until this was checked, such a function was accepted and read memory that had been freed. | A view holds no count of its array, so nothing a view is in may outlast the array (3). The check is made when the program is compiled, as every rule about a view is. |
| What a task is when the program runs | One block of memory, made by the call that starts it. It holds the variables of the function that are still needed after a wait, the few words the runtime notes about the task, and the value the task gives. A `Promise<T>` is the address of that block and has one owner. A task has no stack of its own: between two waits it runs on the stack of whatever goes on with it. | One allocation for a task, and the type `Promise<T>` names it (4). A stack for each task is memory set aside that no line of the program shows. |
| What a call of an `async` function runs | The function up to the first place it has to wait at. The call returns there, with the promise. A function that never waits has run to its end when its call returns. | No step in a queue stands between a call and the first line of what it calls, so a reader follows the order on the page (4). TypeScript starts an `async` function the same way (1). |
| `await` on a promise that is done | Takes the value and goes on. The task does not give way to others there. | A wait that has nothing to wait for would be a stop the code does not show (4). It differs from TypeScript in the order of output only, which is already listed under [where the same code differs](#where-the-same-code-still-differs). |
| Who holds what a task is passed | A task that is waited for where it starts reads what it is passed where the caller keeps it. Any other task holds it itself from its start, and so does every task for a parameter its function keeps. One compiled function serves both: each call says which it is. | Rule A of [concurrency](concurrency.md), carried out without compiling every `async` function twice. A borrowing task that held a count of its own would add and take one for every call that is simply awaited (4). |
| A task that is ended at a wait | Lets go, in this order: of the promise it waits for, which ends that task first; of what the expression around the `await` had worked out and not yet used; of its variables, last declared first, with their cleanups. Then its block is freed. | The order a function leaves its scopes in, so there is one rule (5). Nothing a task made may be left behind when it is ended (3). |
| Tasks before they run on every core | Every task runs on the thread the program started on, one at a time, and gives way only at an `await`. | The counts of strings and arrays are not yet safe to change from two threads, and a task moved to another core before they are would be a data race the compiler promised away (3). What `Shared` and `Channel` check does not depend on the number of threads. |
| A program in which every task waits | Stops with the bug `stuck`, and exit code 70, once no task can go on and no timer is left to wake one. | A program that hangs says nothing. This one says what happened, as every other bug does (3). |
| `sleep` | `sleep(milliseconds)` from `std/time` gives a `Promise<void>` that is done once that time has passed. The runtime keeps the timers in order and waits for the nearest one only when no task can go on. | A promise like any other, so ending it early and waiting for it need no rule of their own (5). Time comes from a module the file imports, as files and random numbers do (1). |
| A move in the generated code | A variable whose object or array moves on, into a field, a new object, a new array, a `let` or a function that keeps it, holds nothing from there: no count is added for the new holder, or the variable lets go right after the call. Before, the variable went on counting until its scope ended, and an array that two places counted was copied whole by the first `push` after the move. | A copy the program did not ask for, at a line that only moves (4). The check that reports a use after a move already says the variable is done. |
| The interfaces the language has of its own | `Equatable`, `Comparable`, `Clone` and `Hashable` are built: a type parameter of a function or of a class extends one, the code uses `===`, `<` and `clone()` on its values only with that promise, and a call or a `new` that gives it a type without it is an error where it is written. The key of a `Map` and the value of a `Set` extend `Hashable`. `Copy` is not built: a value of a type parameter moves, as the docs say it does without it. | What is wrong with a key is said at `new Map<...>()`, and not inside the library (3). The checks need nothing new in the generated code: a function is compiled for each type it is used with (5). `Copy` changes how values of a type parameter are owned, which is more than a check. |
| The files of a program | The file a program is built from is read with every file it imports from, as one text: each other file after the files it imports from, then the library. Each file has a scope of its own and gives others what it exports, which is how a module of the library was read already. A file is named by its path from the folder of the file the program starts in. An error is shown in the file it is in. | One way to read a module, whether the library wrote it or the program (5). Read as one text, a function of another file is checked and compiled exactly as one of the same file, so nothing is lost at a file's edge: ownership, type parameters, constants worked out while compiling (3). |
| Going through a `Map` and a `Set` | `for (const value of set)` and `for (const [key, value] of map)`. The two names of a `Map` loop stand for the key and the value where the `Map` keeps them; no pair is built, and there is no `entries()`. The loop borrows the collection whatever it holds, so the body cannot change it. | A pair for each entry is an allocation, or a copy of both, that nobody asked for (4). An array of numbers may grow in a loop through it; a hash table that is changed while it is gone through is a bug nearly every time, and the general loop rule already says the loop borrows (3). |
| A key that is changed in place | The compile error `key-changed`, wherever the key is reached: a view from `keys()`, a loop, a name declared from either, a function it is passed to, the function passed to `forEach`. The ownership checker follows the names back to where the key came from. | The docs said a key cannot change while it is in a collection and nothing checked it: a key changed in place sat in the wrong slot of the table and was never found again (3). |
| `NaN` as a key | One key, found again, though `===` says `NaN` equals nothing. The library asks for it with `key.sameKey(other)`, which only the library can write, beside `key.hash()`. | A value that can be put in and never found or deleted is a leak the program cannot see (3). `includes` already finds a `NaN`. |
| A named object written in `[...]` | Moves into the array, as it moves into a field of a new object. Before, the array got a copy and the name stayed usable. | Collections own their values (ownership rule 4), and a copy nobody asked for allocates behind the program's back (4). |
| What `sort` and `reverse` give back | Nothing, on an array with a name: using the result is the compile error `no-value`, with the fix. On an array with no name, the array itself, which moves on. | Elsewhere the result is the same array under a second name, which here would be a borrow that looks like a new array: a familiar spelling that would behave differently (owner's rule). An array with no name has no first name to clash with, and `names.clone().sort()` then reads as it runs (5). |
| `...` in an array and `concat` on arrays of objects | The elements move, and the arrays they come from are used up. Numbers and strings are copied. | A copy of every object would allocate behind the program's back (4); `.clone()` asks for it. |
| What a lazy view is in the compiler | The value is the view it picks from, two words. The function that picks is no part of it: it is known where the lazy view is made, and what goes through the lazy view is passed it, made anew each time. So a lazy view is gone through where it is made or under the `const` that holds it, and is not passed, stored, returned or printed. A `const` holds one of an array or a view that has a name, with a function that cannot change: one written in the call, a declared function or a parameter. | Nothing is allocated and no function is kept (4). A function kept in a value would have to keep the variables it uses alive, which is the rule for kept closures and costs a block. |
| `filter` on a lazy view | A compile error, whose help is one function with both tests. | Two functions that each pick, with each its own count, are a second value to keep. One function says the same (5). |
| What goes through a lazy view | `for...of`, `forEach`, `map`, `find`, `some`, `every`, `reduce`, `count()` and `clone()`. The number their function is passed counts the elements picked. `length`, `[i]`, `join` and the methods that search are no part of it: `clone()` gives an array that has them. | Each goes through the elements once and keeps nothing between (4). |
| Taking things out | One principle: you may move out of what you own, and that uses it up. It covers field moves, spread, rest patterns, loops that keep their elements and array spread. `take()` and `drain()` take from a place without using up its owner. Tuples behave like objects. | One rule instead of seven (5). Moving out of a borrowed object would leave a hole in it (3). |
| Module-level `const` and `static` fields | Compile-time values, read-only all the way down. | Every task can see them, so changing them would be a data race (3). |
| Classes | A class is its own type, not interchangeable with a plain object of the same shape. | Otherwise a class's cleanup and private fields could be lost by retyping it (3). |
| Cleanup | `[Symbol.dispose]()` is called only by the compiler, cannot give `this` away, and cannot fail. A class that has it gets no automatic `.clone()`, and its fields cannot be moved out. | Cleanup must run exactly once, on a whole object (3). |
| Cancelling | Always waits until the task has really stopped. A plain function run with `spawn` runs to its end. | No task is ever left running behind its owner (3). |
| Layout attributes | A type with `@layout`, `@packed` or `@align` is its own type, built only from a literal. Packed fields are copied, never borrowed. | The same bytes must not be read under two layouts (3). |
| End of a statement | A `;`, or a line break where the statement can end. The formatter writes the `;`. | TypeScript code is written both ways (1), and the formatter leaves one form (5). |
| Formatter layout | Two spaces, 80 columns, `;` after every statement, a comma after the last item of a broken list. Strings are written as they were. A file is refused when a comment cannot be kept or the result would read differently. See [formatting](projects.md#formatting). | The layout TypeScript code usually has (1). A formatter that can lose a comment or change the program cannot be run without checking its work (3). |
| A number before `.` | The `.` is part of the number only when a digit follows, so `5.div(2)` is a method call. | Integer division is a method, and it must work on a literal. |
| Prefix words | `try` and `unsafe` cover what `await` covers: the call to their right and everything chained onto it. | One precedence rule to learn (5). |
| Heap allocation | Always named in the type: `T[]`, `string`, `Map`, `Set`, `Box<T>`, `Shared<T>`, `Promise<T>`, `Channel<T>`, `Pool<T>`, `TaskGroup`, stored functions, and views from `filter`. Mixed interface values and recursive fields need `Box<T>`. | Costs are visible (4). Replaces the earlier automatic boxing. |
| `catch` | A third form, `catch (e) => { ...; return fallback; }`, computes a fallback. | Logging and carrying on was impossible with the two original forms. |
| Module level | Only declarations and compile-time constants. No module-level `let`, no code that runs on import. | Removes global mutable state and import-order bugs (3). |
| Exports | Named exports only. | One way (5). |
| C declarations | `declare function`, as TypeScript already uses for code defined elsewhere. | Familiar syntax (1). |
| `unsafe` | A prefix word like `try` and `await`: `unsafe write(fd, p, n)`. Also a block form. | Consistent with the other prefix words (5). |
| Attributes | TypeScript decorator syntax, also allowed on `type` and `declare function`: `@extern("C")`, `@layout("C")`, `@packed`. | Familiar syntax (1). |
| Tests | `test("name", () => { expect(x).toEqual(y); })`, run by the built-in tool. | The shape every JS test runner uses (1). |
| Names | A variable is declared above its use; a function or a type may be used above its declaration. A block cannot declare a name twice and may declare one an outer block has. See [names](basics.md#names). | What TypeScript does (1), with use before declaration always a compile error and never a failure at run time (2). |
| Result type of a function | May be left out, and is then the type of the first `return`. A function called while that type is being worked out needs it written. | TypeScript code leaves it out (1). The compiler already works out modes the same way. Asking for the type in a circle is simpler than guessing it (5). |
| A function that returns nothing | Its call is not a value: it cannot be stored, passed or compared. | TypeScript stores `undefined` there, which Jolt does not have (2). |
| `main` | Takes no parameters. | The command line is `args()` from `std/os`, and there is one way to reach it (5). |
| Number types together | The automatic conversions apply wherever a value meets a type: operators, assignment, arguments, `return`. Signed with unsigned always needs `as`. | One rule in every place (5). Mixing signs has no answer that is right for both (3). |
| `isize` and `usize` | 64 bits wide on every system Jolt builds for. | A program does not change its behaviour between machines (2). Every system Jolt aims at is 64-bit. |
| Whole-number literals | A literal with digits only takes the type its place needs; `5.0` and `1e3` are always a `number`. One that does not fit its type is a compile error. | A mistake that can be seen when compiling is not left for the running program (2). |
| Literals no use decides | A `number`; an `isize` where only an integer will do, as in `7.div(2)`. The first use that needs an integer type decides; a use as a `number` decides nothing. | `number` is what the same code means in TypeScript (1). Counters and lengths are `isize`. |
| `**` on integers | Gives an integer, checked like `*`. A power below zero stops the program. | `2 ** 10` on integers has to be an integer for `1 << n`-style code to work without `as`. |
| `/=` on an integer | A compile error that points to `div`. | `/` gives a `number`, which the integer cannot hold. |
| `-` on an unsigned integer | A compile error. | The answer could only be zero or a bug (3). |
| A bug's message | `bug[name]: what happened`, then ` --> file:line:column`, on the error output, with exit code 70. | The form of the compiler's messages, so a bug is read the same way as an error. 70 is the system's code for a fault inside the program. |
| A number as text | The digits JavaScript writes: `2.5`, `100`, `0.30000000000000004`, `1e+21`, `NaN`. `%` and `**` on numbers give what they give there. | The same code prints the same text (2), but for `-0`, which [the owner's table](#the-library-corrected) gives one text. |
| `%d` in `console.log` | Written as it is, and no argument takes its place. An error where the first of several arguments is text written in the call and holds a `%s`, `%d`, `%i`, `%f`, `%j`, `%o`, `%O`, `%c` or `%%`. | `${}` already puts a value in text (5). The familiar spelling would write something else, so it does not compile (2). |
| The order an object's fields are printed in | The order its type lists them. Of several orders for the same fields, the first type in the file decides, and the first object where no type is written. | Fields have one order for each type, because the same fields in any order are one type. In TypeScript each object keeps the order it was written in, which a type that is fixed when compiled cannot follow. |
| `+` beside a string | Joins. The other side may be a number or a `boolean`, and goes in as the text `console.log` writes for it. A `${}` takes the same values. | `"total: " + count` is everyday TypeScript (1). The result is a string wherever it is used, so it is never taken for a sum. |
| An object's fields where no type is asked for | A whole-number literal in a field is a `number`: `{ count: 0 }` is a `{ count: number }`. | A field has one type from the start, and `number` is what the same code means in TypeScript (1). |
| `readonly` in a type | A `readonly` field and one that is not are different fields, so the two object types differ. | Otherwise a function taking the plain type could write the field (3). |
| Objects where the ownership rules are not all built | What the checker cannot judge yet is reported as not built, and is never accepted unchecked. | Nothing that is accepted can free an object twice or use it after it is freed (3). |
| A second name that keeps its object | The object moves to the name on the line that declares it, and the first name is used up from there. The error for a later use of the first name shows where the second name is kept. | A name is an owner or a borrow for its whole life, so it cannot borrow first and own later. The label says why this `const b = a` is a move when most are not. |
| What is checked through one name | A check such as `if (a.nick !== null)` holds for the name it is written with, and not for a second name of the same object. A change through any name ends the checks made through every one. | TypeScript narrows what is written, too (1). The change is to one object whatever it is called, and a stale check would read memory as the wrong type (3). |
| The errors of rule 5 | `borrowed-while-changed`, `moved-while-borrowed` and `used-while-borrowed`, each showing where the borrow starts and where it is next used. Two names for one object in one call are `passed-twice`. | One name for each thing that went wrong, and the two places a reader needs to see why. |
| What makes a result a borrow | A `return` of a parameter or of a part of one, under any name, where what is returned is an object. A string or a number out of a parameter is a copy, and `null` fits a result of either kind. | The caller has to know which it gets without reading the body's every path, and an object is the only thing a borrow saves a copy of (4). |
| A borrowed result that would be kept | The error `moved-out-of-borrow`, at the place that would keep it, with `.clone()` as its fix. A result that is a borrow on one path and an owned object on another is `mixed-result`. | The object is still where its owner keeps it, so a second owner would free it twice (3). The fix is one word and shows the cost (4). |
| What a name for a borrowed result borrows from | Every argument the function can return a part of, whichever one it returned this time. | Which one it was is known only when the program runs, and the rule must hold before that (3). |
| A borrowed result that is given no name | It is borrowed from the call to its one use. In between, what it borrows from may be read and may not be changed, also where the use changes the object. A message writes it as the call, `older(…)`. | `homeOf(user).city = user.name` is ordinary code and nothing in it can go wrong: the only change is the last step (1). A change before that step would leave the result pointing at an object that is gone (3). |
| An object picked with `? :` or `??` | It is used where the picked side keeps it, with no copy. Every rule holds for each side: a move may have moved either, a change may have changed either, and a result that returns one borrows from both. | Which side is picked is known only when the program runs (3). The line reads as it does in TypeScript and does what it does there (1), and a hidden copy would be a cost nobody wrote (4). |
| A mode written on a parameter that has a body to read | `mut`, `own` and `ref` are promises that hold whatever the body does: `own` always takes the argument, `mut` always counts as a change, and `ref` always returns a borrow. The body may do less than its parameter's mode allows and never more: keeping a `mut` parameter is `moved-out-of-borrow`, and returning an object of its own from a `ref` function is `mixed-result`. A mode on a value that is copied changes nothing. | The mode is written so that callers can rely on it while the body changes, and a promise that followed the body would promise nothing (3). The two errors are the ones the same mistakes already have, so there is no new name to learn (5). A generic function will one day write `own item: T` for a `T` that can be a number, so a mode on a copied value is no error. |
| A closure that is only a local | It is checked and compiled as a function that is passed, after its own arguments, each variable it uses from around it. A call does to those variables what the body does, and between calls they are not borrowed: the code around may read, change and move them. Two names for one object that the closure both uses count as one object passed twice. What the declaring line has checked about a `let` is not known in the body, and what it has checked about a `const` is. | The closure runs only where it is called, so that is where the borrow is in use, and code such as `count += 1; show();` stays valid as it is in TypeScript (1). Every rule a call already has applies with nothing added: modes, a use after a move, an object passed twice, a source changed while borrowed (5). A callback will be passed to a function in the same form. |
| A closure passed to a function | A function type is written on a parameter, and a call passes it a closure, a declared function or a callback of its own. Each function is read twice: once for callers whose callbacks only read what they are handed, and once for callers whose callbacks change it. A call uses the second reading when a closure it passes changes one of its own parameters. Inside the function a callback can be any function, so an object handed to it counts as changed. The call is also passed the variables the closure uses. A callback keeps nothing it is handed. The value passed is the address of the code and the places of the closure's variables, which stay where they are. | One `each` serves closures that read and closures that change, with no word written on the function type (2). Two readings are enough because reading and changing are all a lent object allows, and they are worked out once per function, not once per call. The function may call the closure at any point, so the closure's variables are in use for the whole call, which is the rule for one object passed twice (5). A callback that kept what it was handed would keep a borrow past the call that lent it. |
| A closure that gives a variable away, passed to a function | The variable moves at the call that is passed the closure, whether or not the function calls it. The function must call that callback once at most on every way through its code: no second call, no call in a loop, and no passing it on to a function that can call it twice. This is read from the function's body, as modes are. | A second run would use what the first one moved (5). Moving at the call keeps the rule the same as for any argument a function keeps, and needs nothing written on the function type (2). |
| A function kept as a value | A function type is written on a result or on a local variable. A `return` gives a closure, a declared function or a function that a variable holds. Each variable the closure uses goes into it where it is returned: an object moves, and any other value is copied. The value is held like an object: one owner, second names, lent to a function that takes it as a callback. A call of it counts as a change to it. It is lent what it is called with and keeps none of it. Printing one, joining it into text and `===` are errors. Its variables live in one block, counted like a string and freed with the last holder. | "A closure is an object" then needs no rules of its own (5). Until the compiler reads from the body which kind a kept closure is, every call counts as a change; that refuses nothing a later version cannot accept (3). JavaScript prints a function's source and compares two by identity, and neither means anything for compiled code (2). |
| Tasks, checked before they run | The checker reads `async` functions, `Promise<T>` and `await` with no runtime behind them: `jolt check` accepts a file with tasks and `jolt build` says that running one is not built. A promise is held like an object: one owner, second names, moved to a function that awaits it. `await` uses the promise up, so a second `await` is `used-after-move`. A call of an `async` function lends what it is passed only where `await` stands right before the call; anywhere else every object it is passed moves into the task. `await` before anything that is no promise is an error, and so is `return` of a promise in an `async` function, which is written `return await`. A call that gives a promise as a statement of its own is `unused-promise`, and `await` outside an `async` function is `await-outside-async`. | Rule A needs no new machinery this way: a task that is awaited where it starts is a call, and one that is not is a move (5). TypeScript lets `await 5` and `return load()` pass, and each hides something Jolt shows: the first a wait that never waits, the second whether the task borrows or keeps what it was passed (4). Checking before a runtime exists means the rules are tried against real code while they are still cheap to change. |
| A promise that has a name | Checked where a function ends, and where a loop comes round to the declaration: every promise the function owns must by then be awaited, returned, stored, or passed to a function that takes it over, on every way there. That covers a `const` or a `let`, a parameter the function takes over, and a promise with no name that is only lent to a call. A second name that borrows the promise is not asked. Giving a variable a new promise lets go of the old one and is allowed. The error is `unused-promise`, as for a call left as a statement. A `Promise<T>?` is checked the same way, and holds nothing where it was given the value written `null` or where an `if` compared it with `null` and found it so. | A task that is cancelled because nobody looked is the leak this rule exists for (3). Assignment is the one place where letting go is written out, so it stays the way to cancel on purpose (4). One name for the error whether the promise has a name or not (5). |
| `spawn`, checked before it runs | `spawn` takes one function of the file that takes nothing, and gives a `Promise<T>` of what the function returns; a function that returns a promise, an `async` one included, gives that promise's `T`. `await spawn(f)` runs `f` as a call of it: its variables are lent and may be changed. Any other `spawn(f)` keeps `f`, and each variable `f` uses goes into the task: an object moves, a number or a string that is never given a new value is copied, and one that is given a new value anywhere is the task's own, so reading it or giving it a new value afterwards is `used-after-move`. A task runs its function once, so the function may give away what it uses, or return it, which hands it back to whoever awaits the task. A function that a variable holds is called by `await spawn(f)` and moves into the task of any other `spawn(f)`; one that was only passed to the function around it cannot be kept that way. An assignment in the last part of a `for` head gives the next round's variable its value and does not count as a new value for this round's. | The same split as for a call of an `async` function, so `spawn` adds no rule of its own (5). TypeScript shares a captured variable between the task and the code around it, and two tasks on two cores cannot; refusing the later read and the later assignment turns that difference into an error instead of a different result (2). A value nobody changes cannot be told apart from its copy, so copying it costs nothing a reader has to know about (4). |
| An `async` closure | Declared with `const` in a function and called by its name. `await job()` runs it as a call of a closure, with its variables where they are. Any other `job()` starts a task that takes the closure's variables as `spawn(job)` does, so a second such call, or a later use of one of those variables, is `used-after-move`. One that is passed to a function other than `spawn`, or returned, is not built. | A local closure uses its variables where they are, and a task that outlives the call cannot (3). It is the rule `spawn` already has, so the two ways to start a task from a closure cannot disagree (5). |
| A name declared with `let` | `let b = a` moves the object into `b`, as the assignment `b = a` does, and a later use of `a` is `used-after-move`. A `const` stays a second name that borrows unless it keeps the object. | A `let` name can be given another object, and a name that only borrowed could not say whose object it lets go of then (3). TypeScript lets both names see one object; refusing the later use of `a` makes that difference an error and not another result (2). A later version may accept a `let` that only borrows without changing any program this one accepts. |
| A `const` that cannot borrow | A `const` of a wider type than its object (`const maybe: User? = user`) and one declared with a choice between objects (`const chosen = first ? a : b`) own the object: it moves to the name, and a later use of the first name is `used-after-move`. | Neither has one place to borrow: the first place has no room for the wider type, and the second is one of two (3). A later version may let such a name borrow without changing any program this one accepts. |
| An object replaced before it is used | `show(team.lead, swapLead(team))` and `team.lead.age = swapLead(team)` are `borrowed-while-changed`: the object was found before the value that can replace it is worked out. | TypeScript keeps the old object alive for the call. Jolt has freed it by then, so the two cannot agree, and the difference is an error (2, 3). |
| An `own` parameter | May be given a new object, since the function owns the one it holds. A parameter not written `own` stays `not-assignable`. | The caller has given the object up, so nothing outside can see the change (3). |
| A function that calls itself | Its result is taken as a borrow at the call of itself when a `return` can give a parameter, as at any other call. | The rule for results needs no exception (5). |
| Where a function is a closure, and where it is kept | A `const` declared with a function, typed or not, and a function declared inside a function are local closures: they use the variables around them where they are, and only what is declared above them. A `const` declared with a function's name is a second name for it. A function that a `let`, an assignment or a `return` takes is kept and takes its variables: an object moves, a number or a string that is never given a new value is copied, and any other is the function's own, so reading it or giving it a new value outside is `used-after-move`. A call of what a call returns (`adder(2)(3)`) is built. | A `const` cannot be given another function, so nothing can outlive the variables it uses; a `let` can, so it must own them (3). TypeScript lets a function use a variable declared below it and fails when it runs too early; Jolt checks a closure where it is written, so that order is an error at compile time (2). |
| What an `async` function returns | Always an object the caller owns. `return user` for a parameter moves the object into the function, so the argument is used up even where the call is awaited, and the result gives it back. What another function returned as a borrow cannot be returned: `moved-out-of-borrow`, with `clone` as the help. | The result is delivered after the call has ended, when a borrow of an argument could point at an object that is gone (3). |
| An object made for a call | Kept until the block the call stands in ends, where the result of the call can be a part of it. A name for that result cannot be returned or stored. | The result would point into an object that was freed when the call ended (3). The block is the nearest place the compiler can free it without following every use of the result. |
| An element an array does not have | A bug that stops the program, for a read and for a write. An array grows with `push`. | A read that gives a value the program never put there, or a write that makes room on its own, turns a wrong number into wrong data much later (3). |
| `$&` in `replace` | Put in as it is. An error where the text to put in is written in the call and holds a `$&`, `$$`, `` $` `` or `$'`. | `${}` already puts a value in text (5). Node would put something else in for that call, so it does not compile (2). Text read from a file or typed by a user goes in unchanged (3). |
| A search that finds nothing | `indexOf` and `lastIndexOf` give a `StringPos?`, and `null` for no match. | There is no position that means "nowhere", and code that compares the result with `-1` does not compile (2). |
| A step past an end | `next` at the end of a string gives the end, and `prev` at the start gives the start. | A loop that walks a string ends by comparing with `end`. A step that stopped the program there would make the last round of every such loop a special case. |
| A position of another string | A bug, `invalid-position`, when it is past the end of the string it is used on or inside one of its characters. Where it lands on a character it is used. | Telling which string a position came from needs a mark on every position, paid for by every program (4). What is checked is what keeps every string whole (3). |
| The text of a position | None. Printing one, joining one to a string and arithmetic on one are compile errors. In a printed object it shows as its number of bytes. | Its number is a count of bytes, which is not what the same line prints in JavaScript (2). |
| `Math` | The functions and numbers of JavaScript's `Math` but `random`, each taking numbers and giving a `number`. `min`, `max` and `hypot` take one number or more. | The names and the results a TypeScript developer knows (1). With no number, JavaScript gives `Infinity` for `min`, which nobody means, so the call does not compile (3). |
| Where the modules of the library are written | In Jolt, each in a file of `library/`, read after every program. A program reaches one with `import`, and a module that is not imported is left out of the program. A module calls the runtime through functions it declares with `declare function`, which only the library may do. | The library is checked by the rules it is there to serve, and is the first Jolt that the compiler written in Jolt will compile. |
| Files in `std/fs` | `readText` and `writeText` take and give the whole text of a file, with no `await`, and give a `Result` with an `IoError`. | A command-line tool reads its input and writes its output, and waits for both. The functions that do not wait come with tasks, in step 5. |
| A test file | A file whose name ends in `.test.jolt`. Its calls of `test` at the top are the body of its `main`, in the order written, and `jolt run`, `jolt build` and `jolt check` read it the same way `jolt test` does. | The name says what the file is, with nothing to configure (5). One reading of a file by every command means `jolt check` reports what `jolt test` would. |
| A check that fails | The test is marked failed and goes on to its end. | Jolt has no exceptions to leave a test with, and the checks after the first often say more about what went wrong. |
| `first(n)` and `last(n)` | Give the first and the last `n` characters of a string, and the whole string when it has fewer. | The common cut of a string needs no position: `text.first(1)` is the first letter. |
| A string in `for...of` | The loop goes through the characters the string had when it started. | A string never changes, so the loop has nothing to borrow: giving the variable another string in the body is safe, and is what JavaScript does. |
| `join` | For arrays of strings, numbers and `boolean`s. Anything else is a compile error. | JavaScript writes `[object Object]` for an object, which nobody means (3). |
| Where the array methods that take a function are written | In Jolt, in `library/array.jolt`. The file is read after every program, and each method is compiled for the types the program uses it with. | They are held to the ownership rules like the program's own functions, so a callback that keeps or changes what it is lent is caught with no rule of its own (5). Nothing is paid for a method that is not called, and a call is as fast as the same loop written by hand (4). |
| `clone()` on a number or a string | Gives the value itself. | A function written for any type can copy what it is given without asking what it is. |
| `reduce` | Takes the value to start from. | With none, JavaScript starts from the first element and throws for an array that has none (3). |
| `Map` and `Set` | Classes written in Jolt, in `library/collection.jolt`, that every program has under those names. `set` and `add` give nothing back. | They are generic classes like a program's own, held to the same rules (5). JavaScript gives the collection back from `set` and `add`, which in Jolt is a second name for it, and waits for borrows that a method returns. |
| Two elements passed by the library | The library may pass a function two elements of one array that it picked by two different numbers, as `sort` does with the function that compares. A program's own code may not. | For the ownership rules all elements of an array are one place, and two numbers that differ are not something the rules can see. The library is the one place trusted to have checked it, so that `sort` needs no copy of an element to compare it (4). |
| `-1` beside a search | An error where `indexOf` or `lastIndexOf`, or a variable declared with one, is compared with `-1`, with the fix to compare with `null`. | A search that finds nothing gives `null`. The comparison would compile and never be true, which is the silent difference the rule is there to stop (2). |
| What `reverse` and `sort` give | Nothing that can be used yet: each changes its array, and a line that uses the result is `not-built-yet`. | JavaScript gives the same array under a second name. In Jolt that is a borrow of the array, which waits for borrows that a method of the library returns. |
| The elements of an array, for ownership | One place. A name for one element borrows from the array, and moving one object out uses the array up. | Which element `a[i]` is is known only when the program runs, so the rules treat them all alike and stay rules of the code as written (5). |
| Where step 4 ends | With the library its row names built and made Jolt's own, a program made of several files, and the checks the library itself needed: keys that are found again, keys that cannot change in place, and what a type parameter may be used with. `Promise.all`, functions in fields and the modes on a function type go to step 5; `Box`, types that hold themselves, interfaces as the type of a value, `Copy`, type parameters on methods and constants that hold objects go to step 6; the project file and dependencies have no step yet. Each stays `not-built-yet` until then. | `Box` is specified with `Ptr` and `unsafe` in the low-level document, and the collections are to be written in Jolt there: a stand-in built into the compiler now would be thrown away, and types that hold themselves and interface values hang on it (5). A kept function in a field is the same thing a task keeps, so it is built once, with the runtime. These were left for step 4 twice over; they are moved on by the designer and are the owner's to move back. None is a hole: what is not built is refused, never accepted (3). |
| Where step 3 ends | With each part of it built far enough to structure a program: classes that hold one another, functions written against an interface or a type parameter, errors passed up or dealt with, cleanup on every path, and constants worked out while compiling. Interfaces as the type of a kept value, the built-in interfaces, type parameters on methods, and constants that hold objects go to step 4 with arrays, `Box` and the library; functions in fields go there too; what tasks need goes to step 5. Each stays `not-built-yet` until then. | The same reason as for step 2: each of them needs a part of the language a later step builds, and a rule checked against code nobody can write yet is a rule nobody has tested. |
| Where step 2 ends | With every ownership rule checked that numbers, strings, objects, functions and tasks can express. Functions and promises in fields, the words `mut` and `own` on a function type and the kinds of kept closure they name go to step 3; a borrow of a wider type, `Promise.all` and rule B go to step 4. Each stays `not-built-yet` until then. | Each of them needs a part of the language that a later step builds: fields with an owner, type arguments, arrays. Building a stand-in now would be thrown away (5). None is a hole: what is not built is refused, never accepted (3). |
| How a method is checked | The object a method is called on is one more thing it is passed, after what is written between the brackets, so whether the method reads `this`, changes it or keeps a part of it is found as for any parameter. Which method a call runs depends on the type of its object, and what a function does to its arguments depends on the methods it calls, so the compiler reads the file again until the two agree. | Methods then need no ownership rules of their own (5). Reading twice costs compile time and nothing at run time (4). |
| A class as it is built first | Fields, a constructor, `new`, methods, `this`, `private` and `readonly`. A constructor gives every field a value before it reads `this`, calls a method or passes `this` on; a field written with a value has it before the constructor starts, and a `T?` field written with none is `null`. Printing an object of a class is not built until it prints the class name as Node does. | An object with a field that holds nothing cannot be made (3). A line that printed without the class name would differ from TypeScript in silence (2). |
| A constructor parameter that is a field | The argument moves into the field before the first line of the constructor. Inside the constructor the bare name is `used-after-move`, with the help to write `this.name`. | TypeScript keeps the parameter and the field as two names for one object. A constructor that changed one and read the other would see two objects in Jolt, so the second name is refused (2). |
| Getters and setters | A read of a name with a getter is a call of the getter, and giving it a value is a call of the setter, each checked like a method call. An assignment to a setter gives no value. | They are methods, so the ownership rules for methods cover them (5). The value of `a.x = v` with a setter is `v` in TypeScript, whatever the setter stored; giving none keeps that from being read (2). |
| What a `Result` is | The union `{ ok: true, value: T } \| { ok: false, error: E }`, which the field `ok` tells apart; a `Result<void, E>` has no `value`. `Ok` and `Err` make one of the two objects and take the type from the place they go to. `try` and `catch` read the field. | The docs already call it an ordinary union, so it needs no type of its own and `if (r.ok)` works by the rules for unions (5). `Ok(1)` alone cannot say what the error is, and guessing would be a type nobody wrote (4). |
| A union that holds classes | Objects of classes are told apart by `instanceof` and need no field for it. Plain objects beside them still need theirs, and it is read once `instanceof` has shown the value is of no class. An object literal never makes the object of a class, in a union or out of one. | A class has a name, and the name is what a reader checks (1). A field read while the value may be of a class that lacks it would have nothing to read (3). |
| What a type parameter is at a call | The type of the argument passed for the first parameter that has it as its type, or what a passed function returns, or what is written between `<` and `>`. A whole-number literal makes it a `number`. Every other argument is then checked against that type. | The first argument decides and the rest are checked, so a wrong call is reported at the argument that is wrong, and no rule picks a type that fits several arguments at once (5). |
| A function that takes an interface | Copied for each class it is called with, and each copy is checked and compiled as a function of its own. What is wrong in the function as written is reported once, in terms of the interface. | The design asks for one compiled version per class and for what a function does to its arguments to be worked out per type. A copy gets both from the code that already checks and compiles any function. |
| A constant that cannot be worked out | A compile error at the place the program would stop. Code still running after ten million steps is taken not to end. | The value is part of the program that is built, so there is no later moment to fail at (2). A limit is the only way to give an answer for code that does not end, and ten million steps is far more than a table or a parsed text needs. |
| A mode on `this` | Written first among the parameters, as `mut this` or `own this`, in an interface method and in a class method. It is no parameter of a call. An interface method without it only reads its object. A class method without it is worked out from its body, as every function is. | An interface method has no body to work it out from, so it has to be written somewhere, and a parameter is where modes are written (5). |
| An interface method with no result type | Returns nothing. | A function with no result type and no `return` returns nothing, and an interface method has no `return` to say otherwise. |
| An object with a cleanup that moves | Cleaned up by its new owner, once. A variable it moved out of does nothing for it, and where it moves on one path only, the program notes at run time whose it is. | "Exactly once" has to hold on every path, and a path is only known when the program runs. The note is one bit beside the variable (4). |
| Where a cleanup runs | Where the variable that owns the object ends, on every way out of its block, last declared first. An object with no name: once the statement that made it has used it. A variable given a new object: the old one, once the new one is made. Never when the program stops with `panic`, a bug or `exit`. | It is where the memory of any other object is freed, so there is one rule for both (5). A stopped program is in a state nobody planned for, and running more of its code there is the risk a stop avoids (3). |
| The arrow after `catch` | Written `(e) =>` with one name and no types. It is called with the error, which is its own to keep or return, and what it returns is the value. It borrows the variables around it as a closure that is called does, so it returns a copy of an object from there, not the object. | The types are those of the call, so writing them again could only disagree (5). A closure borrows what is around it everywhere else, and one rule for all of them is less to learn. |
| A `main` that fails | Prints `error:` and the error to the error output, as `console.error` writes it, and ends with exit code 1. A bug ends with 70. | A script that runs the program has to tell "it failed" from "it has a bug" (4). |
| When a call uses what it is passed | When it starts, after every argument is worked out. An argument that moves an object passed earlier in the same call is a use after a move. Lending and keeping one object in one call stays `passed-twice`. | The function would start with an object that has already moved away (3). |
| The memory check | A program run with `JOLT_CHECK_MEMORY` set ends with exit code 71 when a string it made was never freed, or was used after it was freed. The tests run every program this way. | No memory bug is the compiler's promise, so its own tests look for one in every program they run (3). |
| Deeply nested code | Read a few thousand levels deep. Past that it is the error `nested-too-deep`. | Every step of the compiler goes as deep as the code does. With no limit, long generated code would stop the compiler itself, with no place and no fix named. |
| Compiler structure | Syntax trees and graphs live in arrays and refer to each other by index, not by pointer. | Rust asks for this anyway, and it is the shape `Pool` and `Handle` give in Jolt, so the later rewrite keeps the structure. |

## Adopted from other languages

Each was checked against the principles. None adds new syntax.

| Idea | From | In Jolt | Why |
| ---- | ---- | ------- | --- |
| Permissions for dependencies | Deno | `"allow": ["net"]` per dependency, checked at compile time | Memory safety does not stop a library from misusing files or the network (3) |
| Generational handles | Vale, game engines | `Pool<T>` and `Handle<T>` | Trees with parent links and graphs, without `Shared`'s counting and locking |
| Containing a crash | Erlang | `isolate(fn)` turns a bug in one task into an error for its caller | A server must survive one bad request |
| Compile-time evaluation | Zig | A module-level `const` may call functions; they run during the build | Lookup tables and parsed data at no run-time cost |
| Embedded files | Go | `import x from "./file" with { type: "text" }` | One self-contained executable; the syntax already exists in TypeScript (1) |
| Single executable, cross-compiling | Go, Zig | `jolt build --target ...` | Deploying is copying one file |
| Editions | Rust | `"edition"` in `jolt.json` | The language can improve without breaking existing packages |
| Fused chains | Rust iterators | `items.filter(f).map(g)` builds no intermediate array when the middle result is not kept | TypeScript-style code at loop speed (4) |

The last one is a goal for the optimizer, not a language rule.

### Looked at and left out

| Idea | From | Why not |
| ---- | ---- | ------- |
| `defer` | Go, Zig, Swift | Automatic dispose at end of scope covers closing and freeing, and cannot be forgotten. It does not cover "undo this change to `this` on every exit", since a class cannot hold a borrow; that case is unsolved |
| Macros | Rust | A second language inside the language (5) |
| `match` expressions | Rust, Swift | `switch` with exhaustive checking covers it, and is already TypeScript (1) |
| Actors | Swift, Erlang | A second way to share state next to `Shared` and `Channel` (5) |
| Extension methods | Kotlin, C# | Makes it unclear where a method comes from |
| Operator overloading | Rust, C++ | TypeScript has none (1). May be revisited for vector and matrix maths |
| Stored references with lifetimes | Rust | The annotation burden Jolt exists to avoid |
| Class inheritance | Java, C++ | Interfaces and composition are enough; still listed as an open question |
| Optional garbage collector | Nim, D | Two memory models split every library in two |
| Full compile-time generics | Zig | Powerful, but errors appear far from their cause |

## Where the same code still differs

Principle 2 holds everywhere it can be enforced by a compile error. These are
the known places where TypeScript code compiles in Jolt and behaves
differently. Each is a deliberate choice. The list has grown with each
review and is probably not complete.

| Code | TypeScript | Jolt | Why it is not an error |
| ---- | ---------- | ---- | ---------------------- |
| `a === b` on objects, `switch (a)` with `case b:` | Same object | Same contents | Agreed design: there is no object identity without `Shared` |
| `map.get({ x: 1 })` | Never found | Found if a key has those contents | Follows from `===` |
| `"a" < "b"`, `names.sort()`, `padStart`, `split("")` | Count and compare UTF-16 units | Count and compare characters | Differs only for emoji and rare scripts, where Jolt's answer is the correct one |
| `arr[i]` out of range | `undefined` | Stops the program | There is no `undefined`; `arr.at(i)` gives `T?` |
| `x!` on `null` | Carries on with `null` | Stops the program | Agreed design: `!` is checked |
| `n % 0`, `n.div(0)` on integers | `NaN` | Stops the program | An integer has no `NaN` |
| `text.repeat(2.9)`, `text.padStart(3.5)`, `n.toFixed(1.5)`, `text.padStart(-1)` | The part after the point is dropped, and a length below zero pads nothing | Stops the program | A count that is no whole number from zero up is a mistake in the code, and nothing is rounded to hide it |
| `String(-0)`, `(-0).toString()`, `` `${-0}` ``, `"" + -0` | `"0"`, where `console.log(-0)` prints `-0` | `"-0"`, as `console.log` prints | A number has one text wherever it is written |
| `1e21.toFixed(2)`, `(-0).toFixed(2)` | `"1e+21"`, `"0.00"` | `"1000000000000000000000.00"`, `"-0.00"` | `toFixed` always writes fixed digits, and the sign of the number |
| `250 + 10` in a `u8` | No such type | Stops the program | Needs a sized integer type. Inferred lengths and counters are 64-bit and cannot overflow in practice |
| `null` where TypeScript has `undefined`: defaults, `{ ...a, ...{ x: null } }`, `user?.nick === null` | `null` and absent are different | They are the same: a default applies to `null`, a spread skips it, `?.` gives `null` | Jolt has one "no value" |
| `text.replace(a, b)` where `b` is not written in the call and holds a `$&` | The text that was found goes in place of the `$&` | `b` is put in as it is | The text is not known when the program is compiled, and text that comes from outside the program must not be read as a pattern |
| `console.log(text, n)` where `text` is not written in the call and holds a `%d` | `n` goes in place of the `%d` | Both are written as they are | The text is not known when the program is compiled, and a call like this one does not mean its text as a format |
| A promise nobody awaits | Keeps running | Compile error, or cancelled when dropped | A task must not outlive its owner |
| Losers of `Promise.race`, the rest of a failed `Promise.all` | Keep running | Cancelled | Same reason |
| An object with `[Symbol.dispose]` in a `const` | Cleaned up only with `using` | Always cleaned up at end of scope | Cleanup that can be forgotten is the bug being prevented |
| Output order of concurrent tasks | One thread, fixed order | Several cores, any order | Tasks run in parallel |

## Review history

The design has been read three times by independent reviewers whose only job
was to break it.

- **First review:** seven places where the rules accepted unsafe code and
  nine where TypeScript code would have compiled and given a different
  answer. Fixed by tightening closures, borrowing tasks, cancellation,
  integer division and string positions.
- **Second review:** it could not break the core (one owner, borrows in
  locals, parameters and results, no borrows in fields). It found seven more
  unsafe programs, six of them in rules added after the first review:
  closures called twice or from several tasks, results borrowed from a
  closure, assigning a union's label, `static` fields, cloning a class with
  cleanup, and moving a field out of one. It also found that unsigned
  lengths made ordinary index arithmetic stop the program. Fixed with the
  rules recorded above; none needed new syntax.

- **Third review:** again it could not break the core, and again every
  serious hole but one was in rules written after the previous review: the
  rule that decided `filter` by where the call was written, `take()` on a
  borrowed value, closures that give a variable away being returned or put
  in a constant, and the two recorded facts about callbacks, which could not
  see two calls whose results were alive together. It also said the fixes
  had been lists of cases, not models, and that the rule count was too high
  for a small language. This round removed rules instead of adding them:
  six closure rules became one model, seven ways of taking things out became
  one principle, and the `filter` rule became a type.

The lesson from three rounds is that every fix made on paper has so far
contained a new hole. A design cannot be proven sound by reading. The next
review should be of a working checker, and the closure rules should be the
first thing it tests.

## Still unproven

These rules are designed but can only be validated by building the checker.

- **Mode inference at scale.** Inferring read / `mut` / `own` across large
  programs with recursion and generics, with error messages that point at
  the real cause.
- **Borrow tracking for locals and results** without lifetime annotations.
- **Borrowing tasks.** Proving that a promise which borrows is awaited before
  the borrow ends. The rule was narrowed to the cases that can be checked in
  one expression, and may turn out too narrow for real programs.
- **How much ordinary TypeScript survives.** Each fix above rejects some code
  a TypeScript developer would write. Whether the remainder still feels like
  home can only be judged by porting real programs. The patterns known to be
  painful today:
  - `users.map((u) => u.address)` and `reduce` that picks an element: a
    callback cannot hand back part of what it was lent.
  - Two closures over one variable, and `emitter.on("x", () => this.handle())`:
    a kept closure cannot share with the code around it.
  - `for (const x of this.items) this.count(x)`: the loop borrows `this.items`
    while the method wants all of `this`.
  - Storing or returning `users.filter(...)`: it is a view, so it needs
    `.map((u) => u.clone())`, or `drain()` to take the elements.
  - Read-only data used by many tasks: needs a module-level `const` or a
    `Shared`, which locks.
  - Functions that return their argument or a new value (`simplify(expr)`,
    builders that `return this`): the parameter has to be `own`.
  - Request handlers that change state they captured: the handler must be
    the reading kind, so the state goes in a `Shared`.
  - Hand-written lexers: string positions are stepped, not added to.
- **Speed.** "Close to Rust" is the target the design allows, not a
  measurement. These costs are known in advance and Rust pays none of them by
  default:
  - overflow checks on every integer operation, which also stop some loops
    from being vectorised;
  - a thread-safe counter touched on every string copy;
  - a task for every `async` call that is not awaited on the spot;
  - a lock on every `Shared` access;
  - `===` and `Map` lookups on objects compare and hash every field.

  `isolate` also needs a way to unwind a failed task through foreign code, which
  has a cost of its own.

  "Faster than Go" is plausible because there is no garbage collector.
  "Equal to Rust" should not be promised.
