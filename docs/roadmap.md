# Roadmap

Status: the core milestone is under way. See
[where the work stands](#where-the-work-stands).

The design is complete enough to start building steps 0 to 2. It has been
reviewed three times on paper, and each review found holes that reading
alone had missed, most of them in closures and tasks. The rules that remain
uncertain, listed at the end of [decisions](decisions.md), can only be
settled by implementing them, so the plan reaches the ownership checker as
early as possible.

## How the compiler is built

- **Written in Rust.** Chosen by the project owner. The `jolt` tool is one
  native program with nothing to install beside it, and it is fast from the
  first version. See [why Rust](#why-rust-for-the-first-compiler).
  All Rust code follows Google's Rust Style Guide, kept in
  [`.agents/skills/rust-guide`](../.agents/skills/rust-guide/SKILL.md)
  together with the choices this project makes where the guide leaves one.
- **Emits LLVM from the first day.** The compiler builds LLVM's
  intermediate code through LLVM's own library, and LLVM produces the
  executable. This is the backend Rust, Swift and Zig are built on. It was
  chosen by the project owner over starting with C output and switching
  later. See [why LLVM](#why-llvm-from-the-start).
- **Deep modules, connected by queries.** Each part of the compiler owns one
  responsibility behind a small interface, and the parts ask each other for
  what they need. See
  [the section below](#deep-modules-connected-by-queries).
- **Rewritten in Jolt later.** When Jolt can compile a program of that size,
  the compiler is rewritten in Jolt and compiles itself. The Rust version is
  then kept only to build the first Jolt one. This is also the largest test
  of whether the ownership rules are pleasant to live with.

### Why Rust for the first compiler

Any existing language can be used to write a compiler, and the choice has no
effect on the programs Jolt produces: LLVM generates their machine code
either way. TypeScript and Rust were the two candidates.

| | Rust | TypeScript |
| --- | --- | --- |
| Using LLVM | A maintained library (`inkwell`) calls LLVM directly and type-checks what is built | LLVM code written out as text files, with no checking until LLVM reads them |
| The `jolt` tool | One native file | Needs Node or Bun, or a bundler |
| Speed of the compiler | Fast from the start | Slow until self-hosting |
| Fit for compiler code | `enum` and `match` suit syntax trees | Workable |
| Shape of the code | Rust's own ownership rules force trees and graphs into arrays with indexes, which is `Pool` and `Handle` in Jolt | A garbage collector allows shapes Jolt would reject |
| Writing the ownership checker | Next to the compiler that solved the same problem | No such reference |
| Who can read the compiler | People who know Rust | Every Jolt user |
| Moving to self-hosting | A rewrite: the structure carries over, the syntax does not | A port: most lines carry over |
| Trying out changes | Slower: Rust is strict and compiles slowly | Quick |

The last three rows are the price. Jolt exists so that TypeScript developers
need not learn Rust, and until self-hosting the compiler's own code will be
Rust. Two things reduce that:

- The tests are Jolt programs, not Rust. Anyone can add a program that must
  be accepted or rejected without reading the compiler.
- The standard library is written in Jolt as early as step 6, so that is
  where Jolt users contribute first.

The small runtime under every program (memory allocation, the task
scheduler) also starts in Rust and moves to Jolt with the standard library.

### Why LLVM from the start

| | LLVM from the start | C first, LLVM later |
| --- | --- | --- |
| Backend work thrown away | None | The whole C backend |
| Overflow checks | Built-in operations that report overflow | Hand-written checks around C's own rules for signed overflow |
| Telling the optimizer what ownership proves | Direct: a `mut` borrow is marked as the only pointer to its object | Only what C can express |
| `async` | LLVM's coroutine support | Hand-built state machines |
| `isolate` | LLVM's unwinding support | `setjmp` or a C++ runtime |
| Debugging a Jolt program | Line numbers and variables point at Jolt source | They point at generated C |
| Building for another system | LLVM targets every platform from one install; its linker comes with it | A C cross-compiler per target |
| Calling C functions | The compiler must follow each platform's rules for passing structs itself | Free: the C compiler does it |
| Reading the compiler's output | LLVM's intermediate code is harder to read than C | Easy |
| Time to the first running program | Longer | Shorter |

The last three rows are the price. The one that needs care is calling C:
passing a struct by value to a C function follows rules that differ per
platform, and LLVM leaves them to the compiler in front of it. The first
versions therefore pass structs to C by pointer only.

The compiler reaches LLVM through `inkwell`, a Rust library over LLVM's own
interface. One LLVM version is pinned and built into the `jolt` tool,
because LLVM's interface changes between versions. The pinned version is
LLVM 18.1.

The runtime is a Rust library. It is compiled when the `jolt` tool is
built and carried inside it, so `jolt build` needs no other part of Jolt
on the machine. For now the last step, linking, is done by the system's C
compiler, `cc`. LLVM's own linker replaces it when building for another
system is added.

None of this affects steps 0 and 2. The parser and the ownership checker
produce no code at all.

## Deep modules, connected by queries

This structure was set by the project owner.

The compiler splits along the lines of its phases: lexer, parser, names,
types, ownership, code generation. Each piece is a deep module. It owns one
responsibility, shows a small interface, and hides a lot of work behind it.

The lexer and parser run straight through: one file in, one syntax tree out.
After that the pieces do not run one after another in a fixed order. Each
asks for what it needs through a **query**, a function from a key to an
answer: the type of this expression, the modes of that function. Answers
are cached, so nothing is computed twice.

Three of Jolt's own rules need answers on demand, which is why this is
chosen now and not left for when the compiler is large:

| Rule | What it asks for |
| ---- | ---------------- |
| Modes are inferred | To check a call, the checker needs the modes of the function being called, which may not have been looked at yet |
| A function that takes a callback is checked together with the closure it is given | The same function is checked once per kind of closure, and each answer is kept |
| Compile-time constants | Some functions must be type-checked and run before the rest of the program is finished |

- **Each piece of logic has one implementation.** A query is the only way to
  get its answer, so a second copy of the logic has nowhere to live. This is
  the main guard against the same thing being built twice.
- **Queries start as plain cached functions**, each with a table in the
  module that owns it. A query framework, and keeping answers from one run
  of the compiler to the next, can be added later without changing the
  modules, because keys are already indexes into arrays.
- **Recursion is handled on purpose.** Two functions that call each other
  each need the other's modes first. The ownership module solves such a
  group together, by repeating until nothing changes, as
  [ownership](ownership.md#what-the-checker-has-to-do) describes.
- **Errors travel with answers.** A query returns the errors it found along
  with its result, so a cached answer still reports them.

The working rules for anyone adding code are in
[`.agents/skills/design`](../.agents/skills/design/SKILL.md).

## Compiler messages

The standard is the Rust compiler's, and it was set by the project owner. It
matters more here than in Rust: Jolt works out borrows and modes that Rust
makes the programmer write, so the message is where the programmer learns
what the compiler decided and why.

A message has four parts:

| Part | Says |
| ---- | ---- |
| What | The error's name and one sentence |
| Where | File, line and column, with the exact code underlined |
| What else | Every other place involved, each with its own label |
| Fix | What to write instead, when the compiler knows |

```
error[borrowed-while-changed]: `users` is changed while `first` still borrows from it
 --> src/main.jolt:2:1
  |
1 | const first = users[0];
  |               -------- `first` borrows from `users` here
2 | users.push(newUser);
  | ^^^^^^^^^^^^^^^^^^^ `push` changes `users`
3 | console.log(first.name);
  |             ----- the borrow is still used here
  |
help: copy what you need before the change
  |
1 | const name = users[0].name;
```

- **A message speaks only about Jolt.** It names Jolt's rule and never
  mentions TypeScript or any other language. Jolt is its own language, and
  its users will not all come from TypeScript. Comparisons belong in the
  documentation.
- **Every error has a fixed name.** It is the name a test writes in its
  `// error:` line, so the tests and the compiler's output cannot drift
  apart.
- **Every part of the syntax tree keeps its exact position** in the source
  file, from step 0 on.
- **The ownership checker records why each borrow exists**: where it started
  and where it is last used. Those are the extra places a message shows.

## Milestones

Each milestone has its own range of version numbers; see
[versions](#versions) below.

| Step | Versions | Delivers | Proves |
| ---- | -------- | -------- | ------ |
| **0. Syntax** | `0.0.x` | A Rust project for the `jolt` tool. Parser and formatter for the whole grammar; syntax highlighting. Syntax errors already follow the [message standard](#compiler-messages) | Every rule in the docs about how a line is read has a test (`T?`, `x as T ? a : b`, `try f()`, `f() catch ...`, `u8[16]`) |
| **1. Core** | `0.1.x` | Numbers, strings, functions, objects, unions, `T?`, type checking, LLVM output. `jolt run` works | A program compiles and runs |
| **2. Ownership** | `0.2.x` | Moves, borrows in parameters, locals and results, mode inference, borrow tracking, closures, error messages. Includes a checker-only model of `spawn`, `Promise` and `await` with no runtime behind it | The central design: plain TypeScript-looking code is checked with no annotations, and the closure and task rules hold |
| **3. Abstraction** | `0.3.x` | Generics, interfaces, classes, `Result` with `try` and `catch`, automatic dispose, compile-time constants | Real programs can be structured |
| **4. Library** | `0.4.x` | Arrays, `Map`, `Set`, strings, `std/fs`, `std/test`, `jolt test` | A useful command-line tool can be written |
| **5. Concurrency** | `0.5.x` | Task runtime, `async`/`await`, `spawn`, `Channel`, `Shared`, cancellation | The task borrowing rules hold |
| **6. Low level** | `0.6.x` | `unsafe`, `Ptr`, `declare function`, layout attributes, `"runtime": "none"` | The standard library can be written in Jolt |
| **7. Self-hosting** | `0.7.x` | The compiler rewritten in Jolt, built once by the Rust compiler and then by itself | Jolt can build a large real program: its own compiler |

Compile-time constants need the compiler to run Jolt code itself, which is a
small interpreter beside the LLVM output. It is listed in step 3 and is more
work than one table cell suggests.

Step 2 is the one that decides whether the project works. If the ownership
rules need to change, it is far cheaper to find out there than after the
library and runtime exist. Steps 0 and 1 are kept small for that reason.

## Where the work stands

Every part of step 0, syntax, and of step 1, core, is built. Step 2,
ownership, is under way.

| Part | State |
| ---- | ----- |
| Source positions and compiler messages | Done, in the format shown under [compiler messages](#compiler-messages) |
| Lexer | Done |
| Parser for the grammar in these documents | Done. Every code sample in `docs/` is read without error |
| Names | Done for one file: every name is looked up, following [names](basics.md#names) and the [module rules](projects.md#modules). Imports are not followed yet |
| Type checking | Done for `number`, `f32`, the sized integers, `boolean`, `string`, object types and their fields, optional types with `null` and the checks that narrow them, types that are a fixed set of strings, unions of numbers, strings and booleans with the `typeof` checks that narrow them, unions of objects that a field tells apart, unions of objects and other types, enums, functions, `let` and `const`, module-level constants, operators, template strings, `if`, `switch` and the loops, following [basics](basics.md), [numbers](types.md#numbers), [strings](types.md#strings), [optionals](types.md#optional-t), [objects](objects.md#objects) and [conditions](types.md#conditions). Everything else is reported as `not-built-yet` |
| Ownership | Started. A named object moves when it is stored in a field or a new object, returned, or passed to a function that keeps it, and a use after the move is reported. Which parameters a function changes and which it keeps is worked out from its body and the functions it calls, and one object passed for two parameters of a call is reported when the function changes or keeps either. A check of a field holds past a call that only reads the object. `clone` copies an object. A `const` can be a second name for an object or for a field of one: it borrows the object, which is protected from changes and moves while the name is in use, or owns it when the name is kept. A function that returns a parameter or a part of one returns a borrow, and a `const` declared with its result is a second name for a part of the arguments. The result can also be used where the call stands: read, passed on, changed through or returned. An object picked with `? :` or `??` is lent, moved or returned from the side that is picked. `mut` and `own` written before a parameter, and `ref` before a result type, are promises the body is checked against. A `const` declared with a function inside a function is a closure: it is called by its name, uses the variables around it where they are, and each call is checked for what its body does to them. A parameter can have a function type: a call passes it a closure, a function written in place, a declared function or a callback of its own, and the function changes what it hands to its callback only when the callback does. A closure that gives a variable away is passed to a function that calls it once at most. A function can return a closure, a declared function or a function it holds: the variables the closure uses go with it, and the variable that holds the result owns it like an object, calls it, lends it to a function and moves it on. Tasks are checked with no runtime behind them: an `async` function gives a `Promise<T>`, `await` waits for one and uses it up, a call that `await` stands right before lends what it is passed, and any other call of an `async` function moves what it is passed into its task. `spawn` starts a task with a function: awaited there, the function runs as a call of it, and anywhere else the task takes the variables the function uses. A promise that a function owns is awaited or handed on, on every way to its end. What is not built is below |
| LLVM output | Done for everything the type checker handles. A `number` is an `f64`, and an `f32` is LLVM's `float`. A string is a pointer and a size, with a count in front of its bytes that frees them when the last holder lets go. An object is its fields side by side, and a function is passed a pointer to it. A borrowed result is a pointer to where the object is kept. A function value is the address of its code and of a block: the places of the variables a closure uses while it is only passed, and the variables themselves, counted like a string, once it is kept. A `T?` is a `T` with a bit in front that says whether it is there, and a `string?` is a string whose address is zero for `null`. A value of a fixed set of strings is a number that stands for its string. A union is a number that says which type it holds, and then room for the largest of them. Integer arithmetic, `as` and `!` are checked, and a bug stops the program with a message that names the place; the stack trace is not built |
| Runtime | Started, in `runtime/`: writing to the output, a number as text, `**`, strings and their counts, joining, stopping on a bug, and the [memory check](decisions.md#designer-decisions) the tests run with |
| `jolt build <file>`, `jolt run <file>` | Build one file into a native program, with `--release` to optimize; `run` builds and runs it. One file only: no `jolt.json`, no imports |
| `jolt check <file>` | Reports syntax, name, type and ownership errors. A file with a task is checked here and not built |
| Tests | Jolt programs under `tests/`, one folder per rule: pieces of code that are only read in `tests/syntax/`, whole programs that go through every check in `tests/programs/` and are built and run when they say what they print or where they stop. The reading rules are in `tests/reading.rs`, the formatter's layout in `tests/formatting.rs`, whole messages in `tests/messages.rs` |
| Formatter (`jolt fmt`) | Done, with the layout described under [formatting](projects.md#formatting). A file with a comment in the middle of an expression, or between `}` and `else`, is refused |
| Syntax highlighting | Done: a TextMate grammar and a VS Code extension in `editors/vscode/`. On GitHub, `.jolt` files are coloured as TypeScript |
| Code samples in `docs/` as tests | Done for syntax: every `ts` block in `README.md` and `docs/` is read and formatted by `tests/doc_samples.rs`. `...` stands for left-out code |

What the parser does not read, because these documents do not describe it:
labels on loops, the comma operator, `for...in`, regular expression
literals, `throw`, class expressions, arrow functions with their own type
parameters, and `&` between types. Each is reported as an unexpected token.

What the type checker does not handle yet is valid Jolt, and it says so
with a `not-built-yet` error at the exact place: arrays, classes,
`for...of`, imports, rest parameters.

An object can be made, read, changed, compared, copied with `clone`, given
a second name with `const`, moved into a field, a new object or a function
that keeps it, lent to a function, returned from the function that owns
it and returned as a borrow from a function it was passed to. What is not
built of the ownership rules: a second name declared with `let` or with a
wider type than its object (`const b: User? = a`), a second name for an
object picked with `? :` or `??`, and an object picked with `?.` that
moves or is passed. A function that changes what it is passed is not
passed an object picked between a new one and a named one, or between two
types. The same goes for a call or an assignment that uses an object and
changes it in one step. Not built either are a parameter returned as a wider
type than its own, a function that returns a parameter and calls itself or
also keeps that parameter, and a borrow of an object that was made for the
call or lent as a wider type. A `switch` with no `default` counts as one that may match no
case, also where its cases cover every value, so a name given a new object
in each case still counts as moved after it. `mut` and `own` before a parameter and
`ref` before a result type are checked against the body of the function.
Not built are an `own` parameter that is given a new object, and a mode
on `this` or on a function type.
Spreading an object, passing one with extra fields and interfaces with
methods are not built either.

A closure is built as a `const` declared with a function inside a function,
as a function written where a call takes one, or as a function that a
`return` gives. It is called by its name, passed to a function whose
parameter has a function type, or kept by the caller it is returned to. A
function type is written on a parameter, a result or a local variable.
Not built are a function stored in a field, a function type inside another
type, `mut` and `own` on a function type, a function type that takes or
returns a function, a closure declared with `let`, with a written type or
outside every function, a call of what another call returns (`make()()`),
a closure that returns a borrow, and a closure that gives a new object to
a variable declared outside it. A kept closure cannot yet give away a
variable it uses, or share a number or a string with code around it that
still runs. Every call of a function that a variable holds counts as a
change to it: a closure that only reads is not yet told apart, so it is
not yet shared the way a string is.
A function that returns a borrow is passed only where its result is not
used, and a callback is used only by the function that was passed it, not
by a closure inside that function and not as a value to keep.

Of the tasks, the checker reads `async` functions declared at the top of a
file, `async` closures called by their name, `Promise<T>` and
`Promise<T>?` on a parameter, a result or a variable, `await`, and `spawn`
with a function written in place, a closure, a declared function or a
function that a variable holds. Not
built are `Promise.all` and the other ways to wait for several tasks, and
with them rule B, which is about tasks that run at the same time: both
wait for arrays. Not built either are an `async` function or closure used
as a value or one that returns a borrow, a promise in a field, a function
passed to a task that no `await` waits for, `spawn` with a function that a
call returns, a task whose function returns an object it uses from the
code around it, and the error for a `Promise<T>?` that is not awaited on
every path. Nothing runs a task: `jolt build` and `jolt run` say so for a
file that has one.

A module-level `const` is built from literals, operators and the constants
above it. One made by a call, one that holds an object and one that joins
strings are not built: they wait for the compiler to
[run Jolt code itself](#milestones). Until then the value is worked
out where the constant is used, so `const BIG: u8 = 200 + 100` is not a
compile error, and stops the program where `BIG` is read.

Of the unions, one that holds an object and may be `null` is narrowed by
a check only where another check has ruled `null` out.

Of the enums, a member whose value is worked out, as in `1 << 2`, an enum
as one of the types of a union, and an enum used as a value, as in
`Level[0]`, are not built. Nor is a checked way from a number to a value
of an enum, which comes with the low-level work.

Smaller things are known and not done. Two cases of a `switch` that hold
the same object are not reported. `? :` between two different sets of
strings is rejected, where its type could be the strings of both. A
function that calls itself without end is stopped by the system, with no
`bug[...]` line of Jolt's own. Code nested tens of thousands of levels
deep is reported as `nested-too-deep` only after some seconds.

## Versions

A version is three numbers, `0.M.R`. This scheme was set by the project
owner.

- **`M` is the milestone** the release belongs to, from the table above.
- **`R` counts releases inside that milestone.** It starts at 0 and goes up
  by one with every release, for as long as the milestone takes. There is no
  limit: `0.0.29` is fine.
- **When a milestone is finished, `M` goes up and `R` starts again at 0.**

```
0.0.0   first release of the syntax milestone
0.0.1
...
0.0.8   syntax is finished here
0.1.0   first release of the core milestone
0.1.1
...
0.7.x   self-hosting
0.8.x   whatever comes next: fixing bugs, missing features, stabilising
...
1.0.0   only when the project owner decides the language is ready
```

- The middle number always says how far the project has got. `0.2.5` means
  syntax and core are done and ownership is being built.
- A milestone counts as finished when what its "Proves" column says is true
  and its tests pass. Fixes to an earlier milestone are released under the
  current number; the middle number never goes back.
- **Finishing self-hosting does not make `1.0.0`.** There will still be bugs
  to fix and things to add. That work gets further milestones and further
  middle numbers (`0.8.x`, `0.9.x`, `0.10.x`, and so on). `1.0.0` is a
  separate decision, made by the project owner when the language is stable
  enough to promise that code written for it will keep working.
- Before `1.0.0` anything may change between releases.
- Each release is a git tag, `v0.0.3`, and `jolt --version` prints the same
  number.
- Every finished piece of progress is a release, however small. Its notes
  are in [`CHANGELOG.md`](../CHANGELOG.md).

This is the version of the `jolt` tool. It is separate from `"edition"` in
`jolt.json`, which names the version of the language a package is written
in.

## What each step is tested against

- **A conformance suite**: small programs that must compile, and small
  programs that must be rejected with a specific error, given by name. A
  piece of code that shows how a line is read sits in `tests/syntax/` and
  is taken as far as the parser. A whole program sits in `tests/programs/`
  and is taken through every check the compiler has. A program that says
  what it prints is also built and run, and its output must match line for
  line. One that says where it stops must stop there, with the bug it
  names.
- **Reading rules**: where a line could be read two ways, a test gives the
  line and the same line with brackets that spell out the reading, and
  checks that both give the same syntax tree.
- **The examples in these documents**: every code block in `docs/` becomes a
  test, so the design and the compiler cannot drift apart.
- **Benchmarks against Rust and Go** from step 4 onward, so the speed claim
  is measured as soon as there is something to measure.

## Risks

| Risk | What would show it | Fallback |
| ---- | ------------------ | -------- |
| Inferred modes give confusing errors | Step 2: errors that point far from the real cause | Require `mut` / `own` on more signatures |
| Borrow tracking rejects too much ordinary code | Step 2: common TypeScript patterns fail | Refine the rules; add targeted standard library helpers |
| Borrowing tasks cannot be proven safe through helpers | Step 5 | Tasks own their data unless awaited directly |
| Checking a function again for each closure gives errors that point into library code, or slow builds | Step 2 | Require `mut` / `own` on callback parameter types, so a function is checked once |
| LLVM slows down the early steps, or its interface changes under the compiler | Step 1 takes much longer than planned; an LLVM upgrade breaks the build | Pin one LLVM version; keep step 1 to the few instructions it needs |
| Safety checks cost more than expected (overflow checks, string counts, a lock per `Shared` access) | Step 4 and 5 benchmarks | Remove checks the compiler can prove unnecessary; offer unchecked forms inside `unsafe` |
| Rewriting the compiler in Jolt is painful | Step 7 | Treat the pain points as design bugs and fix the language before release |
| Few Jolt users can work on a Rust compiler | Slow progress before step 7 | Keep tests and the standard library in Jolt; move self-hosting earlier |
