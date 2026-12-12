//! The text of whole compiler messages.

use std::path::Path;
use std::process::Command;

use jolt::compile::{self, BuildError};
use jolt::source::SourceFile;

fn messages(text: &str) -> String {
    let source = SourceFile::new("main.jolt".to_owned(), text.to_owned()).expect("a test is small");
    let rendered: Vec<String> = compile::check(&source)
        .iter()
        .map(|diagnostic| diagnostic.render(&source))
        .collect();
    rendered.join("\n")
}

// roadmap #compiler-messages
#[test]
fn a_fix_shows_the_line_as_it_should_be_written() {
    let found = messages(
        "\
function main() {
  const count = 3;
  if (count) {}
}
",
    );
    let expected = "\
error[not-a-condition]: a condition is a `boolean`, and this is a `number`
 --> main.jolt:3:7
  |
3 |   if (count) {}
  |       ^^^^^ this is a `number`
  |
help: compare it with `0`
  |
3 |   if (count !== 0) {}
";
    assert_eq!(found, expected);
}

// roadmap #compiler-messages
#[test]
fn a_mismatch_shows_where_the_expected_type_comes_from() {
    let found = messages(
        "\
function add(a: number, b: number): number {
  return a + b;
}

function main() {
  console.log(add(1, \"2\"));
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `number`, found a `string`
 --> main.jolt:6:22
  |
1 | function add(a: number, b: number): number {
  |                            ------ `add` takes a `number` here
 ...
6 |   console.log(add(1, \"2\"));
  |                      ^^^ this is a `string`
";
    assert_eq!(found, expected);
}

// roadmap #compiler-messages
#[test]
fn a_misspelt_name_is_shown_with_the_name_it_is_close_to() {
    let found = messages(
        "\
function main() {
  const total = 3;
  console.log(totl);
}
",
    );
    let expected = "\
error[unknown-name]: `totl` is not declared
 --> main.jolt:3:15
  |
3 |   console.log(totl);
  |               ^^^^ no variable, function or import has this name here
  |
help: `total` has a similar name
  |
3 |   console.log(total);
";
    assert_eq!(found, expected);
}

// roadmap #compiler-messages
#[test]
fn a_message_names_no_other_language() {
    let found = messages(
        "\
let requests = 0;
console.log(requests);

function partial(n: number, text): number {
  const limit = 10;
  limit = 20;
  if (text) {}
  flags | 1;
  const label = n || \"none\";
  if (n > 0) return \"one\";
}

function main(): number {
  return partial(1);
}
",
    );
    for word in ["TypeScript", "JavaScript", "Rust", "Node"] {
        assert!(!found.contains(word), "a message names {word}:\n{found}");
    }
}

// projects #the-program-entry
#[test]
fn a_file_with_no_main_is_not_built() {
    let text = "\
function double(n: number): number {
  return n * 2;
}
";
    let source = SourceFile::new("main.jolt".to_owned(), text.to_owned()).expect("a test is small");
    let output = Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-main");
    let Err(BuildError::Rejected(diagnostics)) = compile::build(&source, &output, false) else {
        panic!("a file with no `main` was built");
    };
    let found: Vec<String> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&source))
        .collect();
    let expected = "\
error[no-main]: a program starts in `main`, and this file has no `main`
 --> main.jolt:4:1
  |
4 | 
  | ^ the file ends with no `main` declared
  |
help: add `function main() { ... }`
";
    assert_eq!(found.join("\n"), expected);
}

// types #numbers
#[test]
fn two_integer_types_are_both_shown() {
    let found = messages(
        "\
function main() {
  const count: i32 = 5;
  const size: u32 = 6;
  console.log(count + size);
}
",
    );
    let expected = "\
error[type-mismatch]: `+` works on two numbers of one type, and these are an `i32` and a `u32`
 --> main.jolt:4:23
  |
4 |   console.log(count + size);
  |               ----- this is an `i32`
  |                       ^^^^ this is a `u32`
  |
help: convert one side with `as`, as in `count as i64`
";
    assert_eq!(found, expected);
}

// errors #errors-and-bugs-are-different-things
#[test]
fn a_bug_names_what_happened_and_where() {
    let text = "\
function main() {
  let level: u8 = 250;
  level += 10;
}
";
    let source = SourceFile::new("main.jolt".to_owned(), text.to_owned()).expect("a test is small");
    let program = Path::new(env!("CARGO_TARGET_TMPDIR")).join("a-bug");
    compile::build(&source, &program, false).expect("the program is correct");
    let ran = Command::new(&program).output().expect("the program runs");
    let expected = "\
bug[integer-overflow]: `+=` gave a number that does not fit in a `u8`
 --> main.jolt:3:3
";
    assert_eq!(String::from_utf8_lossy(&ran.stderr), expected);
    assert_eq!(ran.status.code(), Some(70));
}

