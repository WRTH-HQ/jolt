# Roadmap

Status: Steps 0–7 are built and Jolt is fully self-hosted (`v0.8.2`). See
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
 --> src/main.jt:2:1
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
| **6. Low level** | `0.6.x` | `unsafe`, `Pointer<T>`, `declare function`, layout attributes, `Array<T, N>`, heap boxing, `"runtime": "none"` | The standard library can be written in Jolt |
| **7. Self-hosting** | `0.7.x` | The compiler rewritten in Jolt, built once by the Rust compiler and then by itself | Jolt can build a large real program: its own compiler |

Compile-time constants need the compiler to run Jolt code itself, which is a
small interpreter beside the LLVM output. It is listed in step 3 and is more
work than one table cell suggests.

Step 2 is the one that decides whether the project works. If the ownership
rules need to change, it is far cheaper to find out there than after the
library and runtime exist. Steps 0 and 1 are kept small for that reason.

## Where the work stands

Step 0, syntax, step 1, core, step 2, ownership, step 3, abstraction, and
step 4, the library, are built. `examples/words.jt` is the command-line
tool the row of step 4 asks for: it reads a file named on the command
line, counts its words in a `Map`, sorts them and prints the most
frequent. What each part still lacks is said where the part is described,
and where it goes is listed under
[what step 4 leaves](#what-step-4-leaves).

Step 5, concurrency, is built. A program with tasks is built and run: a
call of an `async` function or closure starts a task and runs it up to its
first wait, `spawn` starts a task of its own from any function, `await`
waits for a task, a promise is named, passed, returned and held as a
`Promise<T>?`, and a promise that is let go of ends its task, which runs
its cleanups. `Promise.all`, `Promise.allSettled`, `Promise.race` and
`timeout` wait for several tasks at once, written in the call, held in an
array of promises, or started by the `map` of an array. A task that no
`await` waits for where it starts takes along what it is passed and the
variables its function uses; tasks that are waited for where they start
borrow, and those that are waited for together may read the same object
and not change it, which is the error `changed-by-tasks`. A `Channel<T>`
passes values between tasks, with `send`, `receive`, `close` and `for
await`; a `Shared<T>` is one object that many handles reach with `read`
and `update`, with `Weak<T>` for back links; and a `TaskGroup` keeps a
changing set of tasks. `sleep` and `timeout` come from `std/time`. Tasks
run on every core, and a program in which every task waits stops with the
bug `stuck`. What step 5 leaves, and which step builds it, is listed under
[what step 5 leaves](#what-step-5-leaves).

Step 6, low level, is built. `Bytes` and checked `view(start?, end?)` slices,
wrapping/clamping/safe integer math (`import { wrap, clamp, safe } from "std/math"`),
`unsafe` blocks and expressions, `@extern("C") declare function`, raw pointers
(`Pointer`), volatile I/O (`volatile`), lock-free atomics (`Atomic<T>`) in
`std/mem`, layout attributes (`@layout("C")`, `@packed`, `@align(N)`) with
compile-time `sizeOf<T>()` and `alignOf<T>()`, inline fixed-size arrays
(`Array<T, N>` and `Array.fill`), automatic heap boxing for recursive types and
dynamic interface values, `"runtime": "none"` freestanding builds via
`jolt.json` or `--runtime none`, `T extends Copy`, default type parameters,
generic class methods, generic arrow functions, generic interfaces with
methods, compile-time `const` objects/tuples/fixed-size arrays in `.rodata`,
functions and `Promise<T>` in fields and arrays, `[Symbol.dispose]()` cleanups
in containers, `isolate` crash containment with `CrashError`, `std/time` clocks
(`nowMs`, `monotonicMs`), `std/json` (`parse<T>`, `stringify`, `parseValue`,
`JsonValue`, `JsonError`), and `std/net` (`TcpListener`, `TcpStream`, `NetError`) are all implemented.

Step 7, self-hosting, is built (`v0.7.5`). The compiler (`compiler/`), the
minimal language core (`lib/core/`, `libjolt_core.a`), and the full multi-file
standard library (`lib/std/`: `math/`, `crypto/`, `regex/`, `json/`, `fs/`,
`io/`, `net/`, `http/`, `process/`, `collections/`, `time/`, `os.jt`, `path.jt`,
`random.jt`, `mem.jt`, `test.jt`) are written in pure Jolt (`.jt`) with
`camelCase` functions/variables and `PascalCase` types. Standard library
modules are loaded lazily on demand and own their own implementations directly
(zero duplicate runtime shims). The Rust bootstrap workspace has been retired
after verifying a byte-for-byte identical Stage 2 == Stage 3 fixed-point
bootstrap for both `libjolt_core.a` and the `jolt` compiler binary, with all
conformance, documentation, freestanding, showcase, HTTPS/TLS, C ABI, DWARF,
package manager, formatter, and LSP tests passing under `JOLT_CHECK_MEMORY=1`.

The first version of the library followed Node where it should have been
Jolt's own. [The correction](decisions.md#the-library-corrected) is
applied, every row of it: program arguments, text to
number, no `process`, `console` with its levels and Jolt's own format
for values, `NaN` and `Infinity` under `Number` alone, `random` from
`std/random`, `std/fs` with names of its own and a `kind` in its
errors, one text for a number wherever it is written, counts that
have to be whole numbers from zero up, the rule of `Math.round`
written down as Jolt's own, `sort` working in one buffer, parts of a
string that share its bytes, `slice` giving a view, the reading
methods of an array on a view, `mut` views, views as results, `find`,
`at` and `Map.get` giving the element where it is, `filter` giving
a lazy view, `expect` borrowing its value, and `Map` and `Set` finding
a key through a hash table. What follows
describes the library as it is built now.

Arrays are built with
`[...]`, `length`, an element by its number, `push`, `pop`, `shift`,
`unshift`, `reverse`, `sort`, `at`, `includes`, `indexOf`,
`lastIndexOf`, `join`, `clone`, `for...of`, printing, `concat` and
`...` in an array. `slice` gives a `View<T>` of any
array, with `length`, `[i]`, `for...of`, `slice`, `clone` and the
methods of an array that only read, and a view is taken by a parameter
and held by a `const`. A `mut` view, made with `mut` in front of what
makes the view, writes to its array with `[i] = value`, `reverse` and
`sort`, and is exclusive. A function gives back a view of what it was
passed, and `keys` and `values` of a `Map` and a `Set` are such views.
A `mut` view as a result is not built. The methods that take a
function are written in Jolt, in `library/array.jt`: `forEach`, `map`,
`some`, `every`, `findIndex`, `reduce`, `find` and `at`. `find`, `at`
and `Map.get` give an object where it is, as a borrow that may be
`null`. `filter` gives a lazy view, which is gone through with
`for...of`, `forEach`, `map`, `find`, `some`, `every`, `reduce`,
`count` and `clone`, where it is made or under the `const` that holds
it. Not built of it are `join` and the methods that search, a lazy view
passed to a function, and one gone through in a closure. Strings are built with their methods,
`byteLength`, `for...of` through their characters, and positions:
`StringPos`, `indexOf`, `lastIndexOf`, `slice`, `charAt`, `start`, `end`,
`next` and `prev`. A number comes from text with `parse` on its type, as
in `number.parse(text)`, and text from a value with `String`, `toString` and
`toFixed`, and `Math` has its functions and numbers. `args()` and
`program()` from `std/os` give what the program was started with, `env`
reads the environment and `exit` ends the program. The modules
of the library are written in Jolt, in `library/`, and `std/fs` is the
first: `readText`, `writeText`, `exists` and `IoError`, reached with
`import`. Arrays are compared with `===`, element by element at any
depth. `sort` and `reverse` give an array with no name on. Arrays of
objects with a cleanup are not built. A program is made of files that
import from each other by a relative path, with what is wrong in a
file shown in that file; `import * as`, export lists, a dependency
under a bare name and `jolt.json` are not built. `std/test` has
`test` and `expect` with `toBe` and `toEqual`, and `jolt test` runs the
`*.test.jt` files it finds: a test that is `async` waits for tasks.
`expect` borrows the value it is passed, and its `Expectation` is that
value where it is kept. A function with type parameters takes a
`View<T>`, and a type parameter cannot stand for a view.
`Map` and `Set` are built as classes written in Jolt, with `size`,
`has`, `get`, `getOrInsert`, `set`, `add`, `delete`, `clear`, `forEach`,
`keys` and `values`. They find a key through a hash table, which is written in
Jolt with them: the hash of a key is made by the compiler from what
`===` compares. `for...of` goes through a `Set` with one name and
through a `Map` with a name for the key and one for the value,
`getOrInsert` gives a value where the `Map` keeps it, `NaN` is a key,
and a key that is changed where its collection keeps it is the compile
error `key-changed`.

Of what [step 2](#what-step-2-leaves) and [step 3](#what-step-3-leaves)
left for step 4, two parts are built: the borrow that may be `null`,
which `find`, `at` and `Map.get` on objects waited for, and the
interfaces the language has of its own, `Equatable`, `Comparable`,
`Clone` and `Hashable`, on the type parameter of a function and of a
class. The rest moves on, with what step 4 itself leaves, and is listed
under [what step 4 leaves](#what-step-4-leaves).

| Part | State |
| ---- | ----- |
| Source positions and compiler messages | Done, in the format shown under [compiler messages](#compiler-messages) |
| Lexer | Done |
| Parser for the grammar in these documents | Done. Every code sample in `docs/` is read without error |
| Names | Done: every name is looked up, following [names](basics.md#names) and the [module rules](projects.md#modules). A name imported from another file of the program, or from a module of the library, is the name of what that file exports |
| Type checking | Done for `number`, `f32`, the sized integers, `boolean`, `string`, object types and their fields, optional types with `null` and the checks that narrow them, types that are a fixed set of strings, unions of numbers, strings and booleans with the `typeof` checks that narrow them, unions of objects that a field tells apart, unions of objects and other types, enums, functions, `let` and `const`, module-level constants, operators, template strings, `if`, `switch` and the loops, following [basics](basics.md), [numbers](types.md#numbers), [strings](types.md#strings), [optionals](types.md#optional-t), [objects](objects.md#objects) and [conditions](types.md#conditions). Everything else is reported as `not-built-yet` |
| Ownership | Done for numbers, strings, objects, functions and tasks. A named object moves when it is stored in a field or a new object, assigned to a variable (`const b = a` or `let b = a`), returned, or passed to a function that keeps it, and a use after the move is reported. Which parameters a function changes and which it keeps is worked out from its body and the functions it calls, and one object passed for two parameters of a call is reported when the function changes or keeps either. A check of a field holds past a call that only reads the object. `clone` copies an object. A `const` declared with a field, an element, a view or a borrowed result borrows it, protecting its source from changes and moves while the name is in use, or owns it when the name is kept, has a wider type or is declared with a choice between objects. A `const` or `let` declared with another whole variable owns its object, moving it from the first name. A function that returns a parameter or a part of one returns a borrow, and a `const` declared with its result is a second name for a part of the arguments. The result can also be used where the call stands: read, passed on, changed through or returned. An object picked with `? :` or `??` is lent, moved or returned from the side that is picked. `mut` and `own` written before a parameter, and `ref` before a result type, are promises the body is checked against. A `const` declared with a function inside a function is a closure: it is called by its name, uses the variables around it where they are, and each call is checked for what its body does to them. A parameter can have a function type: a call passes it a closure, a function written in place, a declared function or a callback of its own, and the function changes what it hands to its callback only when the callback does. A closure that gives a variable away is passed to a function that calls it once at most. A function can return a closure, a declared function or a function it holds: the variables the closure uses go with it, and the variable that holds the result owns it like an object, calls it, lends it to a function and moves it on. Tasks are checked and run: an `async` function gives a `Promise<T>`, `await` waits for one and uses it up, a call that `await` stands right before lends what it is passed, and any other call of an `async` function moves what it is passed into its task. `spawn` starts a task with a function: awaited there, the function runs as a call of it, and anywhere else the task takes the variables the function uses. A promise that a function owns is awaited or handed on, on every way to its end. What later steps add is below |
| LLVM output | Done for everything the type checker handles. A `number` is an `f64`, and an `f32` is LLVM's `float`. A string is a pointer and a size, with a count in front of its bytes that frees them when the last holder lets go. An object is its fields side by side, and a function is passed a pointer to it. A variable whose object or array moves on holds nothing from there, so an array has one holder and is never copied because two places count it. A borrowed result is a pointer to where the object is kept. A function value is the address of its code and of a block: the places of the variables a closure uses while it is only passed, and the variables themselves, counted like a string, once it is kept. A `T?` is a `T` with a bit in front that says whether it is there, and a `string?` is a string whose address is zero for `null`. A value of a fixed set of strings is a number that stands for its string. A union is a number that says which type it holds, and then room for the largest of them. Integer arithmetic, `as` and `!` are checked, and a bug stops the program with a message that names the place; the stack trace is not built. An `async` function is an LLVM coroutine: its task is one block that holds its variables and its value, and a promise is the address of that block. A function that `spawn` runs and that is not `async` gets a coroutine of its own that calls it |
| Runtime | Started, in `runtime/`: writing to the output, a number as text, `**`, strings, their counts and their methods, joining, arrays, stopping on a bug, tasks with their queue and timers on every core, the groups that wait for several tasks, channels, shared objects, task groups, and the [memory check](decisions.md#designer-decisions) the tests run with |
| `jolt build <file>`, `jolt run <file>` | Build a file, with the files it imports from, into a native program, with `--release` to optimize; `run` builds and runs it. There is no `jolt.json` yet, so the file to start in is named |
| `jolt test [path]` | Runs the tests of the `*.test.jt` files it is given or finds, and ends with 0 when all pass |
| `jolt check <file>` | Reports syntax, name, type and ownership errors |
| Tests | Jolt programs under `tests/`, one folder per rule: pieces of code that are only read in `tests/syntax/`, whole programs that go through every check in `tests/programs/` and are built and run when they say what they print or where they stop. The reading rules are in `tests/reading.rs`, the formatter's layout in `tests/formatting.rs`, whole messages in `tests/messages.rs`, and the `jolt test` command and the examples in `tests/testing.rs` |
| Formatter (`jolt fmt`) | Done, with the layout described under [formatting](projects.md#formatting). A file with a comment in the middle of an expression, or between `}` and `else`, is refused |
| Syntax highlighting | Done: a TextMate grammar and a VS Code extension in `editors/vscode/`. On GitHub, `.jt` files are coloured as TypeScript |
| Code samples in `docs/` as tests | Done for syntax: every `ts` block in `README.md` and `docs/` is read and formatted by `tests/doc_samples.rs`. `...` stands for left-out code |

What the parser does not read, because these documents do not describe it:
labels on loops, the comma operator, `for...in`, regular expression
literals, `throw`, class expressions, arrow functions with their own type
parameters, and `&` between types. Each is reported as an unexpected token.

What the type checker does not handle yet is valid Jolt, and it says so
with a `not-built-yet` error at the exact place: rest parameters.

Of the classes, fields, the constructor and its parameters that are
fields, `new`, methods, getters and setters, `static`, `this`, `private`
and `readonly` are built: a class is its own type, a constructor gives
every field a value before it uses `this`, and a method is checked against
the ownership rules with the object it is called on as one more thing it
is passed. A method can say what it does to its object with `mut this` or
`own this`. Not built are a class with type parameters, a getter that
returns a borrow, and `+=` on a name with a getter and a setter.

An interface with methods can be declared, and `implements` is checked:
the class has each field and method with the same types, and no method of
it changes or keeps more than the interface says. A function declared in
the module takes an object of any class the interface fits as a parameter:
it is compiled once for each class it is called with. An interface can
extend others. Not built: an interface with methods as the type of
anything else, such as a parameter of a method or of a closure, a
variable, a field, a result or a `Box`.

Cleanup with `[Symbol.dispose]` is built for an object that a variable
holds, on its own, in a `T?`, in a union or in a `Result`: the cleanup runs
on every way out of the block, for an object with no name once its statement
has used it, and for the old object of a variable that is given a new one.
Such an object is lent to functions and methods, returned, moved to
another variable, passed to a function that keeps it, and kept in a field,
where it is cleaned up with the object that holds it. Not built: moving
one out of a field or out of an object with no name, one that a kept
function or a task takes, a field that gets its first value after other
code of the constructor, a parameter with a default, a variable declared
with no value, and a `clone` that the class writes itself.

An object can be made, read, changed, compared, copied with `clone`, moved
into a variable, a field, a new object or a function that keeps it,
borrowed from a field, an element, a view or a borrowed result, lent to a
function, returned from the function that owns it and returned as a borrow
from a function it was passed to. What is not built of the ownership rules is a borrow of a wider type than the object
has where it is kept: a parameter returned as a wider type than its own, a
borrow from an argument that was lent as a wider type, a `const` of a
wider type for a borrowed result, and an object picked with `?.` that
moves or is passed. A function that changes what it is passed is not
passed an object picked between a new one and a named one, or between two
types, and an object lent as a wider type is not changed by a later
argument of the same call. Printing an object, or comparing one, together
with a value that changes it is not built. Not built either are a
returned parameter that has a default, a name for an object outside every
function, and a mode on `this` or on a function type.
Spreading an object, passing one with extra fields and interfaces with
methods are not built either.

A closure is built as a `const` declared with a function inside a function,
with or without a type, as a function declared inside a function, as a
function written where a call takes one, or as a function that a `return`,
a `let` or an assignment keeps. It is called by its name, passed to a
function whose parameter has a function type, or held by a variable. A
function type is written on a parameter, a result or a local variable, and
the function that a call returns can be called where it stands.
Not built are a function stored in a field, a function type inside another
type, `mut` and `own` on a function type, a function type that takes or
returns a function, and a closure outside every function. A kept closure
cannot yet give away a variable it uses, or share a number or a string
that is given new values with a closure around it. Every call of a
function that a variable holds counts as a change to it: a closure that
only reads is not yet told apart, so it is not yet shared the way a string
is.
A function that returns a borrow is passed only where its result is not
used, and a callback is used only by the function that was passed it, not
by a closure inside that function and not as a value to keep.

Of the tasks, the checker reads `async` functions, `async` closures called
by their name, `Promise<T>` and `Promise<T>?` on a parameter, a result or
a variable, `await`, and `spawn` with a function written in place, a
closure, a declared function or a function that a variable or a call
gives. Not
built are an `async` function or closure used
as a value, a promise in a field, and a function passed to a task that no
`await` waits for. The tasks themselves run.

### What step 2 leaves

Every ownership rule that can be written with numbers, strings, objects,
functions and tasks is checked. The rules below need something a later
step builds. Until then each is reported as `not-built-yet` at the exact
place, and nothing that breaks one of them is accepted.

- **Step 3, with classes and generics**, took the mode on `this`. The rest
  of what was left for it moves on with what step 3 itself leaves, and is
  listed [there](#what-step-3-leaves): functions and promises in fields,
  `mut` and `own` on a function type, the kinds of kept closure, an
  `async` function used as a value, and an object outside every function.
- **Step 4, with arrays**, took the borrow that may be `null`: a `User`
  in an array, returned by `find` as a `User?`. A borrow lent as any
  other wider type, an object picked with `?.` that moves or is passed,
  and `Promise.all`, `Promise.race` and rule B of
  [concurrency](concurrency.md), which take an array of promises, move
  on with [what step 4 leaves](#what-step-4-leaves).
- **The generated code.** Four cases are checked and not yet written out
  as code: a function that changes its argument is passed a choice between
  a new object and a named one, or between two types; an object lent as a
  wider type is changed by a later argument of the same call; an object is
  printed or compared together with a value that changes it; and `&&=` or
  `||=` gives an object.

Of the errors, `Result<T, E>`, `Ok`, `Err`, `try`, `catch` with a value,
a block or an arrow, a `Result` left unused, `panic` and a `main` that
returns a `Result` are built, and so is `instanceof`, which tells the
classes of an error apart. `try` and `catch` are built together with
`await`: `try await` passes on the error a task gives. Not built is
`isolate`.

Of the generics, a function declared in the module and a class can have
type parameters: each is checked as it is written, with a type parameter
as a type nothing is known of, and compiled once for each set of types it
is used with. A `type` and an interface with fields alone can have them
too, as in `type Pair<A, B> = { first: A; second: B }`. A type parameter is used as the type of a parameter, of a
field or of a result, on its own, as `T?`, in a function type, in a
`Result` and as a type of a generic class, and one of a function can
extend an interface or an object type. Not built: an interface with
methods and type parameters, type parameters on a method or a closure,
`extends` on a type parameter of a class or of a type, a default on a type
parameter, a `static` member of a generic class, the interfaces the language has of its own such
as `Equatable` and `Copy`, and a type parameter inside any other type.

A module-level `const` is worked out while compiling: the compiler runs
the constant's own code and the functions of the file it calls, and writes
the result into the program. That covers numbers, booleans and strings,
with arithmetic, comparisons, joined strings, local variables, `if`, loops
and calls. A value that cannot be worked out, as in
`const BIG: u8 = 200 + 100`, is a compile error. Not built: a constant
that holds an object, and code that uses objects, closures, `switch`,
division and bit operations on integers, or conversions from a `number` to
an integer while it is worked out.

Of the unions, one that holds an object and may be `null` is narrowed by
a check only where another check has ruled `null` out.

Of the enums, a member whose value is worked out, as in `1 << 2`, an enum
as one of the types of a union, and an enum used as a value, as in
`Level[0]`, are not built. Nor is a checked way from a number to a value
of an enum, which comes with the low-level work.

### What step 3 leaves

Classes, interfaces, generics, `Result` with `try` and `catch`, cleanup and
constants worked out while compiling are each built far enough that a
program is structured with them: one class holds another, a function is
written against an interface or a type parameter, an error is passed up or
dealt with, and what is opened is closed on every path. What is listed as
not built in the paragraphs above goes to the step that builds what it
needs. Until then each is reported as `not-built-yet` at the exact place.

- **Step 4, with arrays and the library**, took the interfaces the
  language has of its own, `Equatable`, `Comparable`, `Clone` and
  `Hashable`, with `extends` on the type parameter of a class. What else
  was left for it moves on with
  [what step 4 leaves](#what-step-4-leaves): an interface with methods
  as the type of a value, in a `Box`; `Copy`; type parameters on a
  method and on a closure, an interface with methods and type
  parameters, and a default for a type parameter; a constant that holds
  an object or an array; and a function or a promise in a field, with
  the modes on a function type.
- **Step 5, with the task runtime**, took `try` and `catch` together
  with `await`. An `async` function used as a value, an object with a
  cleanup that a task or a kept function takes, a cleanup that has to
  wait, and `isolate` move on with
  [what step 5 leaves](#what-step-5-leaves).
- **The generated code and smaller rules.** An object with a cleanup that
  moves out of a field or out of an object with no name, a field that
  holds one and gets its first value after other code of the constructor,
  a `clone` that such a class writes itself, a `static` member of a generic
  class, a getter that returns a borrow, and `+=` on a name with a getter
  and a setter.

Smaller things are known and not done. Two cases of a `switch` that hold
the same object are not reported. `? :` between two different sets of
strings is rejected, where its type could be the strings of both. A
function that calls itself without end is stopped by the system, with no
`bug[...]` line of Jolt's own. Code nested tens of thousands of levels
deep is reported as `nested-too-deep` only after some seconds.

### What step 4 leaves

Arrays, views, `Map`, `Set`, strings, `std/fs`, `std/os`, `std/random`,
`std/test` and `jolt test` are built, the library is Jolt's own and no
longer a copy of another, and a program is made of files that import from
each other. What is listed as not built goes to the step that builds what
it needs. Until then each is reported as `not-built-yet` at the exact
place, or is a compile error that says what to write.

- **Step 5, with the task runtime**, took `Promise.all`,
  `Promise.race` and rule B of [concurrency](concurrency.md), with
  arrays of promises, and `sleep` and `timeout` of `std/time`. A function
  or a promise in a field, a function type inside another type, `mut`
  and `own` on a function type and the two kinds of kept closure they
  name, a callback that is kept as a value, a lazy view that is passed to
  a function or gone through in a closure, and the rest of `std/time` and
  `std/net` move on with [what step 5 leaves](#what-step-5-leaves).
- **Step 6, with the heap types written in Jolt.** `Box<T>`, which
  [low-level programming](low-level.md#boxt) describes: a type that
  holds itself, as in `next: Box<Node>?` and, through an array, in
  `kids: Tree[]`, and an interface with methods as the type of a
  variable, a field, a result or an element, as in `Box<Shape>[]`.
  `Copy` on a type parameter, type parameters on a method and on a
  closure, an interface with methods and type parameters, and a default
  for a type parameter, which the collections use once they are written
  with `Ptr`. A constant that holds an object or an array, with objects,
  `switch` and integer division in the code that works it out: its
  value is laid out in the program's data, as a fixed-size array is.
  Fixed-size arrays `T[N]`, arrays of objects with a cleanup, and a
  borrow lent as a wider type other than `T?`.
- **No step of the table.** `jolt.json`, a dependency under a bare name,
  `jolt new` and `jolt add`, `import * as`, an export list, and an
  embedded file. A program names the file it starts in until then.
- **Smaller things, known and not done.** A `mut` view as a result.
  `join` and the methods that search on a lazy view. An element of a view
  that has no name, changed where it is: `counts.values()[0].times += 1`
  is refused, and a `const` for the view makes it work. A borrowed `T?`
  that is passed, before it is checked for `null`, to a function that
  changes it. A loop that keeps the elements of the array it goes
  through. Comparing with `<` an object of a class that says how. An
  error the checker finds inside the library's own code is shown at the
  end of the file, where it should be shown at the call; the built-in
  interfaces now stop the known cases before they get there.

### What step 5 leaves

Tasks run on every core, are waited for one at a time or several at once,
pass values through channels and share objects through `Shared`, and are
ended with their owner. Rule A and rule B of
[concurrency](concurrency.md) are checked by the compiler. What was left
for step 5 by the steps before it, and is not about running tasks, goes
on to the step that builds what it needs. Until then each is reported as
`not-built-yet` at the exact place.

- **Step 6, with the heap types written in Jolt.** A function or a
  promise in a field, a function type inside another type, `mut` and
  `own` on a function type and the two kinds of kept closure they name,
  a callback kept as a value, an `async` function used as a value, a
  function passed to a task that no `await` waits for, and a lazy view
  passed to a function or gone through in a closure. Each is a value
  whose code is chosen when the program runs, kept in memory a field or
  an element owns: the same layout that `Box<Shape>` gives an interface
  with methods, which step 6 builds with `Ptr`. With them go an object
  with a cleanup that a task, a kept function, a channel or a `Shared`
  takes, as arrays of objects with a cleanup do, and `isolate`, which
  needs the unwinding of step 6. The rest of `std/time` and `std/net`
  are written with the library in step 6.
- **No step of the table.** A cleanup that has to wait for a task.
- **Smaller things, known and not done.** A promise read out of an
  array of promises, a type parameter of a program's own function that
  stands for a promise, and a `TaskGroup` used another way than through
  its owner's name. A `join` that no `await` waits for where it is called.
  Tasks that borrow through `map` and are passed an object made for the
  call, or one lent as a wider type. `Promise.race` of an array that may
  be empty is checked when the program runs, as the bug `empty-race`.
  Two shared objects that hold handles to each other are never freed,
  and dropping a promise inside `update` waits for ever where that task
  waits for the same lock: [what is not prevented](concurrency.md#what-is-not-prevented)
  says so.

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
- Releases are cut for completed, tested, and documented major features or
  milestones, for a grouped batch of smaller fixes (such as before a large
  change), or when the project owner asks — not for single small fixes.
  One feature may span multiple commits before being tagged. Each
  release's notes are in [`CHANGELOG.md`](../CHANGELOG.md).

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