// types #union-types
#[test]
fn a_union_used_as_one_of_its_types_is_shown_with_the_check_to_write() {
    let found = messages(
        "\
type Size = i32 | number;

function double(x: string | number): number {
  return x * 2;
}

function main() {}
",
    );
    let expected = "\
error[ambiguous-union]: `i32` and `number` cannot be told apart in a union
 --> main.jolt:1:19
  |
1 | type Size = i32 | number;
  |             --- `typeof` says `\"number\"` for this
  |                   ^^^^^^ `typeof` says `\"number\"` for this too
  |
help: a union holds one number type at most

error[invalid-operand]: `*` works on numbers, and this is a `string | number`
 --> main.jolt:4:10
  |
4 |   return x * 2;
  |          ^ this is a `string | number`
  |
help: `typeof` tells which type it holds, as in `if (typeof x === \"number\")`
";
    assert_eq!(found, expected);
}

// types #enums
#[test]
fn a_switch_names_the_members_it_has_no_case_for() {
    let found = messages(
        "\
enum Level {
  Low,
  Middle,
  High,
}

function show(level: Level): string {
  switch (level) {
    case Level.Low:
      return \"low\";
  }
}

function main() {}
",
    );
    let expected = "\
error[missing-case]: this `switch` has no case for `Level.Middle` and `Level.High`
 --> main.jolt:8:11
  |
8 |   switch (level) {
  |           ^^^^^ this is a `Level`
  |
help: add a `case` for each, or a `default` for the rest
";
    assert_eq!(found, expected);
}

// projects #commands
#[test]
fn code_nested_too_deep_is_one_error_at_the_place() {
    let found = messages(&format!("function main() {{\n{}", "{\n".repeat(5000)));
    let expected = "\
error[nested-too-deep]: the code is nested too deep here
    --> main.jolt:5001:1
     |
5001 | {
     | ^ the compiler reads no deeper than this
     |
help: give a part of it a name of its own: a variable for a part of an expression, a function for a part of a block
";
    assert_eq!(found, expected);
}

// projects #commands
#[test]
fn a_chain_of_thousands_of_operators_is_built() {
    let chain = ["1"; 4000].join(" + ");
    let text = format!("function main() {{\n  console.log({chain});\n}}\n");
    let source = SourceFile::new("main.jolt".to_owned(), text).expect("a test is small");
    let program = Path::new(env!("CARGO_TARGET_TMPDIR")).join("a-long-chain");
    compile::build(&source, &program, false).expect("the program is correct");
    let ran = Command::new(&program).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "4000\n");
}

// projects #the-program-entry
#[test]
fn console_error_and_warn_write_to_the_error_output() {
    let text = "\
function main() {
  console.error(\"failed\", 1);
  console.log(\"shown\");
  console.warn(\"careful\", { code: 2 });
}
";
    let source = SourceFile::new("main.jolt".to_owned(), text.to_owned()).expect("a test is small");
    let program = Path::new(env!("CARGO_TARGET_TMPDIR")).join("console-error");
    compile::build(&source, &program, false).expect("the program is correct");
    let ran = Command::new(&program)
        .env_remove("JOLT_LOG")
        .output()
        .expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "shown\n");
    assert_eq!(
        String::from_utf8_lossy(&ran.stderr),
        "failed 1\n[warn] careful { code: 2 }\n"
    );
}

// types #union-types
#[test]
fn a_long_chain_of_checks_leaves_the_one_object_not_named() {
    let kinds: Vec<String> = (0..200)
        .map(|kind| format!("{{ kind: \"k{kind}\"; v{kind}: number }}"))
        .collect();
    let checks: Vec<String> = (0..199)
        .map(|kind| format!("shape.kind === \"k{kind}\""))
        .collect();
    let text = format!(
        "type Shape = {};\n\nfunction last(shape: Shape): number {{\n  if ({}) {{\n    \
         return 0;\n  }}\n  return shape.v199;\n}}\n\nfunction main() {{}}\n",
        kinds.join(" | "),
        checks.join(" || ")
    );
    assert_eq!(messages(&text), "");
}

// ownership #2
#[test]
fn a_use_after_a_move_shows_the_move_and_where_the_function_keeps_it() {
    let found = messages(
        "\
type User = { name: string };
type Cache = { latest: User };

function remember(cache: Cache, user: User): void {
  cache.latest = user;
}

function main() {
  const cache: Cache = { latest: { name: \"ada\" } };
  const user: User = { name: \"grace\" };
  remember(cache, user);
  console.log(user.name);
}
",
    );
    let expected = "\
error[used-after-move]: `user` is used after it moved into `remember`
  --> main.jolt:12:15
   |
 5 |   cache.latest = user;
   |                  ---- `remember` keeps it here
  ...
11 |   remember(cache, user);
   |                   ---- `user` moves here
12 |   console.log(user.name);
   |               ^^^^^^^^^ used after the move
   |
help: to keep `user`, move a copy of it
   |
11 |   remember(cache, user.clone());
";
    assert_eq!(found, expected);
}

// ownership #5
#[test]
fn a_field_changed_while_a_second_name_borrows_it_shows_the_borrow_and_its_use() {
    let found = messages(
        "\
type Home = { city: string };
type User = { name: string; home: Home };

function main() {
  const user: User = { name: \"ada\", home: { city: \"london\" } };
  const home = user.home;
  user.home = { city: \"oslo\" };
  console.log(home.city);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `user.home` is changed while `home` borrows it
 --> main.jolt:7:3
  |
6 |   const home = user.home;
  |                --------- `home` borrows `user.home` here
7 |   user.home = { city: \"oslo\" };
  |   ^^^^^^^^^ changed here
8 |   console.log(home.city);
  |               --------- `home` is used here
  |
help: to keep `home` apart from `user.home`, declare it with a copy
  |
6 |   const home = user.home.clone();
";
    assert_eq!(found, expected);
}

// ownership #2
#[test]
fn a_move_to_a_second_name_shows_where_the_name_is_kept() {
    let found = messages(
        "\
type Job = { id: number; title: string };
type Queue = { waiting: Job };

function main() {
  const queue: Queue = { waiting: { id: 1, title: \"first\" } };
  const inbox: Queue = { waiting: { id: 2, title: \"second\" } };
  const next = inbox.waiting;
  queue.waiting = next;
  console.log(inbox.waiting.id);
}
",
    );
    let expected = "\
error[used-after-move]: `inbox` is used after `inbox.waiting` moved into `next`
 --> main.jolt:9:15
  |
7 |   const next = inbox.waiting;
  |                ------------- this uses up `inbox`
8 |   queue.waiting = next;
  |                   ---- `next` moves here, so it owns the object
9 |   console.log(inbox.waiting.id);
  |               ^^^^^^^^^^^^^^^^ used after the move
  |
help: to keep `inbox`, move a copy of `inbox.waiting`
  |
7 |   const next = inbox.waiting.clone();
";
    assert_eq!(found, expected);
}

// ownership #5
#[test]
fn a_move_while_a_second_name_borrows_shows_the_borrow_and_its_use() {
    let found = messages(
        "\
type Point = { x: number; y: number };
type Pair = { first: Point };
type Box = { held: Pair };

function main() {
  const box: Box = { held: { first: { x: 0, y: 0 } } };
  const pair: Pair = { first: { x: 1, y: 2 } };
  const b = pair.first;
  box.held = pair;
  console.log(b.x);
}
",
    );
    let expected = "\
error[moved-while-borrowed]: `pair` is moved while `b` borrows `pair.first`
  --> main.jolt:9:14
   |
 8 |   const b = pair.first;
   |             ---------- `b` borrows `pair.first` here
 9 |   box.held = pair;
   |              ^^^^ moved here
10 |   console.log(b.x);
   |               --- `b` is used here
   |
help: to keep `b` apart from `pair.first`, declare it with a copy
   |
 8 |   const b = pair.first.clone();
";
    assert_eq!(found, expected);
}

// ownership #5
#[test]
fn two_names_for_one_object_in_a_call_are_named_as_one_object() {
    let found = messages(
        "\
type Account = { balance: number };
type Bank = { checking: Account };

function transfer(from: Account, to: Account, amount: number): void {
  from.balance -= amount;
  to.balance += amount;
}

function main() {
  const bank: Bank = { checking: { balance: 10 } };
  const b = bank.checking;
  transfer(bank.checking, b, 5);
}
",
    );
    let expected = "\
error[passed-twice]: `bank.checking` and `b` name one object, and `transfer` is passed both and changes both
  --> main.jolt:12:27
   |
 5 |   from.balance -= amount;
   |   ------------ `transfer` changes it here
  ...
12 |   transfer(bank.checking, b, 5);
   |            ------------- first passed here
   |                           ^ passed again here
";
    assert_eq!(found, expected);
}

// ownership #3
#[test]
fn a_borrowed_result_that_would_be_kept_shows_what_the_function_returns() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Cache = { latest: User };

function older(a: User, b: User): User {
  if (a.age > b.age) {
    return a;
  }
  return b;
}

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  const grace: User = { name: \"grace\", age: 45 };
  const cache: Cache = { latest: { name: \"nobody\", age: 0 } };
  cache.latest = older(ada, grace);
  cache.latest = older(ada, grace).clone();
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: what `older` returns is borrowed, and a borrowed object cannot be kept
  --> main.jolt:15:18
   |
 6 |     return a;
   |            - `older` returns a part of what it is passed
  ...
15 |   cache.latest = older(ada, grace);
   |                  ^^^^^^^^^^^^^^^^^ this would move it here
   |
help: keep a copy of it
   |
15 |   cache.latest = older(ada, grace).clone();
";
    assert_eq!(found, expected);
}

// ownership #3
#[test]
fn a_result_borrowed_on_one_path_and_owned_on_another_shows_both() {
    let found = messages(
        "\
type User = { name: string; age: number };

function orGuest(user: User, known: boolean): User {
  if (known) {
    return user;
  }
  return { name: \"guest\", age: 0 };
}

function main() {
  const user: User = { name: \"ada\", age: 36 };
  console.log(orGuest(user, true).name);
}
",
    );
    let expected = "\
error[mixed-result]: `orGuest` returns a borrow on one path and an object of its own on another
 --> main.jolt:7:10
  |
5 |     return user;
  |            ---- this stays where it is: `orGuest` was passed it
 ...
7 |   return { name: \"guest\", age: 0 };
  |          ^^^^^^^^^^^^^^^^^^^^^^^^^ the caller would own this
  |
help: to return an object of its own on every path, return a copy
  |
5 |     return user.clone();
";
    assert_eq!(found, expected);
}

// ownership #2
#[test]
fn a_kept_parameter_written_mut_is_told_to_be_own() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Cache = { latest: User? };

function adopt(cache: Cache, mut user: User): void {
  cache.latest = user;
}

function main() {
  const cache: Cache = { latest: null };
  adopt(cache, { name: \"ada\", age: 36 });
  console.log(cache);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: `user` is written `mut`, so `adopt` borrows it, and a borrowed object cannot be kept
 --> main.jolt:5:18
  |
4 | function adopt(cache: Cache, mut user: User): void {
  |                              --- `user` is written `mut` here
5 |   cache.latest = user;
  |                  ^^^^ kept here
  |
help: to take the object over, write `own`
  |
4 | function adopt(cache: Cache, own user: User): void {
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_closure_called_after_a_move_shows_where_it_uses_the_object() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User? };

function main() {
  const user: User = { name: \"ada\", age: 36 };
  const team: Team = { lead: null };
  const greet = () => console.log(user.name);
  team.lead = user;
  greet();
}
",
    );
    let expected = "\
error[used-after-move]: `user` is used after it moved into `team.lead`
 --> main.jolt:9:3
  |
7 |   const greet = () => console.log(user.name);
  |                                   ---- `greet` uses `user` here
8 |   team.lead = user;
  |               ---- `user` moves here
9 |   greet();
  |   ^^^^^ called after the move
  |
help: to keep `user`, move a copy of it
  |
8 |   team.lead = user.clone();
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_callback_that_changes_a_borrowed_object_names_the_function() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User };

function each(a: User, b: User, visit: (user: User) => void) {
  visit(a);
  visit(b);
}

function main() {
  const team: Team = { lead: { name: \"ada\", age: 36 } };
  const bob: User = { name: \"bob\", age: 41 };
  const same = team.lead;
  each(team.lead, bob, (user) => {
    user.age += 1;
  });
  console.log(same.age);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `team.lead` is passed to `each` with a function that changes what it is passed, while `same` borrows it
  --> main.jolt:13:8
   |
12 |   const same = team.lead;
   |                --------- `same` borrows `team.lead` here
13 |   each(team.lead, bob, (user) => {
   |        ^^^^^^^^^ passed here
  ...
16 |   console.log(same.age);
   |               -------- `same` is used here
   |
help: to keep `same` apart from `team.lead`, declare it with a copy
   |
12 |   const same = team.lead.clone();
";
    assert_eq!(found, expected);
}

// concurrency #A
#[test]
fn an_object_moved_into_a_task_shows_the_call_with_no_await() {
    let found = messages(
        "\
type User = { name: string; age: number };

async function save(user: User): Promise<void> {
  console.log(user.name);
}

async function main() {
  const user: User = { name: \"Ann\", age: 3 };
  const saving = save(user);
  console.log(user.name);
  await saving;
}
",
    );
    let expected = "\
error[used-after-move]: `user` is used after it moved into the task that `save` starts
  --> main.jolt:10:15
   |
 9 |   const saving = save(user);
   |                  ---- no `await` stands before this call, so its task keeps what it is passed
   |                       ---- `user` moves here
10 |   console.log(user.name);
   |               ^^^^^^^^^ used after the move
   |
help: to keep `user`, move a copy of it
   |
 9 |   const saving = save(user.clone());
";
    assert_eq!(found, expected);
}

// concurrency #tasks-cannot-outlive-their-owner
#[test]
fn a_promise_that_is_never_awaited_shows_where_it_is_named() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

async function main() {
  const waiting = double(2);
  console.log(\"done\");
}
",
    );
    let expected = "\
error[unused-promise]: `waiting` is never awaited or kept, so its task would be cancelled
 --> main.jolt:6:9
  |
6 |   const waiting = double(2);
  |         ^^^^^^^ `waiting` holds a promise from here
  |
help: `await` it, return it or store it, on every way through the code
";
    assert_eq!(found, expected);
}

// ownership #1
#[test]
fn a_const_of_a_wider_type_owns_its_object() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Order = { customer: User };

function main() {
  const order: Order = { customer: { name: \"Ann\", age: 3 } };
  const maybe: User? = order.customer;
  console.log(order.customer.name);
  console.log(maybe === null);
}
",
    );
    let expected = "\
error[used-after-move]: `order` is used after `order.customer` moved into `maybe`
 --> main.jolt:7:15
  |
6 |   const maybe: User? = order.customer;
  |                        -------------- `order` moves here: `maybe` has a wider type, so it owns the object
7 |   console.log(order.customer.name);
  |               ^^^^^^^^^^^^^^^^^^^ used after the move
  |
help: to keep `order`, move a copy of `order.customer`
  |
6 |   const maybe: User? = order.customer.clone();
";
    assert_eq!(found, expected);
}

// ownership #1
#[test]
fn a_const_from_a_whole_variable_moves_its_object() {
    let found = messages(
        "\
function main() {
  const a = [1, 2, 3];
  const b = a;
  console.log(b[0]);
  console.log(a[0]);
}
",
    );
    let expected = "\
error[used-after-move]: `a` is used after it moved into `b`
 --> main.jolt:5:15
  |
3 |   const b = a;
  |             - `a` moves here
 ...
5 |   console.log(a[0]);
  |               ^^^^ used after the move
  |
help: to keep `a`, move a copy of it
  |
3 |   const b = a.clone();
";
    assert_eq!(found, expected);
}

// errors #try-pass-the-error-up
#[test]
fn try_passes_up_an_error_that_fits() {
    let found = messages(
        "\
function parse(text: string): Result<number, string> {
  if (text === \"\") {
    return Err(\"empty\");
  }
  return Ok(text === \"one\" ? 1 : 2);
}

function twice(text: string): Result<number, number> {
  const n = try parse(text);
  return Ok(n * 2);
}

function main() {
  console.log(twice(\"one\") catch 0);
}
",
    );
    let expected = "\
error[type-mismatch]: this call fails with a `string`, and `twice` returns an error that is a `number`
 --> main.jolt:9:17
  |
8 | function twice(text: string): Result<number, number> {
  |                               ---------------------- the error of `twice` is a `number`
9 |   const n = try parse(text);
  |                 ^^^^^^^^^^^ `try` would return a `string` from `twice`
  |
help: add `string` to the error type of `twice`, or deal with the error here with `catch`
";
    assert_eq!(found, expected);
}

// errors #a-result-cannot-be-ignored
#[test]
fn a_result_is_not_dropped() {
    let found = messages(
        "\
function parse(text: string): Result<number, string> {
  if (text === \"\") {
    return Err(\"empty\");
  }
  return Ok(text === \"one\" ? 1 : 2);
}

function main() {
  parse(\"one\");
}
",
    );
    let expected = "\
error[unused-result]: this can fail, and nothing looks at whether it did
 --> main.jolt:9:3
  |
9 |   parse(\"one\");
  |   ^^^^^^^^^^^^ the `Result` is dropped here
  |
help: pass the error on with `try` in front, or deal with it with `catch` after, as in `catch {}`
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_cleanup_that_gives_a_field_away_names_where() {
    let found = messages(
        "\
type Log = { lines: string };

class Keeper {
  log: Log = { lines: \"\" };

  keep(log: Log): void {
    this.log = log;
  }
}

class Session {
  log: Log = { lines: \"started\" };

  constructor(private keeper: Keeper) {}

  [Symbol.dispose](): void {
    this.keeper.keep(this.log);
  }
}

function main() {
  const session = new Session(new Keeper());
  console.log(session.log);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: the cleanup of `Session` gives away what it cleans up, and a cleanup leaves its object whole
  --> main.jolt:17:22
   |
17 |     this.keeper.keep(this.log);
   |                      ^^^^^^^^ the cleanup of `Session` passes it on here, to a function that keeps it
   |
help: the fields are cleaned up once the cleanup returns; to keep what one holds, move a copy of it, with `clone`
";
    assert_eq!(found, expected);
}

// objects #interfaces-with-methods
#[test]
fn a_class_passed_for_an_interface_says_what_it_lacks() {
    let found = messages(
        "\
interface Shape {
  name: string;
  area(): number;
}

class Circle {
  name = \"circle\";

  constructor(public radius: number) {}

  area(): number {
    return 3 * this.radius * this.radius;
  }
}

class Square {
  name = \"square\";

  constructor(public side: number) {}

  area(): number {
    return this.side * this.side;
  }
}

class Dot {
  name = \"dot\";
}

function describe(shape: Shape): string {
  return shape.name + \" of area \" + shape.area();
}

function main() {
  console.log(describe(new Dot()));
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `Shape`, found a `Dot`
  --> main.jolt:35:24
   |
30 | function describe(shape: Shape): string {
   |                          ----- `describe` takes a `Shape` here
  ...
35 |   console.log(describe(new Dot()));
   |                        ^^^^^^^^^ this is a `Dot`
   |
help: `Dot` has no method `area`
";
    assert_eq!(found, expected);
}

// objects #generics
#[test]
fn a_type_that_lacks_what_a_type_parameter_extends_says_what() {
    let found = messages(
        "\
interface Shape {
  name: string;
  area(): number;
}

class Circle {
  name = \"circle\";

  constructor(public radius: number) {}

  area(): number {
    return 3 * this.radius * this.radius;
  }
}

class Dot {
  name = \"dot\";
}

function describe<T extends Shape>(shape: T): string {
  return shape.name + \" of area \" + shape.area();
}

function main() {
  console.log(describe(new Dot()));
}
",
    );
    let expected = "\
error[type-mismatch]: `T` of `describe` extends `Shape`, and this call uses it with a `Dot`
  --> main.jolt:25:15
   |
25 |   console.log(describe(new Dot()));
   |               ^^^^^^^^ `T` is `Dot` in this call
   |
help: `Dot` has no method `area`
";
    assert_eq!(found, expected);
}

// projects #modules
#[test]
fn a_constant_that_does_not_fit_its_type_is_reported_while_compiling() {
    let found = messages(
        "\
const BIG: u8 = 200 + 100;

function main() {
  console.log(BIG);
}
",
    );
    let expected = "\
error[constant-fails]: the value of `BIG` cannot be worked out: 300 does not fit a `u8`
 --> main.jolt:1:17
  |
1 | const BIG: u8 = 200 + 100;
  |       --- worked out for `BIG`
  |                 ^^^^^^^^^ the program would stop here
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn an_array_does_not_grow_while_a_view_of_it_is_in_use() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  const tail = numbers.slice(1);
  numbers.push(4);
  console.log(tail.length);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `numbers[…]` is changed while `tail` borrows `numbers`
 --> main.jolt:4:3
  |
3 |   const tail = numbers.slice(1);
  |                ---------------- `tail` borrows `numbers` here
4 |   numbers.push(4);
  |   ^^^^^^^^^^^^ changed here
5 |   console.log(tail.length);
  |               ----------- `tail` is used here
  |
help: to keep `tail` apart from `numbers`, declare it with a copy
  |
3 |   const tail = numbers.slice(1).clone();
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn an_array_is_not_read_while_a_mut_view_of_it_is_in_use() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  const tail = mut numbers.slice(1);
  console.log(numbers[0]);
  tail[0] = 9;
}
",
    );
    let expected = "\
error[used-while-borrowed]: `numbers[…]` is used while `tail` borrows `numbers` to change it
 --> main.jolt:4:15
  |
3 |   const tail = mut numbers.slice(1);
  |                -------------------- `tail` borrows `numbers` here
4 |   console.log(numbers[0]);
  |               ^^^^^^^^^^ used here
5 |   tail[0] = 9;
  |   ------- `tail` is used here
  |
help: to reach it while `tail` is in use, go through `tail`
  |
4 |   console.log(tail[…]);
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_key_is_not_changed_through_the_name_a_loop_gives_it() {
    let found = messages(
        "\
type Point = { x: number; y: number };

function main() {
  const names = new Map<Point, string>();
  names.set({ x: 1, y: 2 }, \"home\");
  for (const [point, name] of names) {
    point.x = 9;
    console.log(name);
  }
}
",
    );
    let expected = "\
error[key-changed]: a key is changed while its `Map` or `Set` holds it
 --> main.jolt:7:5
  |
7 |     point.x = 9;
  |     ^^^^^^^ this changes the key where the collection keeps it
  |
help: a collection finds a key by what it holds, so a key that changes is lost in it: take the key out with `delete`, and put the changed one in
";
    assert_eq!(found, expected);
}

// concurrency #B
#[test]
fn an_object_changed_by_one_of_two_tasks() {
    let found = messages(
        "\
import { sleep } from \"std/time\";

type User = { name: string; tags: string[] };

async function tag(user: User, tag: string): Promise<number> {
  await sleep(1);
  user.tags.push(tag);
  return user.tags.length;
}

async function main() {
  const ann: User = { name: \"ann\", tags: [] };
  console.log(await Promise.all([tag(ann, \"a\"), tag(ann, \"b\")]));
}
",
    );
    let expected = "\
error[changed-by-tasks]: `ann` is changed by a task while another task that runs at the same time uses it
  --> main.jolt:13:38
   |
 7 |   user.tags.push(tag);
   |   -------------- `tag` changes it here
  ...
13 |   console.log(await Promise.all([tag(ann, \"a\"), tag(ann, \"b\")]));
   |                                      ^^^ the task of `tag` changes `ann`
   |                                                     --- the task of `tag` uses it at the same time
   |
help: tasks that are waited for together may read the same thing, and none of them may change or keep it: wait for the task that changes `ann` on its own, with an `await` of its own
";
    assert_eq!(found, expected);
}

// concurrency #two-ways-for-tasks-to-exchange-data
#[test]
fn a_value_used_after_it_was_sent() {
    let found = messages(
        "\
type Job = { name: string; tags: string[] };

async function main() {
  const jobs = new Channel<Job>(2);
  const job: Job = { name: \"a\", tags: [] };
  await jobs.send(job);
  console.log(job.name);
}
",
    );
    let expected = "\
error[used-after-move]: `job` is used after it moved into the channel `jobs`
 --> main.jolt:7:15
  |
6 |   await jobs.send(job);
  |                   --- `job` moves here
7 |   console.log(job.name);
  |               ^^^^^^^^ used after the move
  |
help: to keep `job`, move a copy of it
  |
6 |   await jobs.send(job.clone());
";
    assert_eq!(found, expected);
}

// concurrency #two-ways-for-tasks-to-exchange-data
#[test]
fn a_shared_object_changed_through_read() {
    let found = messages(
        "\
type Config = { name: string; tags: string[] };

function main() {
  const cfg = new Shared({ name: \"c\", tags: [\"t\"] });
  cfg.read((c) => {
    c.tags.push(\"x\");
  });
}
",
    );
    let expected = "\
error[not-assignable]: a shared object that is reached with `read` cannot be changed
 --> main.jolt:6:5
  |
6 |     c.tags.push(\"x\");
  |     ^^^^^^^^^^^ this changes the object
  |
help: `update` reaches the object to change it
";
    assert_eq!(found, expected);
}
