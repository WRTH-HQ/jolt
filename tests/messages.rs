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

// types #numbers
#[test]
fn a_value_that_has_to_be_an_integer_is_called_one() {
    let found = messages(
        "\
function main() {
  const half = 7.div(2);
  const done: boolean = half;
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `boolean`, found an integer
 --> main.jolt:3:25
  |
3 |   const done: boolean = half;
  |               ------- `done` is declared as a `boolean`
  |                         ^^^^ this is an integer
";
    assert_eq!(found, expected);
}

// objects #objects
#[test]
fn an_object_type_is_named_by_its_declaration_or_by_its_fields() {
    let found = messages(
        "\
type Point = { x: number; y: number };

function main() {
  const p: Point = { x: 1, y: 2 };
  const small: { x: number } = p;
  const q: Point = { x: 1 };
}
",
    );
    let expected = "\
error[type-mismatch]: expected an object `{ x: number }`, found a `Point`
 --> main.jolt:5:32
  |
5 |   const small: { x: number } = p;
  |                ------------- `small` is declared as an object `{ x: number }`
  |                                ^ this is a `Point`

error[missing-field]: a `Point` has `y`, and this object does not give it
 --> main.jolt:6:20
  |
6 |   const q: Point = { x: 1 };
  |                    ^^^^^^^^ `y` missing
";
    assert_eq!(found, expected);
}

// types #optional
#[test]
fn a_value_that_may_be_null_is_shown_with_the_ways_to_use_it() {
    let found = messages(
        "\
type User = { name: string };

function find(id: i32): User? {
  return null;
}

function main() {
  const user = find(1);
  console.log(user.name);
  const count: number? = null;
  const total: number = count;
}
",
    );
    let expected = "\
error[may-be-null]: `user` may be `null`, and `null` has no field `name`
 --> main.jolt:9:15
  |
9 |   console.log(user.name);
  |               ^^^^ this is a `User?`
  |
help: check it first, as in `if (user !== null)`, or read the field with `?.`

error[type-mismatch]: expected a `number`, found a `number?`
  --> main.jolt:11:25
   |
11 |   const total: number = count;
   |                ------ `total` is declared as a `number`
   |                         ^^^^^ this is a `number?`
   |
help: check it against `null` first, or give a value to use in its place with `??`
";
    assert_eq!(found, expected);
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

// types #optional
#[test]
fn a_value_given_by_a_null_tool_is_shown_with_what_to_assign_to() {
    let found = messages(
        "\
function main() {
  let count: i32? = 1;
  count! = 2;
}
",
    );
    let expected = "\
error[not-assignable]: the value that `!` gives cannot be assigned
 --> main.jolt:3:3
  |
3 |   count! = 2;
  |   ^^^^^^ only a variable or a field can be given a new value
  |
help: remove the `!`: the variable or the field itself is given the value
";
    assert_eq!(found, expected);
}

// types #union-types
#[test]
fn a_field_assigned_before_a_check_is_called_assigned() {
    let found = messages(
        "\
type Loaded = { ok: true; text: string } | { ok: false; reason: string };

function clear(loaded: Loaded) {
  loaded.reason = \"\";
}

function main() {}
",
    );
    let expected = "\
error[unknown-member]: `reason` is assigned in a `Loaded` before a check shows which object it is
 --> main.jolt:4:10
  |
4 |   loaded.reason = \"\";
  |   ------ this is a `Loaded`
  |          ^^^^^^ only `ok` is a field of every one of them
  |
help: check `loaded.ok` first, with `switch (loaded.ok)` or `if (loaded.ok === ...)`
";
    assert_eq!(found, expected);
}

// types #union-types
#[test]
fn a_field_read_beside_other_types_asks_for_typeof() {
    let found = messages(
        "\
type Named = { name: string };

function name(v: Named | string): string {
  return v.name;
}

function main() {}
",
    );
    let expected = "\
error[unknown-member]: `name` is read from a `Named | string` before a check shows that it is an object
 --> main.jolt:4:12
  |
4 |   return v.name;
  |          - this is a `Named | string`
  |            ^^^^ only an object has fields
  |
help: `typeof` tells which type it holds, as in `if (typeof v === \"object\")`
";
    assert_eq!(found, expected);
}

// basics #functions
#[test]
fn a_default_that_is_no_literal_asks_for_the_type() {
    let found = messages(
        "\
function one(): number {
  return 1;
}

function show(count = one()): number {
  return count;
}

function main() {}
",
    );
    let expected = "\
error[parameter-needs-type]: a parameter needs a type
 --> main.jolt:5:15
  |
5 | function show(count = one()): number {
  |               ^^^^^ no type is written for this parameter
  |                       ----- only a number, a string, `true` or `false` gives its type
  |
help: write the type after the name, as in `count: number = 3`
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

// types #optional
#[test]
fn a_set_of_strings_or_null_is_written_with_null_as_one_more() {
    let found = messages(
        "\
function main() {
  const side: (\"left\" | \"right\")? = null;
  const text: string = side;
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `string`, found a `\"left\" | \"right\" | null`
 --> main.jolt:3:24
  |
3 |   const text: string = side;
  |               ------ `text` is declared as a `string`
  |                        ^^^^ this is a `\"left\" | \"right\" | null`
  |
help: check it against `null` first, or give a value to use in its place with `??`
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
fn a_format_joined_from_two_texts_is_shown_across_both() {
    let found = messages(
        "\
function main() {
  console.log(\"items: %\" + \"d\", 3);
}
",
    );
    let expected = "\
error[format-in-log]: `console.log` writes `%d` as it is, and no argument takes its place
 --> main.jolt:2:15
  |
2 |   console.log(\"items: %\" + \"d\", 3);
  |               ^^^^^^^^^^^^^^^^ joined, this text holds it
  |
help: put the value in the text with `${}`, between backticks: `${count} items`
";
    assert_eq!(found, expected);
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

// ownership #2
#[test]
fn a_picked_object_that_moved_is_used_where_it_may_have_moved() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User };

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  const grace: User = { name: \"grace\", age: 45 };
  const team: Team = { lead: { name: \"nobody\", age: 0 } };
  team.lead = ada.age > grace.age ? ada : grace;
  console.log(ada.name);
}
",
    );
    let expected = "\
error[used-after-move]: `ada` is used where it may have moved into `team.lead`
 --> main.jolt:9:15
  |
8 |   team.lead = ada.age > grace.age ? ada : grace;
  |                                     --- `ada` moves here, on one way to the use
9 |   console.log(ada.name);
  |               ^^^^^^^^ used here
  |
help: to keep `ada`, move a copy of it
  |
8 |   team.lead = ada.age > grace.age ? ada.clone() : grace;
";
    assert_eq!(found, expected);
}

// types #enums
#[test]
fn a_member_counted_past_the_largest_of_its_type_says_what_it_is() {
    let found = messages(
        "\
enum Level: u8 {
  Top = 255,
  Over,
}

function main() {}
",
    );
    let expected = "\
error[literal-out-of-range]: `Over` is 256, which does not fit in a `u8`
 --> main.jolt:3:3
  |
3 |   Over,
  |   ^^^^ a `u8` holds 0 to 255
  |
help: a member with no value is one more than the member before it
";
    assert_eq!(found, expected);
}

// types #enums
#[test]
fn a_type_that_is_no_integer_for_an_enum_says_to_leave_it_out() {
    let found = messages(
        "\
enum Level: number {
  Low,
}

function main() {}
",
    );
    let expected = "\
error[type-mismatch]: the type written for an `enum` is an integer type
 --> main.jolt:1:13
  |
1 | enum Level: number {
  |             ^^^^^^ this is a `number`
  |
help: an `enum` with no type written is stored as a `number`: leave `: number` out
";
    assert_eq!(found, expected);
}

// types #enums
#[test]
fn an_enum_compared_with_a_number_names_the_member() {
    let found = messages(
        "\
enum Level {
  Low,
  High,
}

function main() {
  const level = Level.Low;
  console.log(level === 1);
}
",
    );
    let expected = "\
error[type-mismatch]: `===` compares two values of one type, and these are a `Level` and a `number`
 --> main.jolt:8:25
  |
8 |   console.log(level === 1);
  |               ----- this is a `Level`
  |                         ^ this is a `number`
  |
help: compare it with `Level.High`
";
    assert_eq!(found, expected);
}

// basics #functions
#[test]
fn a_call_with_too_few_arguments_counts_only_the_needed_ones() {
    let found = messages(
        "\
function area(width: number, height = 1, unit: string = \"m\"): number {
  return width * height;
}

function main() {
  area();
}
",
    );
    let expected = "\
error[wrong-argument-count]: `area` takes 1 to 3 arguments, and 0 are given
 --> main.jolt:6:8
  |
1 | function area(width: number, height = 1, unit: string = \"m\"): number {
  |          ---- `area` is declared with 3 parameters, and the last 2 may be left out
 ...
6 |   area();
  |        ^ 1 argument is missing
";
    assert_eq!(found, expected);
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

// ownership #2
#[test]
fn a_part_moved_in_a_loop_says_the_loop_comes_round() {
    let found = messages(
        "\
type User = { name: string };
type Order = { id: number; customer: User };
type Cache = { latest: User };

function main() {
  const cache: Cache = { latest: { name: \"ada\" } };
  const order: Order = { id: 7, customer: { name: \"grace\" } };
  while (order.id < 9) {
    cache.latest = order.customer;
  }
}
",
    );
    let expected = "\
error[used-after-move]: `order` is used where `order.customer` may have moved into `cache.latest`
 --> main.jolt:8:10
  |
8 |   while (order.id < 9) {
  |          ^^^^^^^^ used here
9 |     cache.latest = order.customer;
  |                    -------------- this uses up `order`, and the loop comes round to the use
  |
help: to keep `order`, move a copy of `order.customer`
  |
9 |     cache.latest = order.customer.clone();
";
    assert_eq!(found, expected);
}

// ownership #5
#[test]
fn a_part_passed_with_its_object_names_what_the_function_changes() {
    let found = messages(
        "\
type Account = { balance: number };
type Bank = { savings: Account; audits: number };

function audit(bank: Bank, account: Account): void {
  bank.audits += account.balance;
}

function main() {
  const bank: Bank = { savings: { balance: 20 }, audits: 0 };
  audit(bank, bank.savings);
}
",
    );
    let expected = "\
error[passed-twice]: `bank.savings` is inside `bank`, and `audit` is passed both and changes `bank`
  --> main.jolt:10:15
   |
 5 |   bank.audits += account.balance;
   |   ----------- `audit` changes it here
  ...
10 |   audit(bank, bank.savings);
   |         ---- first passed here
   |               ^^^^^^^^^^^^ passed again here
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

// ownership #5
#[test]
fn a_use_while_a_second_name_changes_the_object_offers_to_go_through_the_name() {
    let found = messages(
        "\
type Config = { retries: number };
type App = { name: string; config: Config };

function main() {
  const app: App = { name: \"api\", config: { retries: 1 } };
  const cfg = app.config;
  cfg.retries += 1;
  console.log(app.config.retries);
  cfg.retries += 1;
}
",
    );
    let expected = "\
error[used-while-borrowed]: `app.config.retries` is used while `cfg` borrows `app.config` to change it
 --> main.jolt:8:15
  |
6 |   const cfg = app.config;
  |               ---------- `cfg` borrows `app.config` here
 ...
8 |   console.log(app.config.retries);
  |               ^^^^^^^^^^^^^^^^^^ used here
9 |   cfg.retries += 1;
  |   ----------- `cfg` is used here
  |
help: to reach it while `cfg` is in use, go through `cfg`
  |
8 |   console.log(cfg.retries);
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

// ownership #2
#[test]
fn a_move_by_a_later_argument_is_shown_as_before_the_use() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User };

function show(user: User, team: Team): void {
  console.log(user.name, team.lead.age);
}

function main() {
  const user: User = { name: \"ada\", age: 36 };
  show(user, { lead: user });
}
",
    );
    let expected = "\
error[used-after-move]: `user` is used after it moved into a new object
  --> main.jolt:10:8
   |
10 |   show(user, { lead: user });
   |        ^^^^ used after the move
   |                      ---- `user` moves here, before the use
   |
help: to keep `user`, move a copy of it
   |
10 |   show(user, { lead: user.clone() });
";
    assert_eq!(found, expected);
}

// ownership #2
#[test]
fn a_copy_of_a_moved_assignment_is_a_copy_of_what_the_name_holds() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Cache = { latest: User? };

function keep(cache: Cache, user: User): void {
  cache.latest = user;
}

function main() {
  const cache: Cache = { latest: null };
  let user: User = { name: \"ada\", age: 36 };
  keep(cache, user = { name: \"grace\", age: 45 });
  console.log(user.age);
}
",
    );
    let expected = "\
error[used-after-move]: `user` is used after it moved into `keep`
  --> main.jolt:12:15
   |
 5 |   cache.latest = user;
   |                  ---- `keep` keeps it here
  ...
11 |   keep(cache, user = { name: \"grace\", age: 45 });
   |               --------------------------------- `user` moves here
12 |   console.log(user.age);
   |               ^^^^^^^^ used after the move
   |
help: to keep `user`, move a copy of it
   |
11 |   keep(cache, (user = { name: \"grace\", age: 45 }).clone());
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
fn a_name_for_a_borrowed_result_that_would_be_kept_shows_what_it_borrows_from() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Cache = { best: User };
type Team = { lead: User };

function best(cache: Cache): User {
  return cache.best;
}

function lead(team: Team, user: User): void {
  team.lead = user;
}

function main() {
  const cache: Cache = { best: { name: \"ada\", age: 36 } };
  const team: Team = { lead: { name: \"grace\", age: 45 } };
  const user = best(cache);
  lead(team, user);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: `user` is borrowed from `cache`, and a borrowed object cannot be kept
  --> main.jolt:17:14
   |
10 |   team.lead = user;
   |               ---- `lead` keeps it here
  ...
16 |   const user = best(cache);
   |                ----------- `user` borrows from `cache` here
17 |   lead(team, user);
   |              ^^^^ this would move it into `lead`
   |
help: keep a copy of it
   |
17 |   lead(team, user.clone());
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

// ownership #5
#[test]
fn a_change_before_a_result_with_no_name_is_used_writes_the_result_as_its_call() {
    let found = messages(
        "\
type Home = { city: string };
type User = { name: string; home: Home };

function homeOf(user: User): Home {
  return user.home;
}

function rehome(user: User): number {
  user.home = { city: \"paris\" };
  return 1;
}

function show(home: Home, count: number): void {
  console.log(`${home.city} ${count}`);
}

function main() {
  const user: User = { name: \"ada\", home: { city: \"london\" } };
  show(homeOf(user), rehome(user));
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `user` is passed to `rehome`, which changes it, while `homeOf(…)` borrows from `user`
  --> main.jolt:19:29
   |
19 |   show(homeOf(user), rehome(user));
   |        ------------ `homeOf(…)` borrows from `user` here
   |                             ^^^^ passed here
   |
help: to keep `homeOf(…)` apart from `user`, use a copy of it
   |
19 |   show(homeOf(user).clone(), rehome(user));
";
    assert_eq!(found, expected);
}

// ownership #3
#[test]
fn a_result_with_no_name_passed_to_a_function_that_keeps_it_shows_where() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User };

function same(user: User): User {
  return user;
}

function lead(team: Team, user: User): void {
  team.lead = user;
}

function main() {
  const user: User = { name: \"ada\", age: 36 };
  const team: Team = { lead: { name: \"nobody\", age: 0 } };
  lead(team, same(user));
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: `same(…)` is borrowed from `user`, and a borrowed object cannot be kept
  --> main.jolt:15:14
   |
 9 |   team.lead = user;
   |               ---- `lead` keeps it here
  ...
15 |   lead(team, same(user));
   |              ^^^^^^^^^^ this would move it into `lead`
   |
help: keep a copy of it
   |
15 |   lead(team, same(user).clone());
";
    assert_eq!(found, expected);
}

// ownership #5
#[test]
fn a_call_that_changes_a_source_shows_the_use_of_the_result_after_it() {
    let found = messages(
        "\
type Home = { city: string; n: number };
type User = { name: string; home: Home };

function homeOf(user: User): Home {
  return user.home;
}

function move(user: User, n: number): void {
  user.home = { city: \"paris\", n: n + 1 };
}

function main() {
  const user: User = { name: \"ada\", home: { city: \"london\", n: 1 } };
  const home = homeOf(user);
  move(user, home.n);
  console.log(home.city);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `user` is passed to `move`, which changes it, while `home` borrows from `user`
  --> main.jolt:15:8
   |
14 |   const home = homeOf(user);
   |                ------------ `home` borrows from `user` here
15 |   move(user, home.n);
   |        ^^^^ passed here
16 |   console.log(home.city);
   |               --------- `home` is used here
   |
help: to keep `home` apart from `user`, declare it with a copy
   |
14 |   const home = homeOf(user).clone();
";
    assert_eq!(found, expected);
}

// ownership #3
#[test]
fn a_result_that_borrows_from_a_local_too_is_not_returned() {
    let found = messages(
        "\
type User = { name: string; age: number };

function either(a: User, b: User, first: boolean): User {
  if (first) {
    return a;
  }
  return b;
}

function pick(user: User, first: boolean): User {
  const guest: User = { name: \"guest of \" + user.name, age: 0 };
  const picked = either(user, guest, first);
  return picked;
}

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  console.log(pick(ada, false).name);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: `picked` is borrowed from `user` and `guest`, and a borrowed object cannot be kept
  --> main.jolt:13:10
   |
12 |   const picked = either(user, guest, first);
   |                  -------------------------- `picked` borrows from `user` and `guest` here
13 |   return picked;
   |          ^^^^^^ this would move it to the caller
   |
help: keep a copy of it
   |
13 |   return picked.clone();
";
    assert_eq!(found, expected);
}

// ownership #3
#[test]
fn a_second_name_that_keeps_a_borrowed_result_shows_where() {
    let found = messages(
        "\
type Home = { city: string };
type User = { name: string; home: Home };
type Sink = { home: Home };

function homeOf(user: User): Home {
  return user.home;
}

function main() {
  const user: User = { name: \"ada\", home: { city: \"london\" } };
  const sink: Sink = { home: { city: \"none\" } };
  const home = homeOf(user);
  const again = home;
  sink.home = again;
  console.log(user, sink);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: `home` is borrowed from `user`, and a borrowed object cannot be kept
  --> main.jolt:13:17
   |
12 |   const home = homeOf(user);
   |                ------------ `home` borrows from `user` here
13 |   const again = home;
   |                 ^^^^ this would move it into `again`
   |
help: keep a copy of it
   |
13 |   const again = home.clone();
";
    assert_eq!(found, expected);
}

// ownership #3
#[test]
fn a_wrong_argument_of_a_borrowing_call_is_reported_once() {
    let found = messages(
        "\
type Home = { city: string };
type User = { name: string; home: Home };

function homeOf(user: User): Home {
  return user.home;
}

function main() {
  console.log(homeOf(nobody).city);
}
",
    );
    let expected = "\
error[unknown-name]: `nobody` is not declared
 --> main.jolt:9:22
  |
9 |   console.log(homeOf(nobody).city);
  |                      ^^^^^^ no variable, function or import has this name here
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

// ownership #2
#[test]
fn a_use_after_a_call_for_an_own_parameter_shows_the_word() {
    let found = messages(
        "\
type User = { name: string; age: number };

function show(own user: User): void {
  console.log(user.name);
}

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  show(ada);
  console.log(ada.name);
}
",
    );
    let expected = "\
error[used-after-move]: `ada` is used after it moved into `show`
  --> main.jolt:10:15
   |
 3 | function show(own user: User): void {
   |               --- `show` says here that it keeps it
  ...
 9 |   show(ada);
   |        --- `ada` moves here
10 |   console.log(ada.name);
   |               ^^^^^^^^ used after the move
   |
help: to keep `ada`, move a copy of it
   |
 9 |   show(ada.clone());
";
    assert_eq!(found, expected);
}

// ownership #3
#[test]
fn a_ref_result_that_is_an_object_of_its_own_shows_the_word() {
    let found = messages(
        "\
type User = { name: string; age: number };

function copyOf(user: User): ref User {
  return { name: user.name, age: user.age };
}

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  console.log(copyOf(ada).name);
}
",
    );
    let expected = "\
error[mixed-result]: `copyOf` is written to return a borrow, and returns an object of its own
 --> main.jolt:4:10
  |
3 | function copyOf(user: User): ref User {
  |                                  ---- `ref` before this says the result is borrowed
4 |   return { name: user.name, age: user.age };
  |          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ the caller would own this
  |
help: a borrow is a parameter or a part of one; for an object of its own, leave `ref` out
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
fn a_second_call_of_a_closure_that_keeps_is_fixed_in_the_closure() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User? };

function main() {
  const user: User = { name: \"ada\", age: 36 };
  const team: Team = { lead: null };
  const hire = () => {
    team.lead = user;
  };
  hire();
  hire();
}
",
    );
    let expected = "\
error[used-after-move]: `user` is used after it moved into `hire`
  --> main.jolt:11:3
   |
 8 |     team.lead = user;
   |                 ---- `hire` keeps it here
  ...
10 |   hire();
   |   ---- `user` moves here
11 |   hire();
   |   ^^^^ called after the move
   |
help: to keep `user`, have `hire` keep a copy of it
   |
 8 |     team.lead = user.clone();
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_closure_that_changes_a_borrowed_object_shows_where() {
    let found = messages(
        "\
type Tag = { label: string };
type User = { name: string; tag: Tag };

function main() {
  const user: User = { name: \"ada\", tag: { label: \"new\" } };
  const retag = (label: string) => {
    user.tag = { label: label };
  };
  const tag = user.tag;
  retag(\"old\");
  console.log(tag.label);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `user` is changed by `retag` while `tag` borrows `user.tag`
  --> main.jolt:10:3
   |
 7 |     user.tag = { label: label };
   |     -------- `retag` changes it here
  ...
 9 |   const tag = user.tag;
   |               -------- `tag` borrows `user.tag` here
10 |   retag(\"old\");
   |   ^^^^^ called here
11 |   console.log(tag.label);
   |               --------- `tag` is used here
   |
help: to keep `tag` apart from `user.tag`, declare it with a copy
   |
 9 |   const tag = user.tag.clone();
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_closure_passed_an_object_it_uses_shows_both_uses() {
    let found = messages(
        "\
type User = { name: string; age: number };

function main() {
  const user: User = { name: \"ada\", age: 36 };
  const older = (than: User) => {
    than.age = user.age + 1;
  };
  older(user);
}
",
    );
    let expected = "\
error[passed-twice]: `user` is passed to `older`, which uses `user` itself, and `older` changes it
 --> main.jolt:8:3
  |
6 |     than.age = user.age + 1;
  |     -------- `older` changes it here
  |                ---- `older` uses `user` here
 ...
8 |   older(user);
  |   ^^^^^ called here
  |         ---- passed here
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_closure_that_uses_two_names_shows_both_uses() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User };

function main() {
  const team: Team = { lead: { name: \"ada\", age: 36 } };
  const same = team.lead;
  const older = () => {
    team.lead.age = same.age + 1;
  };
  older();
}
",
    );
    let expected = "\
error[passed-twice]: `same` is inside `team`, and `older` uses both itself and changes `team`
  --> main.jolt:10:3
   |
 8 |     team.lead.age = same.age + 1;
   |     ---- `older` uses `team` here
   |     ------------- `older` changes it here
   |                     ---- `older` uses `same` here
  ...
10 |   older();
   |   ^^^^^ called here
";
    assert_eq!(found, expected);
}
// ownership #5
#[test]
fn a_new_value_for_a_borrowed_place_is_not_given_through_the_name() {
    let found = messages(
        "\
type Tag = { label: string };
type User = { name: string; tag: Tag? };

function main() {
  const user: User = { name: \"ada\", tag: { label: \"new\" } };
  const tag = user.tag;
  user.tag = null;
  console.log(tag?.label ?? \"none\");
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `user.tag` is changed while `tag` borrows it
 --> main.jolt:7:3
  |
6 |   const tag = user.tag;
  |               -------- `tag` borrows `user.tag` here
7 |   user.tag = null;
  |   ^^^^^^^^ changed here
8 |   console.log(tag?.label ?? \"none\");
  |               --- `tag` is used here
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

// ownership #6
#[test]
fn a_function_passed_with_an_object_it_changes_shows_both_uses() {
    let found = messages(
        "\
type User = { name: string; age: number };

function visit(user: User, run: () => void) {
  run();
  console.log(user.age);
}

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  visit(ada, () => {
    ada.age += 1;
  });
}
",
    );
    let expected = "\
error[passed-twice]: `visit` is passed `ada` with a function that uses `ada` itself, and that function changes it
  --> main.jolt:10:14
   |
10 |   visit(ada, () => {
   |         --- passed here
   |              ^^^^^^^ passed with this function
11 |     ada.age += 1;
   |     --- the function passed to `visit` uses `ada` here
   |     ------- the function passed to `visit` changes it here
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_closure_passed_with_an_object_it_changes_is_named() {
    let found = messages(
        "\
type User = { name: string; age: number };

function visit(user: User, run: () => void) {
  run();
  console.log(user.age);
}

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  const birthday = () => {
    ada.age += 1;
  };
  visit(ada, birthday);
}
",
    );
    let expected = "\
error[passed-twice]: `visit` is passed `ada` with `birthday`, which uses `ada` itself, and `birthday` changes it
  --> main.jolt:13:14
   |
11 |     ada.age += 1;
   |     --- `birthday` uses `ada` here
   |     ------- `birthday` changes it here
  ...
13 |   visit(ada, birthday);
   |         --- passed here
   |              ^^^^^^^^ passed with this function
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_callback_that_keeps_what_it_is_lent_is_fixed_with_a_copy() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User? };

function each(a: User, b: User, visit: (user: User) => void) {
  visit(a);
  visit(b);
}

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  const bob: User = { name: \"bob\", age: 41 };
  const team: Team = { lead: null };
  each(ada, bob, (user) => {
    team.lead = user;
  });
  console.log(team.lead?.name ?? \"nobody\");
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: the function passed to `each` is lent `user`, and a borrowed object cannot be kept
  --> main.jolt:14:17
   |
14 |     team.lead = user;
   |                 ^^^^ kept here
   |
help: keep a copy of it
   |
14 |     team.lead = user.clone();
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_declared_function_that_keeps_shows_where_it_is_passed() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User? };

function each(a: User, b: User, visit: (user: User) => void) {
  visit(a);
  visit(b);
}

function lead(user: User) {
  const team: Team = { lead: user };
  console.log(team.lead?.name ?? \"nobody\");
}

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  const bob: User = { name: \"bob\", age: 41 };
  each(ada, bob, lead);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: `lead` is passed to `each`, which lends it `user`, and a borrowed object cannot be kept
  --> main.jolt:10:30
   |
10 |   const team: Team = { lead: user };
   |                              ^^^^ kept here
  ...
17 |   each(ada, bob, lead);
   |                  ---- passed to `each` here
   |
help: keep a copy of it
   |
10 |   const team: Team = { lead: user.clone() };
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn an_object_passed_twice_to_a_callback_says_it_can_change() {
    let found = messages(
        "\
type User = { name: string; age: number };

function pair(user: User, run: (a: User, b: User) => void) {
  run(user, user);
}

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  pair(ada, (a, b) => console.log(a.name, b.name));
}
",
    );
    let expected = "\
error[passed-twice]: `user` is passed to `run` twice, and `run` can change it
 --> main.jolt:4:13
  |
4 |   run(user, user);
  |       ---- first passed here
  |             ^^^^ passed again here
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_callback_called_while_a_name_borrows_says_it_can_change() {
    let found = messages(
        "\
type Tag = { label: string };
type User = { name: string; tag: Tag };

function tagged(user: User, run: (user: User) => void) {
  const tag = user.tag;
  run(user);
  console.log(tag.label);
}

function main() {
  const ada: User = { name: \"ada\", tag: { label: \"new\" } };
  tagged(ada, (user) => console.log(user.name));
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `user` is passed to `run`, which can change it, while `tag` borrows `user.tag`
 --> main.jolt:6:7
  |
5 |   const tag = user.tag;
  |               -------- `tag` borrows `user.tag` here
6 |   run(user);
  |       ^^^^ passed here
7 |   console.log(tag.label);
  |               --------- `tag` is used here
  |
help: to keep `tag` apart from `user.tag`, declare it with a copy
  |
5 |   const tag = user.tag.clone();
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_closure_passed_after_a_move_shows_where_it_uses_the_object() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User? };

function repeat(times: number, run: (round: number) => void) {
  for (let i = 0; i < times; i += 1) {
    run(i);
  }
}

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  const team: Team = { lead: null };
  const greet = () => console.log(ada.name);
  team.lead = ada;
  repeat(2, greet);
}
",
    );
    let expected = "\
error[used-after-move]: `ada` is used after it moved into `team.lead`
  --> main.jolt:15:13
   |
13 |   const greet = () => console.log(ada.name);
   |                                   --- `greet` uses `ada` here
14 |   team.lead = ada;
   |               --- `ada` moves here
15 |   repeat(2, greet);
   |             ^^^^^ passed after the move
   |
help: to keep `ada`, move a copy of it
   |
14 |   team.lead = ada.clone();
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_function_of_the_wrong_type_shows_what_differs() {
    let found = messages(
        "\
function repeat(times: number, run: (round: number) => void) {
  for (let i = 0; i < times; i += 1) {
    run(i);
  }
}

function show(note: string) {
  console.log(note);
}

function main() {
  repeat(2, show);
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `(number) => void`, found a `(string) => void`
  --> main.jolt:12:13
   |
 1 | function repeat(times: number, run: (round: number) => void) {
   |                                     ----------------------- `repeat` takes a `(number) => void` here
  ...
12 |   repeat(2, show);
   |             ^^^^ `note` is a `string`, and it is passed a `number`
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_keeping_closure_passed_where_it_runs_twice_shows_the_second_call() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User? };

function repeat(times: number, run: () => void) {
  for (let i = 0; i < times; i += 1) {
    run();
  }
}

function main() {
  const team: Team = { lead: null };
  const ada: User = { name: \"ada\", age: 36 };
  repeat(1, () => {
    team.lead = ada;
  });
}
",
    );
    let expected = "\
error[used-after-move]: the function passed to `repeat` keeps `ada`, so it can run once, and `repeat` can call it more than once
  --> main.jolt:13:13
   |
 6 |     run();
   |     --- `repeat` can call it again here
  ...
13 |   repeat(1, () => {
   |             ^^^^^^^ passed here
14 |     team.lead = ada;
   |                 --- the function passed to `repeat` keeps it here
   |
help: to keep `ada`, have the function passed to `repeat` keep a copy of it
   |
14 |     team.lead = ada.clone();
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_use_after_a_keeping_closure_is_passed_is_fixed_in_the_closure() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User? };

function once(run: () => void) {
  run();
}

function main() {
  const team: Team = { lead: null };
  const ada: User = { name: \"ada\", age: 36 };
  once(() => {
    team.lead = ada;
  });
  console.log(ada.name);
}
",
    );
    let expected = "\
error[used-after-move]: `ada` is used after it moved into the function passed to `once`
  --> main.jolt:14:15
   |
11 |   once(() => {
   |        ------- `ada` moves here
12 |     team.lead = ada;
   |                 --- the function passed to `once` keeps it here
  ...
14 |   console.log(ada.name);
   |               ^^^^^^^^ used after the move
   |
help: to keep `ada`, have the function passed to `once` keep a copy of it
   |
12 |     team.lead = ada.clone();
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn callback_called_with_too_few_arguments() {
    let found = messages(
        "\
function repeat(times: number, run: (round: number) => void) {
  for (let i = 0; i < times; i += 1) {
    run();
  }
}

function main() {
  repeat(2, (round) => console.log(round));
}
",
    );
    let expected = "\
error[wrong-argument-count]: `run` takes 1 argument, and 0 are given
 --> main.jolt:3:9
  |
1 | function repeat(times: number, run: (round: number) => void) {
  |                                --- `run` is declared with 1 parameter
 ...
3 |     run();
  |         ^ 1 argument is missing
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn held_function_called_while_borrowed() {
    let found = messages(
        "\
function counter(): () => number {
  let n = 0;
  return () => {
    n += 1;
    return n;
  };
}

function main() {
  const next = counter();
  const same = next;
  next();
  console.log(same());
}
",
    );
    let expected = "\
error[used-after-move]: `next` is used after it moved into `same`
  --> main.jolt:12:3
   |
11 |   const same = next;
   |                ---- `next` moves here
12 |   next();
   |   ^^^^ used after the move
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn held_function_passed_while_borrowed() {
    let found = messages(
        "\
function counter(): () => number {
  let n = 0;
  return () => {
    n += 1;
    return n;
  };
}

function twice(make: () => number): number {
  return make() + make();
}

function main() {
  const next = counter();
  const same = next;
  console.log(twice(next));
  console.log(same());
}
",
    );
    let expected = "\
error[used-after-move]: `next` is used after it moved into `same`
  --> main.jolt:16:21
   |
15 |   const same = next;
   |                ---- `next` moves here
16 |   console.log(twice(next));
   |                     ^^^^ used after the move
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn held_function_passed_twice() {
    let found = messages(
        "\
function counter(): () => number {
  let n = 0;
  return () => {
    n += 1;
    return n;
  };
}

function both(first: () => number, second: () => number): number {
  return first() + second();
}

function main() {
  const next = counter();
  console.log(both(next, next));
}
",
    );
    let expected = "\
error[passed-twice]: `next` is passed to `both` twice, and `both` calls it
  --> main.jolt:15:26
   |
10 |   return first() + second();
   |          ----- `both` calls it here
  ...
15 |   console.log(both(next, next));
   |                    ---- first passed here
   |                          ^^^^ passed again here
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn held_function_passed_with_closure_that_calls_it() {
    let found = messages(
        "\
function counter(): () => number {
  let n = 0;
  return () => {
    n += 1;
    return n;
  };
}

function run(make: () => number, after: () => void): number {
  const made = make();
  after();
  return made;
}

function main() {
  const next = counter();
  console.log(run(next, () => console.log(next())));
}
",
    );
    let expected = "\
error[passed-twice]: `run` is passed `next` with a function that uses `next` itself, and `run` calls it
  --> main.jolt:17:25
   |
10 |   const made = make();
   |                ---- `run` calls it here
  ...
17 |   console.log(run(next, () => console.log(next())));
   |                   ---- passed here
   |                         ^^^^^^^^^^^^^^^^^^^^^^^^^ passed with this function
   |                                           ---- the function passed to `run` uses `next` here
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn object_used_after_returned_closure_takes_it() {
    let found = messages(
        "\
type User = { name: string; age: number };

function greeter(user: User): () => string {
  return () => \"hello, \" + user.name;
}

function main() {
  const ada: User = { name: \"ada\", age: 36 };
  const hello = greeter(ada);
  console.log(ada.name);
  console.log(hello());
}
",
    );
    let expected = "\
error[used-after-move]: `ada` is used after it moved into `greeter`
  --> main.jolt:10:15
   |
 4 |   return () => \"hello, \" + user.name;
   |          --------------------------- `greeter` keeps it here
  ...
 9 |   const hello = greeter(ada);
   |                         --- `ada` moves here
10 |   console.log(ada.name);
   |               ^^^^^^^^ used after the move
   |
help: to keep `ada`, move a copy of it
   |
 9 |   const hello = greeter(ada.clone());
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn returned_closure_keeps_argument() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User? };

function hiring(team: Team): (user: User) => void {
  return (user) => {
    team.lead = user;
  };
}

function main() {
  const team: Team = { lead: null };
  const ada: User = { name: \"ada\", age: 36 };
  const hire = hiring(team);
  hire(ada);
  console.log(ada.name);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: the function that `hiring` returns is lent `user`, and a borrowed object cannot be kept
 --> main.jolt:6:17
  |
6 |     team.lead = user;
  |                 ^^^^ kept here
  |
help: keep a copy of it
  |
6 |     team.lead = user.clone();
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn keeping_function_returned() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User? };

function hire(team: Team, user: User) {
  team.lead = user;
}

function hiring(): (team: Team, user: User) => void {
  return hire;
}

function main() {
  const team: Team = { lead: null };
  const ada: User = { name: \"ada\", age: 36 };
  const add = hiring();
  add(team, ada);
  console.log(ada.name);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: `hire` is returned, and what calls it then lends it `user`, and a borrowed object cannot be kept
 --> main.jolt:5:15
  |
5 |   team.lead = user;
  |               ^^^^ kept here
 ...
9 |   return hire;
  |          ---- returned here
  |
help: keep a copy of it
  |
5 |   team.lead = user.clone();
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn returned_function_of_wrong_type() {
    let found = messages(
        "\
function label(): () => string {
  return () => 1;
}

function count(): () => number {
  return (step: number) => step;
}

function main() {
  const make = label();
  const next = count();
  console.log(make(), next());
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `() => string`, found a `() => number`
 --> main.jolt:2:10
  |
1 | function label(): () => string {
  |                   ------------ `label` is declared to return a `() => string`
2 |   return () => 1;
  |          ^^^^^^^ this is a `() => number`

error[type-mismatch]: expected a `() => number`, found a `(number) => number`
 --> main.jolt:6:10
  |
5 | function count(): () => number {
  |                   ------------ `count` is declared to return a `() => number`
6 |   return (step: number) => step;
  |          ^^^^^^^^^^^^^^^^^^^^^^ this is a `(number) => number`
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn function_has_no_text() {
    let found = messages(
        "\
function counter(): () => number {
  let n = 0;
  return () => {
    n += 1;
    return n;
  };
}

function main() {
  const next = counter();
  const other = counter();
  console.log(next);
  console.log(`next is ${next}`);
  console.log(next === other);
}
",
    );
    let expected = "\
error[invalid-operand]: a function cannot be printed, and this is a `() => number`
  --> main.jolt:12:15
   |
12 |   console.log(next);
   |               ^^^^ this is a `() => number`
   |
help: `next()` calls it, for what it returns

error[invalid-operand]: a `${}` takes a string, a number or a `boolean`, and this is a `() => number`
  --> main.jolt:13:26
   |
13 |   console.log(`next is ${next}`);
   |                          ^^^^ this is a `() => number`

error[invalid-operand]: a function cannot be compared, and this is a `() => number`
  --> main.jolt:14:15
   |
14 |   console.log(next === other);
   |               ^^^^ this is a `() => number`
   |
help: `next()` calls it, for what it returns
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

// concurrency #A
#[test]
fn a_borrowed_object_does_not_move_into_a_task() {
    let found = messages(
        "\
type User = { name: string; age: number };

async function save(user: User): Promise<void> {
  console.log(user.name);
}

type Team = { lead: User };

function leadOf(team: Team): User {
  return team.lead;
}

async function main() {
  const team: Team = { lead: { name: \"Ann\", age: 3 } };
  const lead = leadOf(team);
  const saving = save(lead);
  await saving;
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: `lead` is borrowed from `team`, and a borrowed object cannot be kept
  --> main.jolt:16:23
   |
15 |   const lead = leadOf(team);
   |                ------------ `lead` borrows from `team` here
16 |   const saving = save(lead);
   |                  ---- no `await` stands before this call, so its task keeps what it is passed
   |                       ^^^^ this would move it into the task that `save` starts
   |
help: keep a copy of it
   |
16 |   const saving = save(lead.clone());
";
    assert_eq!(found, expected);
}

// concurrency #tasks-cannot-outlive-their-owner
#[test]
fn a_second_await_shows_the_first() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

async function main() {
  const waiting = double(2);
  const first = await waiting;
  const second = await waiting;
  console.log(first + second);
}
",
    );
    let expected = "\
error[used-after-move]: `waiting` is used after it was awaited
 --> main.jolt:8:24
  |
7 |   const first = await waiting;
  |                       ------- `waiting` is awaited here
8 |   const second = await waiting;
  |                        ^^^^^^^ used after the `await`
  |
help: an `await` gives what the task gives once; keep that in a variable
";
    assert_eq!(found, expected);
}

// concurrency #tasks-cannot-outlive-their-owner
#[test]
fn a_promise_that_is_not_used_shows_the_await_to_write() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

async function main() {
  double(2);
}
",
    );
    let expected = "\
error[unused-promise]: this promise is not used, so its task would be cancelled where it starts
 --> main.jolt:6:3
  |
6 |   double(2);
  |   ^^^^^^^^^ nothing waits for this task or keeps it
  |
help: to wait for the task, write `await`
  |
6 |   await double(2);
";
    assert_eq!(found, expected);
}

// concurrency #starting-tasks
#[test]
fn await_outside_async_names_the_function() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

function main() {
  const four = await double(2);
  console.log(four);
}
",
    );
    let expected = "\
error[await-outside-async]: `await` is used in `main`, which is not `async`
 --> main.jolt:6:16
  |
5 | function main() {
  |          ---- `main` is declared with no `async`
6 |   const four = await double(2);
  |                ^^^^^ only an `async` function can wait for a task
  |
help: write `async function main`
";
    assert_eq!(found, expected);
}

// concurrency #starting-tasks
#[test]
fn await_of_a_number_shows_the_line_without_it() {
    let found = messages(
        "\
async function main() {
  const five = await 5;
  console.log(five);
}
",
    );
    let expected = "\
error[invalid-operand]: `await` waits for a `Promise`, and this is a `number`
 --> main.jolt:2:22
  |
2 |   const five = await 5;
  |                      ^ this is a `number`
  |
help: remove the `await`
  |
2 |   const five = 5;
";
    assert_eq!(found, expected);
}

// concurrency #starting-tasks
#[test]
fn an_async_result_shows_the_promise_to_write() {
    let found = messages(
        "\
async function double(n: number): number {
  return n * 2;
}

async function main() {
  console.log(await double(2));
}
",
    );
    let expected = "\
error[type-mismatch]: `double` is `async`, so a call of it gives a `Promise`, and its result is written as a `number`
 --> main.jolt:1:35
  |
1 | async function double(n: number): number {
  |                                   ^^^^^^ this is what the task gives, not what the call gives
  |
help: write `Promise<number>`
  |
1 | async function double(n: number): Promise<number> {
";
    assert_eq!(found, expected);
}

// concurrency #starting-tasks
#[test]
fn a_returned_promise_shows_the_await_to_write() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

async function quadruple(n: number) {
  return double(n * 2);
}

async function main() {
  console.log(await quadruple(1));
}
",
    );
    let expected = "\
error[type-mismatch]: `quadruple` is `async`, so it returns what its task gives, and this is a `Promise<number>`
 --> main.jolt:6:10
  |
6 |   return double(n * 2);
  |          ^^^^^^^^^^^^^ a promise is still to be waited for
  |
help: to return what that task gives, write `await`
  |
6 |   return await double(n * 2);
";
    assert_eq!(found, expected);
}

// concurrency #starting-tasks
#[test]
fn a_promise_where_its_value_is_needed_names_await() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

async function quadruple(n: number): Promise<number> {
  return double(n * 2);
}

async function main() {
  console.log(await quadruple(1));
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `number`, found a `Promise<number>`
 --> main.jolt:6:10
  |
5 | async function quadruple(n: number): Promise<number> {
  |                                      --------------- `quadruple` is declared to return a `Promise<number>`
6 |   return double(n * 2);
  |          ^^^^^^^^^^^^^ this is a `Promise<number>`
  |
help: `await` before it waits for the task and gives what the task gives
";
    assert_eq!(found, expected);
}

// concurrency #starting-tasks
#[test]
fn a_promise_has_no_text() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

async function main() {
  const waiting = double(2);
  console.log(waiting);
  await waiting;
}
",
    );
    let expected = "\
error[invalid-operand]: a promise cannot be printed, and this is a `Promise<number>`
 --> main.jolt:7:15
  |
7 |   console.log(waiting);
  |               ^^^^^^^ this is a `Promise<number>`
  |
help: `await` gives what its task gives
";
    assert_eq!(found, expected);
}

// concurrency #starting-tasks
#[test]
fn promise_takes_one_type_argument() {
    let found = messages(
        "\
async function double(n: number): Promise {
  return n * 2;
}

async function main() {
  console.log(await double(2));
}
",
    );
    let expected = "\
error[type-arguments]: `Promise` takes one type argument
 --> main.jolt:1:35
  |
1 | async function double(n: number): Promise {
  |                                   ^^^^^^^ the type that the task gives is missing
  |
help: write what the task gives, as in `Promise<number>` or `Promise<void>`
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

// concurrency #tasks-cannot-outlive-their-owner
#[test]
fn a_promise_awaited_on_one_path_shows_that_await() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

async function main() {
  const waiting = double(2);
  let total = 0;
  if (total === 0) {
    total += await waiting;
  }
  console.log(total);
}
",
    );
    let expected = "\
error[unused-promise]: `waiting` is not awaited or kept on every way through `main`, so its task could be cancelled
 --> main.jolt:6:9
  |
6 |   const waiting = double(2);
  |         ^^^^^^^ `waiting` holds a promise from here
 ...
9 |     total += await waiting;
  |                    ------- `waiting` is awaited here, on some ways only
  |
help: `await` it, return it or store it, on every way through the code
";
    assert_eq!(found, expected);
}

// concurrency #tasks-cannot-outlive-their-owner
#[test]
fn a_promise_that_is_only_lent_is_not_used() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

function announce(waiting: Promise<number>, what: string) {
  console.log(`waiting for ${what}`);
}

async function main() {
  announce(double(2), \"four\");
}
",
    );
    let expected = "\
error[unused-promise]: this promise is only lent, so its task would be cancelled once the code moves on
  --> main.jolt:10:12
   |
10 |   announce(double(2), \"four\");
   |            ^^^^^^^^^ nothing waits for this task or keeps it
   |
help: `await` it, or give it a name and `await` that
";
    assert_eq!(found, expected);
}

// concurrency #A
#[test]
fn a_named_task_takes_the_object_its_function_uses() {
    let found = messages(
        "\
type User = { name: string; age: number };

async function main() {
  const user: User = { name: \"Ann\", age: 3 };
  const worker = spawn(() => {
    user.age += 1;
  });
  console.log(user.age);
  await worker;
}
",
    );
    let expected = "\
error[used-after-move]: `user` is used after it moved into the task that `spawn` starts
 --> main.jolt:8:15
  |
5 |   const worker = spawn(() => {
  |                  ----- no `await` stands before this call, so its task keeps what the function uses
  |                        ------- `user` moves here
 ...
8 |   console.log(user.age);
  |               ^^^^^^^^ used after the move
";
    assert_eq!(found, expected);
}

// concurrency #A
#[test]
fn a_named_task_has_its_own_number_once_it_changes() {
    let found = messages(
        "\
async function main() {
  let done = 0;
  const worker = spawn(() => {
    done += 1;
  });
  console.log(done);
  await worker;
}
",
    );
    let expected = "\
error[used-after-move]: `done` is used after it moved into the task that `spawn` starts
 --> main.jolt:6:15
  |
3 |   const worker = spawn(() => {
  |                  ----- no `await` stands before this call, so its task keeps what the function uses
  |                        ------- `done` moves here
 ...
6 |   console.log(done);
  |               ^^^^ used after the move
  |
help: the task has its own `done` from here: have it return the value, or keep a copy in a `const` before the task starts
";
    assert_eq!(found, expected);
}

// concurrency #A
#[test]
fn a_variable_a_task_took_is_not_given_a_new_value() {
    let found = messages(
        "\
async function main() {
  let label = \"first\";
  const worker = spawn(() => {
    console.log(label);
  });
  label = \"second\";
  await worker;
}
",
    );
    let expected = "\
error[used-after-move]: `label` is given a new value after it moved into the task that `spawn` starts
 --> main.jolt:6:3
  |
3 |   const worker = spawn(() => {
  |                  ----- no `await` stands before this call, so its task keeps what the function uses
  |                        ------- `label` moves here
 ...
6 |   label = \"second\";
  |   ^^^^^ given a new value after the move
  |
help: the task's function uses the variable `label`, so the variable is the task's from here: give the new value to another variable
";
    assert_eq!(found, expected);
}

// concurrency #starting-tasks
#[test]
fn spawn_is_passed_one_function() {
    let found = messages(
        "\
async function main() {
  const worker = spawn();
  await worker;
}
",
    );
    let expected = "\
error[wrong-argument-count]: `spawn` takes 1 argument, and none is given
 --> main.jolt:2:24
  |
2 |   const worker = spawn();
  |                        ^ the function to run is missing
  |
help: pass the code of the task as one function, as in `spawn(() => work())`
";
    assert_eq!(found, expected);
}

// concurrency #starting-tasks
#[test]
fn spawn_is_passed_a_function_and_not_a_call() {
    let found = messages(
        "\
function resize(width: number): number {
  return width / 2;
}

async function main() {
  const small = spawn(resize(640));
  console.log(await small);
}
",
    );
    let expected = "\
error[type-mismatch]: `spawn` starts a task with a function, and this is a `number`
 --> main.jolt:6:23
  |
6 |   const small = spawn(resize(640));
  |                       ^^^^^^^^^^^ this is a `number`
  |
help: to run this call in the task, write it as a function
  |
6 |   const small = spawn(() => resize(640));
";
    assert_eq!(found, expected);
}

// concurrency #starting-tasks
#[test]
fn spawn_passes_nothing_to_its_function() {
    let found = messages(
        "\
function resize(width: number): number {
  return width / 2;
}

async function main() {
  const small = spawn(resize);
  console.log(await small);
}
",
    );
    let expected = "\
error[type-mismatch]: `spawn` passes nothing to the function it runs, and this function takes 1 parameter
 --> main.jolt:6:23
  |
1 | function resize(width: number): number {
  |          ------ `resize` is declared with 1 parameter
 ...
6 |   const small = spawn(resize);
  |                       ^^^^^^ this takes a value that the task has no way to get
  |
help: call it in a function that takes nothing, as in `spawn(() => resize(...))`
";
    assert_eq!(found, expected);
}

// concurrency #A
#[test]
fn a_named_call_of_an_async_closure_takes_its_variables() {
    let found = messages(
        "\
async function main() {
  let done = 0;
  const count = async () => {
    done += 1;
  };
  await count();
  console.log(done);
  const counting = count();
  console.log(done);
  await counting;
}
",
    );
    let expected = "\
error[used-after-move]: `done` is used after it moved into the task that `count` starts
 --> main.jolt:9:15
  |
8 |   const counting = count();
  |                    ----- no `await` stands before this call, so `done` moves into its task
9 |   console.log(done);
  |               ^^^^ used after the move
  |
help: the task has its own `done` from here: have it return the value, or keep a copy in a `const` before the task starts
";
    assert_eq!(found, expected);
}

// concurrency #A
#[test]
fn a_named_call_of_an_async_closure_cannot_take_a_borrow() {
    let found = messages(
        "\
type User = { name: string; age: number };

function older(a: User, b: User): User {
  return a.age > b.age ? a : b;
}

async function main() {
  const ann: User = { name: \"Ann\", age: 3 };
  const bea: User = { name: \"Bea\", age: 4 };
  const oldest = older(ann, bea);
  const show = async () => {
    console.log(oldest.name);
  };
  const showing = show();
  await showing;
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: `oldest` is borrowed from `ann` and `bea`, and a borrowed object cannot be kept
  --> main.jolt:14:19
   |
10 |   const oldest = older(ann, bea);
   |                  --------------- `oldest` borrows from `ann` and `bea` here
  ...
14 |   const showing = show();
   |                   ^^^^ this would move it into the task that `show` starts, which no `await` waits for here
";
    assert_eq!(found, expected);
}

// concurrency #tasks-cannot-outlive-their-owner
#[test]
fn a_promise_that_may_be_null_is_awaited_where_it_holds_one() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

async function main() {
  const waiting: Promise<number>? = double(1);
  const wanted = 2;
  if (waiting !== null) {
    if (wanted > 1) {
      console.log(await waiting);
    }
  }
}
",
    );
    let expected = "\
error[unused-promise]: `waiting` is not awaited or kept on every way through `main`, so its task could be cancelled
  --> main.jolt:6:9
   |
 6 |   const waiting: Promise<number>? = double(1);
   |         ^^^^^^^ `waiting` can hold a promise
  ...
10 |       console.log(await waiting);
   |                         ------- `waiting` is awaited here, on some ways only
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

// ownership #1
#[test]
fn a_const_of_a_picked_object_owns_it() {
    let found = messages(
        "\
type User = { name: string; age: number };

function main() {
  const ann: User = { name: \"Ann\", age: 3 };
  const bea: User = { name: \"Bea\", age: 4 };
  const chosen = ann.age > 3 ? ann : bea;
  console.log(chosen.name);
  console.log(bea.name);
}
",
    );
    let expected = "\
error[used-after-move]: `bea` is used where it may have moved into `chosen`
 --> main.jolt:8:15
  |
6 |   const chosen = ann.age > 3 ? ann : bea;
  |                                      --- `bea` moves here, on one way to the use
 ...
8 |   console.log(bea.name);
  |               ^^^^^^^^ used here
  |
help: to keep `bea`, move a copy of it
  |
6 |   const chosen = ann.age > 3 ? ann : bea.clone();
";
    assert_eq!(found, expected);
}

// ownership #3
#[test]
fn a_parameter_is_kept_and_returned() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Store = { latest: User };

function keepOrGive(user: User, store: Store, keep: boolean): User {
  if (keep) {
    store.latest = user;
    return store.latest;
  }
  return user;
}

function main() {
  const store: Store = { latest: { name: \"Old\", age: 0 } };
  const ann: User = { name: \"Ann\", age: 3 };
  console.log(keepOrGive(ann, store, false).name);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: `keepOrGive` returns a part of what it is passed, and keeps that object as well
 --> main.jolt:6:20
  |
6 |     store.latest = user;
  |                    ^^^^ `keepOrGive` keeps it here
 ...
9 |   return user;
  |          ---- returned here as a borrow: the caller still owns it
  |
help: keep a copy with `clone`, or write `own` before the parameter and return an object the caller is to own
";
    assert_eq!(found, expected);
}

// ownership #5
#[test]
fn a_later_argument_replaces_a_passed_object() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User; size: number };

function show(user: User, size: number): void {
  console.log(user.name, size);
}

function swapLead(team: Team): number {
  team.lead = { name: \"New\", age: 1 };
  return team.size;
}

function main() {
  const team: Team = { lead: { name: \"Lea\", age: 9 }, size: 2 };
  show(team.lead, swapLead(team));
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `team.lead` is passed to this call, and a later argument can replace it before the call starts
  --> main.jolt:15:19
   |
15 |   show(team.lead, swapLead(team));
   |        --------- `team.lead` is passed here
   |                   ^^^^^^^^^^^^^^ this can give `team.lead` another object
   |
help: work this value out in a `const` on the line before
";
    assert_eq!(found, expected);
}

// ownership #5
#[test]
fn a_value_replaces_the_object_of_its_field() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User; size: number };

function swapLead(team: Team): number {
  team.lead = { name: \"New\", age: 1 };
  return team.size;
}

function main() {
  const team: Team = { lead: { name: \"Lea\", age: 9 }, size: 2 };
  team.lead.age = swapLead(team);
  console.log(team.lead.age);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `team.lead` can be replaced while the value for its field is worked out
  --> main.jolt:11:19
   |
11 |   team.lead.age = swapLead(team);
   |   --------- a field of `team.lead` is given this value
   |                   ^^^^^^^^^^^^^^ this can give `team.lead` another object
   |
help: work this value out in a `const` on the line before
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_kept_function_has_its_own_number() {
    let found = messages(
        "\
function main() {
  let count = 0;
  let bump = () => {
    count += 1;
    return count;
  };
  console.log(count);
  console.log(bump());
}
",
    );
    let expected = "\
error[used-after-move]: `count` is used after it moved into the function that `bump` holds
 --> main.jolt:7:15
  |
3 |   let bump = () => {
  |              ------- `count` moves here
 ...
7 |   console.log(count);
  |               ^^^^^ used after the move
  |
help: the function that is kept has its own `count` from here: have a call of it return the value, or keep a copy in a `const` before the function is kept
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_closure_replaces_a_borrowed_variable() {
    let found = messages(
        "\
type User = { name: string; age: number };
type Team = { lead: User };

function main() {
  let team: Team = { lead: { name: \"Ann\", age: 3 } };
  const first = team.lead;
  const reset = () => {
    team = { lead: { name: \"Bea\", age: 4 } };
  };
  reset();
  console.log(first.name);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `team` is given a new value by `reset` while `first` borrows `team.lead`
  --> main.jolt:10:3
   |
 6 |   const first = team.lead;
   |                 --------- `first` borrows `team.lead` here
  ...
 8 |     team = { lead: { name: \"Bea\", age: 4 } };
   |     ---- `reset` replaces it here
  ...
10 |   reset();
   |   ^^^^^ called here
11 |   console.log(first.name);
   |               ---------- `first` is used here
   |
help: to keep `first` apart from `team.lead`, declare it with a copy
   |
 6 |   const first = team.lead.clone();
";
    assert_eq!(found, expected);
}

// ownership #6
#[test]
fn a_closure_is_declared_with_a_type_it_fits() {
    let found = messages(
        "\
function main() {
  const label: (n: number) => string = (n) => n + 1;
  console.log(label(1));
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `(number) => string`, found a `(number) => number`
 --> main.jolt:2:40
  |
2 |   const label: (n: number) => string = (n) => n + 1;
  |                --------------------- declared as a `(number) => string` here
  |                                        ^^^^^^^^^^^^ this gives a `number`, and the call needs a `string`
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_class_is_its_own_type() {
    let found = messages(
        "\
class Meters {
  value = 0;
}

class Feet {
  value = 0;
}

function show(length: Meters): void {
  console.log(length.value);
}

function main() {
  const feet = new Feet();
  show(feet);
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `Meters`, found a `Feet`
  --> main.jolt:15:8
   |
 9 | function show(length: Meters): void {
   |                       ------ `show` takes a `Meters` here
  ...
15 |   show(feet);
   |        ^^^^ this is a `Feet`
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_plain_object_is_no_object_of_a_class() {
    let found = messages(
        "\
class Meters {
  value = 0;
}

function show(length: Meters): void {
  console.log(length.value);
}

function main() {
  show({ value: 3 });
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `Meters`, found an object `{ value: number }`
  --> main.jolt:10:8
   |
 5 | function show(length: Meters): void {
   |                       ------ `show` takes a `Meters` here
  ...
10 |   show({ value: 3 });
   |        ^^^^^^^^^^^^ this is an object `{ value: number }`
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_private_field_is_used_by_its_class_only() {
    let found = messages(
        "\
class Counter {
  private count = 0;
  readonly label: string;

  constructor(label: string) {
    this.label = label + \"!\";
  }

  value(): number {
    return this.count;
  }

  bump(by: number): void {
    this.count += by;
  }
}

function main() {
  const clicks = new Counter(\"clicks\");
  console.log(clicks.count);
}
",
    );
    let expected = "\
error[private-member]: `count` is a private field of `Counter`
  --> main.jolt:20:22
   |
20 |   console.log(clicks.count);
   |                      ^^^^^ only the methods of `Counter` can use it
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_constructor_gives_every_field_a_value_first() {
    let found = messages(
        "\
class Pair {
  first: number;
  second: number;

  constructor(first: number) {
    this.first = first;
    this.second = this.first + 1;
  }
}

function main() {
  const pair = new Pair(1);
  console.log(pair.second);
}
",
    );
    let expected = "\
error[used-before-assigned]: `this` is used before its field `second` has a value
 --> main.jolt:7:19
  |
7 |     this.second = this.first + 1;
  |                   ^^^^ used here
  |
help: give `this.second` a value on every way to this line: until every field has one, a constructor only gives fields their values
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_constructor_ends_with_every_field_set() {
    let found = messages(
        "\
class Pair {
  first: number;
  second: number;

  constructor(first: number) {
    this.first = first;
    if (first > 0) {
      this.second = first;
    }
  }
}

function main() {
  const pair = new Pair(1);
  console.log(pair.first);
}
",
    );
    let expected = "\
error[missing-field]: the constructor can end without giving `second` a value
  --> main.jolt:10:3
   |
10 |   }
   |   ^ `this.second` may have no value here
   |
help: give `this.second` a value on every way through the constructor, or write one where the field is declared
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_class_with_no_constructor_writes_each_value() {
    let found = messages(
        "\
class Point {
  x = 0;
  y: number;
}

function main() {
  const point = new Point();
  console.log(point.x);
}
",
    );
    let expected = "\
error[missing-field]: nothing gives the field `y` of `Point` a value
 --> main.jolt:3:3
  |
3 |   y: number;
  |   ^^^^^^^^^^ this field has no value, and the class has no constructor
  |
help: write a value for it, as in `y = ...`, or give `Point` a constructor that sets it
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_method_is_one_the_class_has() {
    let found = messages(
        "\
class Counter {
  private count = 0;
  readonly label: string;

  constructor(label: string) {
    this.label = label + \"!\";
  }

  value(): number {
    return this.count;
  }

  bump(by: number): void {
    this.count += by;
  }
}

function main() {
  const clicks = new Counter(\"clicks\");
  clicks.reset();
}
",
    );
    let expected = "\
error[unknown-member]: a `Counter` has no method `reset`
  --> main.jolt:20:10
   |
20 |   clicks.reset();
   |          ^^^^^ not a method of a `Counter`
";
    assert_eq!(found, expected);
}

// ownership #5
#[test]
fn a_method_changes_its_object_while_it_is_borrowed() {
    let found = messages(
        "\
type User = { name: string; age: number };

class Team {
  lead: User;
  size = 1;

  constructor(lead: User) {
    this.lead = lead;
  }

  count(): number {
    return this.size;
  }

  leader(): User {
    return this.lead;
  }

  replace(lead: User): void {
    this.lead = lead;
  }
}

function main() {
  const team = new Team({ name: \"Ann\", age: 3 });
  const lead = team.leader();
  team.replace({ name: \"Bea\", age: 4 });
  console.log(lead.name);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `replace` changes `team`, while `lead` borrows from `team`
  --> main.jolt:27:3
   |
26 |   const lead = team.leader();
   |                ------------- `lead` borrows from `team` here
27 |   team.replace({ name: \"Bea\", age: 4 });
   |   ^^^^ the method is called on it here
28 |   console.log(lead.name);
   |               --------- `lead` is used here
   |
help: to keep `lead` apart from `team`, declare it with a copy
   |
26 |   const lead = team.leader().clone();
";
    assert_eq!(found, expected);
}

// ownership #2
#[test]
fn a_constructor_keeps_what_it_stores() {
    let found = messages(
        "\
type User = { name: string; age: number };

class Team {
  lead: User;
  size = 1;

  constructor(lead: User) {
    this.lead = lead;
  }

  count(): number {
    return this.size;
  }

  leader(): User {
    return this.lead;
  }

  replace(lead: User): void {
    this.lead = lead;
  }
}

function main() {
  const ann: User = { name: \"Ann\", age: 3 };
  const team = new Team(ann);
  console.log(ann.name, team.count());
}
",
    );
    let expected = "\
error[used-after-move]: `ann` is used after it moved into the constructor of `Team`
  --> main.jolt:27:15
   |
 8 |     this.lead = lead;
   |                 ---- the constructor of `Team` keeps it here
  ...
26 |   const team = new Team(ann);
   |                         --- `ann` moves here
27 |   console.log(ann.name, team.count());
   |               ^^^^^^^^ used after the move
   |
help: to keep `ann`, move a copy of it
   |
26 |   const team = new Team(ann.clone());
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_parameter_field_is_read_through_this() {
    let found = messages(
        "\
class Circle {
  area = 0;

  constructor(public radius: number) {
    this.area = radius * 2;
  }
}

function main() {
  const circle = new Circle(2);
  console.log(circle.area);
}
",
    );
    let expected = "\
error[used-after-move]: `radius` is used after it became the field `this.radius`
 --> main.jolt:5:17
  |
4 |   constructor(public radius: number) {
  |                      ------ `radius` is written as a field here
5 |     this.area = radius * 2;
  |                 ^^^^^^ used here
  |
help: write `this.radius`
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_static_field_is_a_constant() {
    let found = messages(
        "\
class Counter {
  static START = 10;
}

function main() {
  Counter.START = 3;
}
",
    );
    let expected = "\
error[not-assignable]: a `static` field, which is a constant, cannot be assigned
 --> main.jolt:6:3
  |
6 |   Counter.START = 3;
  |   ^^^^^^^^^^^^^ only a variable or a field can be given a new value
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_name_with_a_getter_alone_is_not_given_a_value() {
    let found = messages(
        "\
class Counter {
  private count = 0;

  get value(): number {
    return this.count;
  }
}

function main() {
  const counter = new Counter();
  counter.value = 5;
}
",
    );
    let expected = "\
error[readonly-field]: `value` has a getter and no setter, and cannot be given a value
  --> main.jolt:11:11
   |
11 |   counter.value = 5;
   |           ^^^^^ changed here
";
    assert_eq!(found, expected);
}

// errors #try-pass-the-error-up
#[test]
fn try_is_used_where_a_result_is_returned() {
    let found = messages(
        "\
function parse(text: string): Result<number, string> {
  if (text === \"\") {
    return Err(\"empty\");
  }
  return Ok(text === \"one\" ? 1 : 2);
}

function twice(text: string): number {
  const n = try parse(text);
  return n * 2;
}

function main() {
  console.log(twice(\"one\"));
}
",
    );
    let expected = "\
error[try-outside-result]: `try` is used in `twice`, which does not return a `Result`
 --> main.jolt:9:13
  |
9 |   const n = try parse(text);
  |             ^^^ the error has nowhere to go from here
  |
help: write `Result<..., string>` as the result type of `twice`, or deal with the error here with `catch`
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

// errors #catch-deal-with-it-here
#[test]
fn a_catch_block_leaves() {
    let found = messages(
        "\
function parse(text: string): Result<number, string> {
  if (text === \"\") {
    return Err(\"empty\");
  }
  return Ok(text === \"one\" ? 1 : 2);
}

function main() {
  const n = parse(\"\") catch (e) {
    console.log(e);
  };
  console.log(n);
}
",
    );
    let expected = "\
error[missing-return]: this `catch` block can end without leaving, and the call has no value then
  --> main.jolt:11:3
   |
11 |   };
   |   ^ the code after the `catch` would run with no value
   |
help: end the block with `return`, `break`, `continue` or `panic(...)`, or give a value to fall back to, as in `catch 0`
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

// errors #returning-a-result
#[test]
fn ok_takes_its_type_from_where_it_goes() {
    let found = messages(
        "\
function main() {
  const made = Ok(1);
  console.log(made.ok);
}
",
    );
    let expected = "\
error[result-type-needed]: the type of this `Result` is not known: `Ok` says nothing of its error
 --> main.jolt:2:16
  |
2 |   const made = Ok(1);
  |                ^^^^^ nothing here says which `Result` this is
  |
help: write the type where the result goes: the result type of the function, or the type of the variable, as in `const r: Result<number, string> = ...`
";
    assert_eq!(found, expected);
}

// types #union-types
#[test]
fn a_field_of_one_class_of_a_union_names_the_instanceof_check() {
    let found = messages(
        "\
class IoError {
  constructor(public message: string, public code: number) {}
}

class ParseError {
  constructor(public message: string, public line: number) {}
}

function line(error: IoError | ParseError): number {
  return error.line;
}

function main() {
  console.log(line(new ParseError(\"bad\", 7)));
}
",
    );
    let expected = "\
error[unknown-member]: `line` is read from an `IoError | ParseError` before a check shows which object it is
  --> main.jolt:10:16
   |
10 |   return error.line;
   |          ----- this is an `IoError | ParseError`
   |                ^^^^ only `message` is a field of every one of them
   |
help: check `error instanceof ParseError` first, as in `if (error instanceof ParseError)`
";
    assert_eq!(found, expected);
}

// types #union-types
#[test]
fn instanceof_of_a_class_outside_the_union_says_it_is_never_one() {
    let found = messages(
        "\
class IoError {
  constructor(public message: string, public code: number) {}
}

class ParseError {
  constructor(public message: string, public line: number) {}
}

class Other {
  n = 0;
}

function check(error: IoError | ParseError): boolean {
  return error instanceof Other;
}

function main() {
  console.log(check(new IoError(\"gone\", 2)));
}
",
    );
    let expected = "\
error[type-mismatch]: an `IoError | ParseError` is never an `Other`
  --> main.jolt:14:10
   |
14 |   return error instanceof Other;
   |          ^^^^^ this is an `IoError | ParseError`
";
    assert_eq!(found, expected);
}

// types #union-types
#[test]
fn a_telling_field_read_before_a_class_is_ruled_out_names_the_check() {
    let found = messages(
        "\
class Failure {
  code = 500;
}

type Reply = Failure | { kind: \"text\"; body: string } | { kind: \"empty\" };

function kind(reply: Reply): string {
  return reply.kind;
}

function main() {
  console.log(kind({ kind: \"empty\" }));
}
",
    );
    let expected = "\
error[unknown-member]: `kind` is read from a `Reply` before a check shows which object it is
 --> main.jolt:8:16
  |
8 |   return reply.kind;
  |          ----- this is a `Reply`
  |                ^^^^ no field is a field of every one of them
  |
help: show that `reply` is no `Failure` first, as in `if (!(reply instanceof Failure))`
";
    assert_eq!(found, expected);
}

// errors #catch-deal-with-it-here
#[test]
fn an_object_from_around_that_a_catch_arrow_returns_needs_a_copy() {
    let found = messages(
        "\
type User = { name: string };

class Problem {
  constructor(public message: string) {}
}

function find(name: string): Result<User, Problem> {
  if (name === \"\") {
    return Err(new Problem(\"no name\"));
  }
  return Ok({ name: name });
}

function main() {
  const guest: User = { name: \"guest\" };
  const user = find(\"\") catch (e) => guest;
  console.log(user, guest);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: the handler of a `catch` borrows `guest`, and a borrowed object cannot be kept
  --> main.jolt:16:38
   |
16 |   const user = find(\"\") catch (e) => guest;
   |                                      ^^^^^ this would move it into what the `catch` gives
   |
help: give a copy of it
   |
16 |   const user = find(\"\") catch (e) => guest.clone();
";
    assert_eq!(found, expected);
}

// errors #catch-deal-with-it-here
#[test]
fn a_catch_arrow_of_the_wrong_type_names_what_the_call_gives() {
    let found = messages(
        "\
function parse(text: string): Result<number, string> {
  if (text === \"\") {
    return Err(\"empty\");
  }
  return Ok(text === \"one\" ? 1 : 2);
}

function main() {
  const n = parse(\"\") catch (e) => \"none\";
  console.log(n);
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `number`, found a `string`
 --> main.jolt:9:36
  |
9 |   const n = parse(\"\") catch (e) => \"none\";
  |             --------- this call gives a `number` when it works
  |                                    ^^^^^^ this is a `string`
";
    assert_eq!(found, expected);
}

// errors #catch-deal-with-it-here
#[test]
fn catch_after_a_promise_says_to_await_first() {
    let found = messages(
        "\
async function fetch(text: string): Promise<Result<number, string>> {
  if (text === \"\") {
    return Err(\"empty\");
  }
  return Ok(1);
}

async function main() {
  const n = fetch(\"\") catch 0;
  console.log(n);
}
",
    );
    let expected = "\
error[invalid-operand]: `catch` deals with the error of a `Result`, and this is a `Promise<Result<number, string>>`
 --> main.jolt:9:13
  |
9 |   const n = fetch(\"\") catch 0;
  |             ^^^^^^^^^ the `Result` is there once this is awaited
  |
help: wait for it first
  |
9 |   const n = await fetch(\"\") catch 0;
";
    assert_eq!(found, expected);
}

// errors #catch-deal-with-it-here
#[test]
fn an_object_that_a_catch_arrow_keeps_is_moved_by_the_catch() {
    let found = messages(
        "\
type User = { name: string };

class Problem {
  constructor(public message: string) {}
}

function find(name: string): Result<User, Problem> {
  if (name === \"\") {
    return Err(new Problem(\"no name\"));
  }
  return Ok({ name: name });
}

function main() {
  let latest: User = { name: \"nobody\" };
  const guest: User = { name: \"guest\" };
  const user = find(\"\") catch (e) => {
    latest = guest;
    return { name: e.message };
  };
  console.log(user, latest, guest);
}
",
    );
    let expected = "\
error[used-after-move]: `guest` is used where it may have moved into the handler of the `catch`
  --> main.jolt:21:29
   |
17 |   const user = find(\"\") catch (e) => {
   |                ----------------------- `guest` moves here, on one way to the use
18 |     latest = guest;
   |              ----- the handler of the `catch` keeps it here
  ...
21 |   console.log(user, latest, guest);
   |                             ^^^^^ used here
   |
help: to keep `guest`, have the handler of the `catch` keep a copy of it
   |
18 |     latest = guest.clone();
";
    assert_eq!(found, expected);
}

// errors #try-pass-the-error-up
#[test]
fn try_before_a_promise_says_to_await_first() {
    let found = messages(
        "\
async function fetch(text: string): Promise<Result<number, string>> {
  if (text === \"\") {
    return Err(\"empty\");
  }
  return Ok(1);
}

async function twice(text: string): Promise<Result<number, string>> {
  const n = try fetch(text);
  return Ok(n * 2);
}

async function main() {
  const n = await twice(\"x\") catch 0;
  console.log(n);
}
",
    );
    let expected = "\
error[invalid-operand]: `try` passes on the error of a `Result`, and this is a `Promise<Result<number, string>>`
 --> main.jolt:9:17
  |
9 |   const n = try fetch(text);
  |                 ^^^^^^^^^^^ the `Result` is there once this is awaited
  |
help: wait for it first
  |
9 |   const n = try await fetch(text);
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_cleanup_called_by_hand_says_the_compiler_calls_it() {
    let found = messages(
        "\
class Temp {
  constructor(public path: string) {}

  [Symbol.dispose](): void {
    console.log(\"removed\", this.path);
  }
}

function main() {
  const temp = new Temp(\"mine\");
  temp[Symbol.dispose]();
}
",
    );
    let expected = "\
error[cleanup-called]: `[Symbol.dispose]` is called by the compiler, when the object is done with
  --> main.jolt:11:3
   |
11 |   temp[Symbol.dispose]();
   |   ^^^^^^^^^^^^^^^^^^^^ called here
   |
help: remove the call; to clean up earlier, declare the object in a block that ends earlier
";
    assert_eq!(found, expected);
}

// objects #classes
#[test]
fn a_cleanup_with_a_parameter_says_how_one_is_written() {
    let found = messages(
        "\
class Temp {
  [Symbol.dispose](force: boolean): void {
    console.log(force);
  }
}

function main() {
  const temp = new Temp();
  console.log(temp);
}
",
    );
    let expected = "\
error[invalid-cleanup]: `[Symbol.dispose]` cleans up one object, takes nothing and returns nothing, and this one takes a value
 --> main.jolt:2:20
  |
2 |   [Symbol.dispose](force: boolean): void {
  |                    ^^^^^ not what a cleanup has
  |
help: write it as `[Symbol.dispose](): void { ... }`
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

// objects #classes
#[test]
fn clone_of_an_object_with_a_cleanup_says_why_there_is_none() {
    let found = messages(
        "\
class Temp {
  constructor(public path: string) {}

  [Symbol.dispose](): void {
    console.log(\"removed\", this.path);
  }
}

function main() {
  const temp = new Temp(\"one\");
  const copy = temp.clone();
  console.log(copy.path);
}
",
    );
    let expected = "\
error[unknown-member]: a `Temp` has a cleanup, so it has no `clone`
  --> main.jolt:11:21
   |
11 |   const copy = temp.clone();
   |                     ^^^^^ an object with a cleanup stands for one thing, and is not copied
";
    assert_eq!(found, expected);
}

// objects #interfaces-with-methods
#[test]
fn a_missing_method_names_the_interface_that_asks_for_it() {
    let found = messages(
        "\
interface Shape {
  area(): number;
}

class Square implements Shape {
  side = 2;
}

function main() {
  console.log(new Square());
}
",
    );
    let expected = "\
error[not-implemented]: `Square` is written to implement `Shape`, and has no method `area`
 --> main.jolt:5:25
  |
2 |   area(): number;
  |   ---- `Shape` declares `area` here
 ...
5 | class Square implements Shape {
  |                         ^^^^^ `Shape` asks for the method `area`
";
    assert_eq!(found, expected);
}

// objects #interfaces-with-methods
#[test]
fn a_method_of_another_type_shows_both_declarations() {
    let found = messages(
        "\
interface Shape {
  area(): number;
}

class Square implements Shape {
  area(): string {
    return \"four\";
  }
}

function main() {
  console.log(new Square().area());
}
",
    );
    let expected = "\
error[not-implemented]: `area` of `Square` returns a `string`, and `Shape` says it returns a `number`
 --> main.jolt:6:3
  |
2 |   area(): number;
  |   ---- `Shape` declares `area` here
 ...
6 |   area(): string {
  |   ^^^^ not what `Shape` asks for
";
    assert_eq!(found, expected);
}

// objects #interfaces-with-methods
#[test]
fn a_method_that_changes_this_says_what_the_interface_needs() {
    let found = messages(
        "\
interface Counter {
  next(): number;
}

class Clicks implements Counter {
  count = 0;

  next(): number {
    this.count += 1;
    return this.count;
  }
}

function main() {
  console.log(new Clicks().next());
}
",
    );
    let expected = "\
error[not-implemented]: `next` changes `this`, and the interface it implements says it only reads it
 --> main.jolt:9:5
  |
2 |   next(): number;
  |   ---- the interface declares it here
 ...
9 |     this.count += 1;
  |     ^^^^^^^^^^ `next` changes it here
  |
help: write `mut this` in the interface
";
    assert_eq!(found, expected);
}

// objects #interfaces-with-methods
#[test]
fn a_method_that_returns_a_borrow_says_what_the_interface_needs() {
    let found = messages(
        "\
type Entry = { text: string };

interface Source {
  latest(): Entry;
}

class Kept implements Source {
  entry: Entry = { text: \"kept\" };

  latest(): Entry {
    return this.entry;
  }
}

function main() {
  console.log(new Kept().latest());
}
",
    );
    let expected = "\
error[not-implemented]: `latest` returns a borrow, and the interface it implements says it returns an object of its own
  --> main.jolt:10:3
   |
 4 |   latest(): Entry;
   |   ------ the interface declares it here
  ...
10 |   latest(): Entry {
   |   ^^^^^^ `latest` returns a borrow
   |
help: write `ref` before the result type in the interface, or return a copy
";
    assert_eq!(found, expected);
}

// objects #interfaces-with-methods
#[test]
fn a_method_written_mut_this_that_keeps_its_object_is_reported() {
    let found = messages(
        "\
class Shelf {
  held: Item? = null;
}

class Item {
  name = \"item\";

  store(mut this, shelf: Shelf): void {
    shelf.held = this;
  }
}

function main() {
  const shelf = new Shelf();
  new Item().store(shelf);
  console.log(shelf.held);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: `this` is written `mut`, so `store` borrows it, and a borrowed object cannot be kept
 --> main.jolt:9:18
  |
8 |   store(mut this, shelf: Shelf): void {
  |         --- `this` is written `mut` here
9 |     shelf.held = this;
  |                  ^^^^ kept here
  |
help: to take the object over, write `own`
  |
8 |   store(own this, shelf: Shelf): void {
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

// objects #interfaces-with-methods
#[test]
fn a_method_the_interface_does_not_name_is_reported_once() {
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

function describe(shape: Shape): number {
  return shape.perimeter();
}

function main() {
  console.log(describe(new Circle(2)));
}
",
    );
    let expected = "\
error[unknown-member]: a `Shape` has no method `perimeter`
  --> main.jolt:27:16
   |
27 |   return shape.perimeter();
   |                ^^^^^^^^^ not a method of a `Shape`
";
    assert_eq!(found, expected);
}

// objects #interfaces-with-methods
#[test]
fn a_field_moved_out_of_an_interface_value_is_reported_once() {
    let found = messages(
        "\
type Tag = { text: string };

interface Tagged {
  tag: Tag;
  size(): number;
}

class Box {
  tag: Tag = { text: \"box\" };

  size(): number {
    return 1;
  }
}

class Shelf {
  tag: Tag = { text: \"\" };
}

function strip(tagged: Tagged, shelf: Shelf): void {
  shelf.tag = tagged.tag;
  console.log(tagged.tag);
}

function main() {
  strip(new Box(), new Shelf());
}
",
    );
    let expected = "\
error[used-after-move]: `tagged` is used after `tagged.tag` moved into `shelf.tag`
  --> main.jolt:22:15
   |
21 |   shelf.tag = tagged.tag;
   |               ---------- this uses up `tagged`
22 |   console.log(tagged.tag);
   |               ^^^^^^^^^^ used after the move
   |
help: to keep `tagged`, move a copy of `tagged.tag`
   |
21 |   shelf.tag = tagged.tag.clone();
";
    assert_eq!(found, expected);
}

// objects #generics
#[test]
fn a_type_parameter_no_argument_tells_says_to_write_it() {
    let found = messages(
        "\
function none<T>(): T? {
  return null;
}

function main() {
  console.log(none());
}
",
    );
    let expected = "\
error[type-arguments]: this call does not say what `T` is
 --> main.jolt:6:15
  |
1 | function none<T>(): T? {
  |               - `T` is declared here
 ...
6 |   console.log(none());
  |               ^^^^ no argument of the call has the type `T`
  |
help: write the type after the name, as in `none<number>(...)`
";
    assert_eq!(found, expected);
}

// objects #generics
#[test]
fn arguments_of_two_types_for_one_type_parameter_name_the_first() {
    let found = messages(
        "\
function first<T>(a: T, b: T): T {
  return a;
}

function main() {
  console.log(first(1, \"two\"));
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `number`, found a `string`
 --> main.jolt:6:24
  |
1 | function first<T>(a: T, b: T): T {
  |                            - `first` takes a `number` here
 ...
6 |   console.log(first(1, \"two\"));
  |                        ^^^^^ this is a `string`
";
    assert_eq!(found, expected);
}

// objects #generics
#[test]
fn a_field_of_a_type_parameter_is_reported_in_the_function() {
    let found = messages(
        "\
function name<T>(value: T): string {
  return value.name;
}

function main() {
  console.log(name({ name: \"ann\" }));
}
",
    );
    let expected = "\
error[unknown-member]: a `T` has no field `name`
 --> main.jolt:2:16
  |
2 |   return value.name;
  |                ^^^^ not a field of a `T`
";
    assert_eq!(found, expected);
}

// objects #generics
#[test]
fn a_wrong_count_of_type_arguments_says_how_many() {
    let found = messages(
        "\
function identity<T>(value: T): T {
  return value;
}

function main() {
  console.log(identity<number, string>(1));
}
",
    );
    let expected = "\
error[type-arguments]: `identity` takes 1 type argument, and 2 are given
 --> main.jolt:6:24
  |
6 |   console.log(identity<number, string>(1));
  |                        ^^^^^^^^^^^^^^ one for each type parameter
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

// objects #generics
#[test]
fn a_generic_class_of_another_type_is_named_with_its_types() {
    let found = messages(
        "\
class Box<T> {
  constructor(public value: T) {}

  get(): T {
    return this.value;
  }

  set(mut this, value: T): void {
    this.value = value;
  }
}

function main() {
  const box: Box<string> = new Box(1);
  console.log(box);
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `Box<string>`, found a `Box<number>`
  --> main.jolt:14:28
   |
14 |   const box: Box<string> = new Box(1);
   |              ----------- `box` is declared as a `Box<string>`
   |                            ^^^^^^^^^^ this is a `Box<number>`
";
    assert_eq!(found, expected);
}

// objects #generics
#[test]
fn new_that_does_not_say_a_type_parameter_says_how_to_write_it() {
    let found = messages(
        "\
class Empty<T> {
  count = 0;
}

function main() {
  const empty = new Empty();
  console.log(empty.count);
}
",
    );
    let expected = "\
error[type-arguments]: this call does not say what `T` is
 --> main.jolt:6:21
  |
1 | class Empty<T> {
  |             - `T` is declared here
 ...
6 |   const empty = new Empty();
  |                     ^^^^^ no argument of the call has the type `T`
  |
help: write the type after the name, as in `new Empty<number>(...)`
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

// projects #modules
#[test]
fn a_function_that_would_stop_while_working_out_a_constant_names_the_place() {
    let found = messages(
        "\
function square(n: i8): i8 {
  return n * n;
}

const SQUARE: i8 = square(100);

function main() {
  console.log(SQUARE);
}
",
    );
    let expected = "\
error[constant-fails]: the value of `SQUARE` cannot be worked out: 10000 does not fit an `i8`
 --> main.jolt:2:10
  |
2 |   return n * n;
  |          ^^^^^ the program would stop here
 ...
5 | const SQUARE: i8 = square(100);
  |       ------ worked out for `SQUARE`
";
    assert_eq!(found, expected);
}

// projects #modules
#[test]
fn a_constant_whose_code_does_not_end_says_so() {
    let found = messages(
        "\
function forever(n: number): number {
  let i = n;
  while (true) {
    i += 1;
  }
  return i;
}

const NEVER = forever(1);

function main() {
  console.log(NEVER);
}
",
    );
    let expected = "\
error[constant-fails]: the value of `NEVER` cannot be worked out: the code does not come to an end
 --> main.jolt:4:10
  |
4 |     i += 1;
  |          ^ still running here after ten million steps
 ...
9 | const NEVER = forever(1);
  |       ----- worked out for `NEVER`
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn an_array_with_no_elements_and_no_type_says_where_to_write_it() {
    let found = messages(
        "\
function main() {
  const names = [];
  console.log(names);
}
",
    );
    let expected = "\
error[variable-needs-type]: an array with no elements does not say what it holds
 --> main.jolt:2:17
  |
2 |   const names = [];
  |                 ^^ the type of its elements is not known here
  |
help: write the type where the array goes, as in `const names: string[] = []`
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn an_array_changed_inside_its_loop_names_the_loop_variable() {
    let found = messages(
        "\
type User = { name: string };

function main() {
  const users: User[] = [{ name: \"ann\" }];
  for (const user of users) {
    console.log(user.name);
    users.push({ name: \"more\" });
  }
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `users[…]` is changed while `user` borrows it
 --> main.jolt:7:5
  |
5 |   for (const user of users) {
  |                      ----- `user` borrows `users[…]` here
  |                      ----- `user` is used here
 ...
7 |     users.push({ name: \"more\" });
  |     ^^^^^^^^^^ changed here
  |
help: to keep `user` apart from `users[…]`, declare it with a copy
  |
5 |   for (const user of users.clone()) {
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn an_object_taken_out_of_an_array_uses_the_array_up() {
    let found = messages(
        "\
type User = { name: string };

class Shelf {
  held: User = { name: \"\" };
}

function main() {
  const users: User[] = [{ name: \"ann\" }];
  const shelf = new Shelf();
  shelf.held = users[0];
  console.log(users);
}
",
    );
    let expected = "\
error[used-after-move]: `users` is used after `users[…]` moved into `shelf.held`
  --> main.jolt:11:15
   |
10 |   shelf.held = users[0];
   |                -------- this uses up `users`
11 |   console.log(users);
   |               ^^^^^ used after the move
   |
help: to keep `users`, move a copy of `users[…]`
   |
10 |   shelf.held = users[0].clone();
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn elements_of_two_types_name_what_the_array_holds() {
    let found = messages(
        "\
function main() {
  const mixed = [1, \"two\"];
  console.log(mixed);
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `number`, found a `string`
 --> main.jolt:2:21
  |
2 |   const mixed = [1, \"two\"];
  |                  - the array holds a `number`
  |                     ^^^^^ this is a `string`
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn the_length_of_a_string_is_no_field() {
    let found = messages(
        "\
function main() {
  const text = \"héllo\";
  console.log(text.length);
}
",
    );
    let expected = "\
error[unknown-member]: a string has no `length`
 --> main.jolt:3:20
  |
3 |   console.log(text.length);
  |                    ^^^^^^ not a field of a string
  |
help: `byteLength` is the number of bytes; to count the characters, go through them with `for...of`
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_string_is_not_indexed() {
    let found = messages(
        "\
function main() {
  const text = \"héllo\";
  console.log(text[1]);
}
",
    );
    let expected = "\
error[invalid-operand]: a character of a string is not read by its number
 --> main.jolt:3:15
  |
3 |   console.log(text[1]);
  |               ^^^^^^^ a string is not indexed
  |
help: `for...of` goes through the characters, and `first(n)` gives the first `n` of them
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_pattern_in_the_text_replace_puts_in() {
    let found = messages(
        "\
function main() {
  const text = \"a-b\";
  console.log(text.replace(\"-\", \"[$&]\"));
}
",
    );
    let expected = "\
error[pattern-in-replacement]: `replace` puts in `$&` as it is, and no text takes its place
 --> main.jolt:3:35
  |
3 |   console.log(text.replace(\"-\", \"[$&]\"));
  |                                   ^^ written as it is
  |
help: join the text you mean into the replacement with `${}`, between backticks
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn two_dollars_in_the_text_replace_all_puts_in() {
    let found = messages(
        "\
function main() {
  const price = \"5 EUR\";
  console.log(price.replaceAll(\"EUR\", \"$$\"));
}
",
    );
    let expected = "\
error[pattern-in-replacement]: `replaceAll` puts in `$$` as it is, and no text takes its place
 --> main.jolt:3:40
  |
3 |   console.log(price.replaceAll(\"EUR\", \"$$\"));
  |                                        ^^ written as it is
  |
help: write one `$`: `replaceAll` puts in each `$` of the text
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_pattern_joined_into_the_text_replace_puts_in() {
    let found = messages(
        "\
function main() {
  const text = \"a-b\";
  console.log(text.replace(\"-\", \"$\" + \"'\"));
}
",
    );
    let expected = "\
error[pattern-in-replacement]: `replace` puts in `$'` as it is, and no text takes its place
 --> main.jolt:3:33
  |
3 |   console.log(text.replace(\"-\", \"$\" + \"'\"));
  |                                 ^^^^^^^^^ joined, this text holds it
  |
help: join the text you mean into the replacement with `${}`, between backticks
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_method_of_a_string_takes_a_string() {
    let found = messages(
        "\
function main() {
  const text = \"route 66\";
  console.log(text.includes(66));
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `string`, found a `number`
 --> main.jolt:3:29
  |
3 |   console.log(text.includes(66));
  |                    -------- `includes` takes a `string` here
  |                             ^^ this is a `number`
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_method_of_a_string_is_passed_too_much() {
    let found = messages(
        "\
function main() {
  const text = \"--a--\";
  console.log(text.trim(\"-\"));
}
",
    );
    let expected = "\
error[wrong-argument-count]: `trim` takes 0 arguments, and 1 is given
 --> main.jolt:3:25
  |
3 |   console.log(text.trim(\"-\"));
  |                         ^^^ `trim` does not take this
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_method_of_a_string_is_passed_too_little() {
    let found = messages(
        "\
function main() {
  const text = \"7\";
  console.log(text.padStart());
}
",
    );
    let expected = "\
error[wrong-argument-count]: `padStart` takes 1 or 2 arguments, and 0 are given
 --> main.jolt:3:29
  |
3 |   console.log(text.padStart());
  |                             ^ 1 argument is missing
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_string_has_no_such_method() {
    let found = messages(
        "\
function main() {
  const text = \"abc\";
  console.log(text.reversed());
}
",
    );
    let expected = "\
error[unknown-member]: a string has no method `reversed`
 --> main.jolt:3:20
  |
3 |   console.log(text.reversed());
  |                    ^^^^^^^^ not a method of a string
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn join_of_an_array_of_objects() {
    let found = messages(
        "\
function main() {
  const points = [{ x: 1 }, { x: 2 }];
  console.log(points.join(\", \"));
}
",
    );
    let expected = "\
error[invalid-operand]: `join` takes an array of strings, numbers or `boolean`s, and this is a `{ x: number }[]`
 --> main.jolt:3:22
  |
3 |   console.log(points.join(\", \"));
  |                      ^^^^ the elements have no text
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_number_is_no_position() {
    let found = messages(
        "\
function main() {
  const text = \"héllo\";
  console.log(text.slice(1));
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `StringPos`, found a `number`
 --> main.jolt:3:26
  |
3 |   console.log(text.slice(1));
  |                    ----- `slice` takes a `StringPos` here
  |                          ^ this is a `number`
  |
help: a position in a string is not a number: `indexOf` gives one, and so do `start`, `end`, `next` and `prev`
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_position_takes_no_arithmetic() {
    let found = messages(
        "\
function main() {
  const text = \"héllo\";
  const second = text.start + 1;
  console.log(text.slice(second));
}
",
    );
    let expected = "\
error[invalid-operand]: `+` works on numbers, and this is a `StringPos`
 --> main.jolt:3:18
  |
3 |   const second = text.start + 1;
  |                  ^^^^^^^^^^ this is a `StringPos`
  |
help: `next` and `prev` move a position by one character, as in `text.next(at)`
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_position_has_no_text_to_print() {
    let found = messages(
        "\
function main() {
  const text = \"héllo\";
  console.log(text.indexOf(\"l\"));
}
",
    );
    let expected = "\
error[invalid-operand]: a position in a string has no text, and this is a `StringPos?`
 --> main.jolt:3:15
  |
3 |   console.log(text.indexOf(\"l\"));
  |               ^^^^^^^^^^^^^^^^^ this is a `StringPos?`
  |
help: `slice` gives the text from a position on, as in `text.slice(at)`
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_position_has_no_text_to_join() {
    let found = messages(
        "\
function main() {
  const text = \"héllo\";
  console.log(`ends at ${text.end}`);
}
",
    );
    let expected = "\
error[invalid-operand]: a `${}` takes a string, a number or a `boolean`, and this is a `StringPos`
 --> main.jolt:3:26
  |
3 |   console.log(`ends at ${text.end}`);
  |                          ^^^^^^^^ this is a `StringPos`
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_position_is_compared_with_a_number() {
    let found = messages(
        "\
function main() {
  const text = \"héllo\";
  console.log(text.end > 3);
}
",
    );
    let expected = "\
error[type-mismatch]: `>` compares two positions in a string, and these are a `StringPos` and a `number`
 --> main.jolt:3:26
  |
3 |   console.log(text.end > 3);
  |               -------- this is a `StringPos`
  |                          ^ this is a `number`
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_position_that_may_be_null() {
    let found = messages(
        "\
function main() {
  const text = \"key=value\";
  const at = text.indexOf(\"=\");
  console.log(text.slice(at));
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `StringPos`, found a `StringPos?`
 --> main.jolt:4:26
  |
4 |   console.log(text.slice(at));
  |                    ----- `slice` takes a `StringPos` here
  |                          ^^ this is a `StringPos?`
  |
help: check it against `null` first, or give a value to use in its place with `??`
";
    assert_eq!(found, expected);
}

// types #strings
#[test]
fn a_string_has_no_substring() {
    let found = messages(
        "\
function main() {
  const text = \"héllo\";
  console.log(text.substring(1, 3));
}
",
    );
    let expected = "\
error[unknown-member]: a string has no method `substring`
 --> main.jolt:3:20
  |
3 |   console.log(text.substring(1, 3));
  |                    ^^^^^^^^^ not a method of a string
  |
help: `slice` gives a part of a string, between two positions in it
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn string_takes_a_value_with_a_text() {
    let found = messages(
        "\
function main() {
  const point = { x: 1 };
  console.log(String(point));
}
",
    );
    let expected = "\
error[invalid-operand]: `String` takes a string, a number or a `boolean`, and this is an object `{ x: number }`
 --> main.jolt:3:22
  |
3 |   console.log(String(point));
  |                      ^^^^^ this is an object `{ x: number }`
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn a_boolean_has_no_to_fixed() {
    let found = messages(
        "\
function main() {
  const done = true;
  console.log(done.toFixed(2));
}
",
    );
    let expected = "\
error[unknown-member]: a `boolean` has no method `toFixed`
 --> main.jolt:3:20
  |
3 |   console.log(done.toFixed(2));
  |                    ^^^^^^^ not a method of a `boolean`
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn number_has_no_such_part() {
    let found = messages(
        "\
function main() {
  console.log(Number.isOdd(3));
}
",
    );
    let expected = "\
error[unknown-member]: `Number` has no `isOdd`
 --> main.jolt:2:22
  |
2 |   console.log(Number.isOdd(3));
  |                      ^^^^^ not a part of `Number`
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn math_has_no_such_function() {
    let found = messages(
        "\
function main() {
  console.log(Math.double(2));
}
",
    );
    let expected = "\
error[unknown-member]: `Math` has no `double`
 --> main.jolt:2:20
  |
2 |   console.log(Math.double(2));
  |                    ^^^^^^ not a part of `Math`
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn math_max_takes_a_number_or_more() {
    let found = messages(
        "\
function main() {
  console.log(Math.max());
}
",
    );
    let expected = "\
error[wrong-argument-count]: `max` takes one number or more, and none is given
 --> main.jolt:2:15
  |
2 |   console.log(Math.max());
  |               ^^^^^^^^^^ no number to work with
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn a_function_of_math_takes_a_number() {
    let found = messages(
        "\
function main() {
  console.log(Math.floor(\"2.5\"));
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `number`, found a `string`
 --> main.jolt:2:26
  |
2 |   console.log(Math.floor(\"2.5\"));
  |                    ----- `floor` takes a `number` here
  |                          ^^^^^ this is a `string`
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn sort_of_numbers_needs_a_function() {
    let found = messages(
        "\
function main() {
  const numbers = [10, 9, 1];
  numbers.sort();
  console.log(numbers);
}
",
    );
    let expected = "\
error[wrong-argument-count]: `sort` with no function that compares puts strings in order, and this is a `number[]`
 --> main.jolt:3:11
  |
3 |   numbers.sort();
  |           ^^^^ what comes first is not said
  |
help: pass a function that compares two elements, as in `sort((a, b) => a - b)` for numbers
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn a_search_is_compared_with_minus_one() {
    let found = messages(
        "\
function main() {
  const numbers = [5, 3, 8];
  if (numbers.indexOf(3) === -1) {
    console.log(\"none\");
  }
}
",
    );
    let expected = "\
error[type-mismatch]: a search that finds nothing gives `null`, not `-1`
 --> main.jolt:3:30
  |
3 |   if (numbers.indexOf(3) === -1) {
  |       ------------------ this is an `isize?`
  |                              ^^ never what the search gives
  |
help: compare it with `null`
  |
3 |   if (numbers.indexOf(3) === null) {
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn a_kept_search_is_compared_with_minus_one() {
    let found = messages(
        "\
function main() {
  const text = \"key=value\";
  const at = text.indexOf(\"=\");
  if (at !== -1) {
    console.log(\"found\");
  }
}
",
    );
    let expected = "\
error[type-mismatch]: a search that finds nothing gives `null`, not `-1`
 --> main.jolt:4:14
  |
4 |   if (at !== -1) {
  |       -- this is a `StringPos?`
  |              ^^ never what the search gives
  |
help: compare it with `null`
  |
4 |   if (at !== null) {
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn concat_takes_arrays() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2];
  console.log(numbers.concat(3));
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `number[]`, found a `number`
 --> main.jolt:3:30
  |
3 |   console.log(numbers.concat(3));
  |                       ------ `concat` takes a `number[]` here
  |                              ^ this is a `number`
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn includes_takes_an_element() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  console.log(numbers.includes(\"2\"));
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `number`, found a `string`
 --> main.jolt:3:32
  |
3 |   console.log(numbers.includes(\"2\"));
  |                       -------- `includes` takes a `number` here
  |                                ^^^ this is a `string`
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_function_passed_to_for_each_keeps_its_element() {
    let found = messages(
        "\
type User = { name: string };

function main() {
  const users: User[] = [{ name: \"ann\" }];
  const saved: User[] = [];
  users.forEach((user) => {
    saved.push(user);
  });
  console.log(saved.length);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: the function is lent `user`, and a borrowed object cannot be kept
 --> main.jolt:7:16
  |
7 |     saved.push(user);
  |                ^^^^ kept here
  |
help: keep a copy of it
  |
7 |     saved.push(user.clone());
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_function_passed_to_for_each_changes_the_array() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  numbers.forEach((n) => {
    numbers.push(n);
  });
  console.log(numbers.length);
}
",
    );
    let expected = "\
error[passed-twice]: `forEach` uses `numbers` itself and is passed a function that uses `numbers` itself, and that function changes it
 --> main.jolt:3:19
  |
3 |   numbers.forEach((n) => {
  |                   ^^^^^^^^ passed with this function
4 |     numbers.push(n);
  |     ------- the function uses `numbers` here
  |     ------------ the function changes it here
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn for_each_changes_an_array_with_a_borrowed_element() {
    let found = messages(
        "\
type User = { name: string; age: number };

function main() {
  const users: User[] = [{ name: \"ann\", age: 30 }];
  const first = users[0];
  users.forEach((user) => {
    user.age += 1;
  });
  console.log(first.age);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `forEach` changes `users`, while `first` borrows `users[…]`
 --> main.jolt:6:3
  |
5 |   const first = users[0];
  |                 -------- `first` borrows `users[…]` here
6 |   users.forEach((user) => {
  |   ^^^^^ the method is called on it here
 ...
9 |   console.log(first.age);
  |               --------- `first` is used here
  |
help: to keep `first` apart from `users[…]`, declare it with a copy
  |
5 |   const first = users[0].clone();
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn filter_takes_a_function_that_gives_a_boolean() {
    let found = messages(
        "\
function main() {
  const numbers = [0, 1, 2];
  console.log(numbers.filter((n) => n).count());
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `(number, number) => boolean`, found a `(number) => number`
 --> main.jolt:3:30
  |
3 |   console.log(numbers.filter((n) => n).count());
  |                              ^^^^^^^^ this gives a `number`, and the call needs a `boolean`
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn for_each_takes_a_function() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  numbers.forEach();
}
",
    );
    let expected = "\
error[wrong-argument-count]: `forEach` takes 1 argument, and 0 are given
 --> main.jolt:3:19
  |
3 |   numbers.forEach();
  |                   ^ 1 argument is missing
";
    assert_eq!(found, expected);
}

// projects #the-standard-library
#[test]
fn a_name_the_library_does_not_export() {
    let found = messages(
        "\
import { readFolder } from \"std/fs\";

function main() {
  console.log(1);
}
",
    );
    let expected = "\
error[unknown-name]: `std/fs` has no `readFolder`
 --> main.jolt:1:10
  |
1 | import { readFolder } from \"std/fs\";
  |          ^^^^^^^^^^ not exported by `std/fs`
";
    assert_eq!(found, expected);
}

// projects #the-standard-library
#[test]
fn a_library_function_that_is_not_imported() {
    let found = messages(
        "\
function main() {
  const read = readText(\"notes.txt\");
  console.log(read.ok);
}
",
    );
    let expected = "\
error[unknown-name]: `readText` is not declared
 --> main.jolt:2:16
  |
2 |   const read = readText(\"notes.txt\");
  |                ^^^^^^^^ no variable, function or import has this name here
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_map_made_with_no_types() {
    let found = messages(
        "\
function main() {
  const counts = new Map();
  console.log(counts.size);
}
",
    );
    let expected = "\
error[type-arguments]: this call does not say what `K` is
 --> main.jolt:2:22
  |
2 |   const counts = new Map();
  |                      ^^^ no argument of the call has the type `K`
  |
help: write the type after the name, as in `new Map<number>(...)`
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_map_takes_keys_of_its_type() {
    let found = messages(
        "\
function main() {
  const ages = new Map<string, number>();
  ages.set(1, 30);
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `string`, found a `number`
 --> main.jolt:3:12
  |
3 |   ages.set(1, 30);
  |            ^ this is a `number`
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_set_takes_values_of_its_type() {
    let found = messages(
        "\
function main() {
  const names = new Set<string>();
  names.add(1);
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `string`, found a `number`
 --> main.jolt:3:13
  |
3 |   names.add(1);
  |             ^ this is a `number`
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn number_is_not_called_to_read_text() {
    let found = messages(
        "\
function main() {
  console.log(Number(\"12.5\"));
}
",
    );
    let expected = "\
error[not-a-function]: `Number` does not make a number from a value
 --> main.jolt:2:15
  |
2 |   console.log(Number(\"12.5\"));
  |               ^^^^^^ called here
  |
help: `number.parse(text)` gives a `number?`, which is `null` where the text is not a number: check it, or give a value to use in its place with `??`
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn parse_int_is_no_name() {
    let found = messages(
        "\
function main() {
  console.log(parseInt(\"42\"));
}
",
    );
    let expected = "\
error[unknown-name]: `parseInt` is not declared
 --> main.jolt:2:15
  |
2 |   console.log(parseInt(\"42\"));
  |               ^^^^^^^^ no variable, function or import has this name here
  |
help: `i32.parse(text)` gives an `i32?`, which is `null` where the text is not a whole number: check it, or give a value to use in its place with `??`
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn parse_float_is_no_name() {
    let found = messages(
        "\
function main() {
  console.log(parseFloat(\"4.2\"));
}
",
    );
    let expected = "\
error[unknown-name]: `parseFloat` is not declared
 --> main.jolt:2:15
  |
2 |   console.log(parseFloat(\"4.2\"));
  |               ^^^^^^^^^^ no variable, function or import has this name here
  |
help: `number.parse(text)` gives a `number?`, which is `null` where the text is not a number: check it, or give a value to use in its place with `??`
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn what_parse_gives_is_checked_first() {
    let found = messages(
        "\
function main() {
  const count: number = number.parse(\"5\");
  console.log(count);
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `number`, found a `number?`
 --> main.jolt:2:25
  |
2 |   const count: number = number.parse(\"5\");
  |                ------ `count` is declared as a `number`
  |                         ^^^^^^^^^^^^^^^^^ this is a `number?`
  |
help: check it against `null` first, or give a value to use in its place with `??`
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn a_number_type_is_no_value() {
    let found = messages(
        "\
function main() {
  console.log(i32);
}
",
    );
    let expected = "\
error[invalid-operand]: `i32` is a type, and a value is needed here
 --> main.jolt:2:15
  |
2 |   console.log(i32);
  |               ^^^ this is not a value
  |
help: `i32.parse(text)` is a call that gives a value: the number a string writes, or `null`
";
    assert_eq!(found, expected);
}

// projects #the-program-entry
#[test]
fn process_is_no_name() {
    let found = messages(
        "\
function main() {
  console.log(process.argv.length);
}
",
    );
    let expected = "\
error[unknown-name]: `process` is not declared
 --> main.jolt:2:15
  |
2 |   console.log(process.argv.length);
  |               ^^^^^^^ no variable, function or import has this name here
  |
help: what the system gives a program comes from `std/os`: `import { args, env, exit } from \"std/os\"`, then `args()` for the arguments, `env(name)` for a variable of the environment and `exit(code)` to end the program
";
    assert_eq!(found, expected);
}

// projects #the-program-entry
#[test]
fn exit_takes_a_number() {
    let found = messages(
        "\
import { exit } from \"std/os\";

function main() {
  exit(\"done\");
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `number`, found a `string`
 --> main.jolt:4:8
  |
4 |   exit(\"done\");
  |        ^^^^^^ this is a `string`
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn nan_is_no_name_on_its_own() {
    let found = messages(
        "\
function main() {
  const missing = NaN;
  console.log(missing);
}
",
    );
    let expected = "\
error[unknown-name]: `NaN` is not declared
 --> main.jolt:2:19
  |
2 |   const missing = NaN;
  |                   ^^^ no variable, function or import has this name here
  |
help: the value that is no number is `Number.NaN`, and `Number.isNaN(n)` says whether `n` is it
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn infinity_is_no_name_on_its_own() {
    let found = messages(
        "\
function main() {
  let lowest = 0;
  lowest = -Infinity;
  console.log(lowest);
}
",
    );
    let expected = "\
error[unknown-name]: `Infinity` is not declared
 --> main.jolt:3:13
  |
3 |   lowest = -Infinity;
  |             ^^^^^^^^ no variable, function or import has this name here
  |
help: the number above every other is `Number.POSITIVE_INFINITY`, and the one below every other is `Number.NEGATIVE_INFINITY`
";
    assert_eq!(found, expected);
}

// types #numbers
#[test]
fn math_has_no_random() {
    let found = messages(
        "\
function main() {
  const chance = Math.random();
  console.log(chance < 2);
}
",
    );
    let expected = "\
error[unknown-member]: `Math` has no `random`
 --> main.jolt:2:23
  |
2 |   const chance = Math.random();
  |                       ^^^^^^ not a part of `Math`
  |
help: a random number comes from `std/random`: `import { random } from \"std/random\"`, then `random()` gives a `number` from 0 up to 1
";
    assert_eq!(found, expected);
}

// projects #the-standard-library
#[test]
fn read_file_is_not_in_the_file_module() {
    let found = messages(
        "\
import { readFile } from \"std/fs\";

function main() {
  const read = readFile(\"notes.txt\");
  console.log(read.ok);
}
",
    );
    let expected = "\
error[unknown-name]: `std/fs` has no `readFile`
 --> main.jolt:1:10
  |
1 | import { readFile } from \"std/fs\";
  |          ^^^^^^^^ not exported by `std/fs`
  |
help: `readText(path)` gives the whole of a file as text, a `Result<string, IoError>`, and waits for it: import `readText`
";
    assert_eq!(found, expected);
}

// projects #the-standard-library
#[test]
fn write_file_is_not_in_the_file_module() {
    let found = messages(
        "\
import { writeFile } from \"std/fs\";

function main() {
  const written = writeFile(\"notes.txt\", \"text\");
  console.log(written.ok);
}
",
    );
    let expected = "\
error[unknown-name]: `std/fs` has no `writeFile`
 --> main.jolt:1:10
  |
1 | import { writeFile } from \"std/fs\";
  |          ^^^^^^^^^ not exported by `std/fs`
  |
help: `writeText(path, text)` makes a file hold a text, gives a `Result<void, IoError>`, and waits for it: import `writeText`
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
fn an_element_of_a_view_is_not_given_a_value() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  const tail = numbers.slice(1);
  tail[0] = 99;
  console.log(numbers);
}
",
    );
    let expected = "\
error[not-assignable]: an element of a view cannot be given a new value
 --> main.jolt:4:3
  |
4 |   tail[0] = 99;
  |   ^^^^^^^ a view does not write to the array it is a part of
  |
help: `tail.clone()` gives an array of its own to change, and a `mut` view writes to the array
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_view_has_no_method_that_changes() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  const tail = numbers.slice(1);
  tail.push(4);
  console.log(numbers);
}
",
    );
    let expected = "\
error[unknown-member]: a `View<number>` has no `push`
 --> main.jolt:4:8
  |
4 |   tail.push(4);
  |        ^^^^ a view has `length`, `[i]`, `for...of`, `slice`, `clone` and the methods of an array that only read
  |
help: a view does not change how many elements its array has: call it on the array, or on an array of its own that `.clone()` gives
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_view_is_not_given_to_a_let() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  let tail = numbers.slice(1);
  console.log(tail.length);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: a view borrows the array it is a part of, and cannot be stored
 --> main.jolt:3:14
  |
3 |   let tail = numbers.slice(1);
  |              ^^^^^^^^^^^^^^^^ a view is held by a `const` or a parameter
  |
help: `.clone()` gives an array of the same elements to keep
  |
3 |   let tail = numbers.slice(1).clone();
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_view_is_not_returned_as_an_array() {
    let found = messages(
        "\
function tail(numbers: number[]): number[] {
  return numbers.slice(1);
}

function main() {
  console.log(tail([1, 2, 3]));
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: a view borrows the array it is a part of, and cannot be kept
 --> main.jolt:2:10
  |
2 |   return numbers.slice(1);
  |          ^^^^^^^^^^^^^^^^ a view is held by a `const` or a parameter
  |
help: `.clone()` gives an array of the same elements to keep
  |
2 |   return numbers.slice(1).clone();
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_field_is_not_declared_as_a_view() {
    let found = messages(
        "\
type Page = { rows: View<number> };

function main() {
  console.log(1);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: a view borrows the array it is a part of, and cannot be stored or returned
 --> main.jolt:1:21
  |
1 | type Page = { rows: View<number> };
  |                     ^^^^^^^^^^^^ a view is the type of a `const` or a parameter alone
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_view_of_an_array_with_no_name_is_not_kept() {
    let found = messages(
        "\
function load(): number[] {
  return [1, 2, 3];
}

function main() {
  const top = load().slice(0, 2);
  console.log(top.length);
}
",
    );
    let expected = "\
error[view-of-unnamed-array]: the array this is a view of has no name, and is gone when the statement ends
 --> main.jolt:6:15
  |
6 |   const top = load().slice(0, 2);
  |               ^^^^^^ nothing holds this array after the statement
  |
help: give the array a name of its own first, with a `const` on the line above, or keep a copy of the part with `.clone()`
  |
6 |   const top = load().slice(0, 2).clone();
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn an_array_does_not_grow_in_an_argument_after_a_view_of_it() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  console.log(numbers.slice(1), numbers.push(4));
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `numbers[…]` is changed while `slice(…)` borrows `numbers`
 --> main.jolt:3:33
  |
3 |   console.log(numbers.slice(1), numbers.push(4));
  |               ---------------- `slice(…)` borrows `numbers` here
  |                                 ^^^^^^^^^^^^ changed here
  |
help: to keep `slice(…)` apart from `numbers`, use a copy of it
  |
3 |   console.log(numbers.slice(1).clone(), numbers.push(4));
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

// types #a-part-of-an-array-is-a-view
#[test]
fn a_mut_parameter_is_given_a_mut_view() {
    let found = messages(
        "\
function clear(mut part: View<number>) {
  part[0] = 0;
}

function main() {
  const numbers = [1, 2, 3];
  const tail = numbers.slice(1);
  clear(tail);
  clear(numbers);
}
",
    );
    let expected = "\
error[type-mismatch]: expected a `mut` view, found a `View<number>`
 --> main.jolt:8:9
  |
8 |   clear(tail);
  |         ^^^^ what takes this writes to the array through it
  |
help: put `mut` where the view is made, as in `mut numbers.slice(1, 3)`

error[type-mismatch]: expected a `mut` view, found a `number[]`
 --> main.jolt:9:9
  |
9 |   clear(numbers);
  |         ^^^^^^^ what takes this writes to the array through it
  |
help: put `mut` in front of the array, which gives a `mut` view of all of it
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn mut_does_not_go_in_front_of_a_view_made_without_it() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  const tail = numbers.slice(1);
  const writer = mut tail;
  console.log(writer.length);
}
",
    );
    let expected = "\
error[invalid-operand]: `mut` goes in front of what makes a view, and this view is made already
 --> main.jolt:4:18
  |
4 |   const writer = mut tail;
  |                  ^^^^^^^^ a view made without `mut` stays one
  |
help: put `mut` where the view is made, as in `mut numbers.slice(1, 3)`
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn reverse_is_a_method_of_a_mut_view() {
    let found = messages(
        "\
function main() {
  const numbers = [3, 1, 2];
  const tail = numbers.slice(1);
  tail.reverse();
  console.log(numbers);
}
",
    );
    let expected = "\
error[unknown-member]: a `View<number>` has no `reverse`
 --> main.jolt:4:8
  |
4 |   tail.reverse();
  |        ^^^^^^^ a view has `length`, `[i]`, `for...of`, `slice`, `clone` and the methods of an array that only read
  |
help: `reverse` moves the elements of the array, which a `mut` view does: put `mut` where the view is made, as in `mut numbers.slice(1, 3)`
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_view_of_an_array_a_function_made_is_not_returned() {
    let found = messages(
        "\
function made(): View<number> {
  const own = [1, 2, 3];
  return own.slice(1);
}

function main() {
  console.log(made());
}
",
    );
    let expected = "\
error[view-outlives-array]: this view is of an array that is gone when the function returns
 --> main.jolt:3:10
  |
3 |   return own.slice(1);
  |          ^^^^^^^^^^^^ the function was not passed the array this is a view of
  |
help: return the array itself, or a copy of the part with `.clone()`, and write the result type as an array
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn an_array_does_not_grow_while_a_returned_view_is_in_use() {
    let found = messages(
        "\
function tail(numbers: number[]): View<number> {
  return numbers.slice(1);
}

function main() {
  const numbers = [1, 2, 3];
  const rest = tail(numbers);
  numbers.push(4);
  console.log(rest);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `numbers[…]` is changed while `rest` borrows from `numbers`
 --> main.jolt:8:3
  |
7 |   const rest = tail(numbers);
  |                ------------- `rest` borrows from `numbers` here
8 |   numbers.push(4);
  |   ^^^^^^^^^^^^ changed here
9 |   console.log(rest);
  |               ---- `rest` is used here
  |
help: to keep `rest` apart from `numbers`, declare it with a copy
  |
7 |   const rest = tail(numbers).clone();
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_map_is_not_changed_while_a_view_of_its_keys_is_in_use() {
    let found = messages(
        "\
function main() {
  const scores = new Map<string, number>();
  scores.set(\"ann\", 3);
  const names = scores.keys();
  scores.set(\"ben\", 5);
  console.log(names);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `set` changes `scores`, while `names` borrows from `scores`
 --> main.jolt:5:3
  |
4 |   const names = scores.keys();
  |                 ------------- `names` borrows from `scores` here
5 |   scores.set(\"ben\", 5);
  |   ^^^^^^ the method is called on it here
6 |   console.log(names);
  |               ----- `names` is used here
  |
help: to keep `names` apart from `scores`, declare it with a copy
  |
4 |   const names = scores.keys().clone();
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn the_keys_of_a_map_with_no_name_are_not_kept() {
    let found = messages(
        "\
function main() {
  const names = new Map<string, number>().keys();
  console.log(names.length);
}
",
    );
    let expected = "\
error[view-of-unnamed-array]: the value this is a view of has no name, and is gone when the statement ends
 --> main.jolt:2:17
  |
2 |   const names = new Map<string, number>().keys();
  |                 ^^^^^^^^^^^^^^^^^^^^^^^^^ nothing holds this value after the statement
  |
help: give the value a name of its own first, with a `const` on the line above, or keep a copy of what the view shows with `.clone()`
  |
2 |   const names = new Map<string, number>().keys().clone();
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn an_array_does_not_grow_while_a_found_object_is_named() {
    let found = messages(
        "\
type User = { name: string; age: number };

function main() {
  const users: User[] = [{ name: \"ann\", age: 30 }];
  const ann = users.find((user) => user.name === \"ann\");
  users.push({ name: \"ben\", age: 17 });
  console.log(ann);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `users[…]` is changed while `ann` borrows from `users`
 --> main.jolt:6:3
  |
5 |   const ann = users.find((user) => user.name === \"ann\");
  |               ----------------------------------------- `ann` borrows from `users` here
6 |   users.push({ name: \"ben\", age: 17 });
  |   ^^^^^^^^^^ changed here
7 |   console.log(ann);
  |               --- `ann` is used here
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_found_object_is_not_stored() {
    let found = messages(
        "\
type User = { name: string; age: number };

type Team = { lead: User? };

function main() {
  const users: User[] = [{ name: \"ann\", age: 30 }];
  const team: Team = { lead: null };
  team.lead = users.find((user) => user.age > 0);
  console.log(team);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: what `find` returns is borrowed, and a borrowed object cannot be kept
 --> main.jolt:8:15
  |
8 |   team.lead = users.find((user) => user.age > 0);
  |               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ this would move it here
  |
help: keep a copy of it, where there is one
  |
8 |   team.lead = users.find((user) => user.age > 0)?.clone();
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn an_object_at_a_number_is_not_put_in_another_array() {
    let found = messages(
        "\
type User = { name: string; age: number };

function main() {
  const users: User[] = [{ name: \"ann\", age: 30 }];
  const kept: User[] = [];
  kept.push(users.at(0)!);
  console.log(kept);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: what `at` returns is borrowed, and a borrowed object cannot be kept
 --> main.jolt:6:13
  |
6 |   kept.push(users.at(0)!);
  |             ^^^^^^^^^^^^ this would move it here
  |
help: keep a copy of it
  |
6 |   kept.push(users.at(0)!.clone());
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn an_array_a_view_is_of_is_not_replaced() {
    let found = messages(
        "\
function main() {
  const grid = [[1, 2], [3]];
  const row = grid[0].slice(1);
  grid[0] = [9];
  console.log(row);
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `grid[…]` is changed while `row` borrows it
 --> main.jolt:4:3
  |
3 |   const row = grid[0].slice(1);
  |               ---------------- `row` borrows `grid[…]` here
4 |   grid[0] = [9];
  |   ^^^^^^^ changed here
5 |   console.log(row);
  |               --- `row` is used here
  |
help: to keep `row` apart from `grid[…]`, declare it with a copy
  |
3 |   const row = grid[0].slice(1).clone();
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_lazy_view_has_no_length() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  const big = numbers.filter((n) => n > 1);
  console.log(big.length);
}
",
    );
    let expected = "\
error[unknown-member]: a lazy view has no `length`
 --> main.jolt:4:19
  |
4 |   console.log(big.length);
  |                   ^^^^^^ which elements it picks is not known before it is gone through
  |
help: `count()` gives how many it picks, and `clone()` an array of them, which has a `length`, `[i]` and every method of an array
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_lazy_view_is_not_filtered_again() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  console.log(numbers.filter((n) => n > 1).filter((n) => n > 2).count());
}
",
    );
    let expected = "\
error[invalid-operand]: a lazy view is not filtered again
 --> main.jolt:3:44
  |
3 |   console.log(numbers.filter((n) => n > 1).filter((n) => n > 2).count());
  |                                            ^^^^^^ the view this is called on already picks with a function
  |
help: put both tests in the one function, as in `filter((x) => first(x) && second(x))`
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_lazy_view_is_not_printed() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  console.log(numbers.filter((n) => n > 1));
}
",
    );
    let expected = "\
error[invalid-operand]: a lazy view is not printed
 --> main.jolt:3:15
  |
3 |   console.log(numbers.filter((n) => n > 1));
  |               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^ which elements it picks is not known before it is gone through
  |
help: `.clone()` gives an array of the elements it picks, which is printed
  |
3 |   console.log(numbers.filter((n) => n > 1).clone());
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_lazy_view_is_not_returned_as_an_array() {
    let found = messages(
        "\
function big(numbers: number[]): number[] {
  return numbers.filter((n) => n > 1);
}

function main() {
  console.log(big([1, 2, 3]));
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: a view borrows the array it is a part of, and cannot be kept
 --> main.jolt:2:10
  |
2 |   return numbers.filter((n) => n > 1);
  |          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^ a view is held by a `const` or a parameter
  |
help: `.clone()` gives an array of the same elements to keep
  |
2 |   return numbers.filter((n) => n > 1).clone();
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_const_holds_a_lazy_view_of_a_named_view() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  const big = numbers.slice(1).filter((n) => n > 1);
  console.log(big.count());
}
",
    );
    let expected = "\
error[view-of-unnamed-array]: the view this lazy view picks from has no name, and a `const` holds a lazy view of one that has
 --> main.jolt:3:15
  |
3 |   const big = numbers.slice(1).filter((n) => n > 1);
  |               ^^^^^^^^^^^^^^^^ made here, and gone through later
  |
help: give the view a name of its own first, with a `const` on the line above
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn the_function_of_a_lazy_view_does_not_grow_the_array() {
    let found = messages(
        "\
function main() {
  const numbers = [1, 2, 3];
  const all = numbers.filter((n) => {
    numbers.push(n);
    return true;
  });
  console.log(all.count());
}
",
    );
    let expected = "\
error[passed-twice]: `all` and `numbers` name one object: `countPicked` uses `all` itself and is passed a function that uses `numbers` itself, and that function changes one
 --> main.jolt:3:30
  |
3 |   const all = numbers.filter((n) => {
  |                              ^^^^^^^^ passed with this function
4 |     numbers.push(n);
  |     ------- the function uses `numbers` here
  |     ------------ the function changes it here
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_view_cannot_be_what_a_type_parameter_stands_for() {
    let found = messages(
        "\
function same<T>(value: T): T {
  return value;
}

function main() {
  const numbers = [1, 2, 3];
  console.log(same(numbers.slice(1)).length);
}
",
    );
    let expected = "\
error[type-arguments]: `T` cannot stand for a view, and this call gives it a `View<number>`
 --> main.jolt:7:15
  |
7 |   console.log(same(numbers.slice(1)).length);
  |               ^^^^ `T` would be a `View<number>` here
  |
help: a view borrows its array, and a value of the type `T` can be kept: `.clone()` gives an array of the same elements to pass
";
    assert_eq!(found, expected);
}

// projects #tests
#[test]
fn the_argument_of_a_check_changes_what_expect_borrows() {
    let found = messages(
        "\
import { expect } from \"std/test\";

type User = { name: string };

function renamed(user: User): User {
  user.name = \"ben\";
  return { name: \"ann\" };
}

function main() {
  const user: User = { name: \"ann\" };
  expect(user).toEqual(renamed(user));
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `user` is passed to `renamed`, which changes it, while `expect(…)` borrows from `user`
  --> main.jolt:12:32
   |
12 |   expect(user).toEqual(renamed(user));
   |   ------------ `expect(…)` borrows from `user` here
   |                                ^^^^ passed here
   |
help: to keep `expect(…)` apart from `user`, use a copy of it
   |
12 |   expect(user).clone().toEqual(renamed(user));
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_named_object_moves_into_the_array_it_is_written_in() {
    let found = messages(
        "\
type User = { name: string };

function main() {
  const ann: User = { name: \"ann\" };
  const users = [ann];
  console.log(ann.name, users.length);
}
",
    );
    let expected = "\
error[used-after-move]: `ann` is used after it moved into a new array
 --> main.jolt:6:15
  |
5 |   const users = [ann];
  |                  --- `ann` moves here
6 |   console.log(ann.name, users.length);
  |               ^^^^^^^^ used after the move
  |
help: to keep `ann`, move a copy of it
  |
5 |   const users = [ann.clone()];
";
    assert_eq!(found, expected);
}

// objects #equality
#[test]
fn an_array_of_functions_is_not_compared() {
    let found = messages(
        "\
function main() {
  const steps = [() => 1, () => 2];
  console.log(steps === steps);
}
",
    );
    let expected = "\
error[invalid-operand]: a value that holds a function cannot be compared, and this is a `(() => number)[]`
 --> main.jolt:3:15
  |
3 |   console.log(steps === steps);
  |               ^^^^^ this is a `(() => number)[]`
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn sort_gives_nothing_back_on_an_array_with_a_name() {
    let found = messages(
        "\
function main() {
  const numbers = [3, 1, 2];
  const sorted = numbers.sort((a, b) => a - b);
  console.log(sorted);
}
",
    );
    let expected = "\
error[no-value]: `sort` changes `numbers` itself and gives nothing back
 --> main.jolt:3:18
  |
3 |   const sorted = numbers.sort((a, b) => a - b);
  |                  ^^^^^^^^^^^^ no new array is made here
  |
help: call `numbers.sort(...)` in a statement of its own and use `numbers` after it, or change a copy: `numbers.clone().sort(...)` gives the copy on
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn spread_puts_in_elements_of_the_type_the_array_holds() {
    let found = messages(
        "\
function main() {
  const names = [\"ann\"];
  const numbers = [1, ...names];
  console.log(numbers);
}
",
    );
    let expected = "\
error[type-mismatch]: the array holds a `number`, and `...` puts in elements that are each a `string`
 --> main.jolt:3:26
  |
3 |   const numbers = [1, ...names];
  |                    - the array holds a `number`
  |                          ^^^^^ its elements are each a `string`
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

// types #arrays-map-and-set
#[test]
fn a_key_is_not_changed_by_the_function_passed_to_for_each() {
    let found = messages(
        "\
type Point = { x: number; y: number };

function main() {
  const names = new Map<Point, string>();
  names.set({ x: 1, y: 2 }, \"home\");
  names.forEach((name, point) => {
    point.x = 9;
    console.log(name);
  });
}
",
    );
    let expected = "\
error[key-changed]: a key is changed while its `Map` or `Set` holds it
 --> main.jolt:6:17
  |
6 |   names.forEach((name, point) => {
  |                 ^^^^^^^^^^^^^^^^^^ this function is handed each key where the collection keeps it
7 |     point.x = 9;
  |     ------- the key is changed here
  |
help: a collection finds a key by what it holds, so a key that changes is lost in it: take the key out with `delete`, and put the changed one in
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_map_is_not_changed_in_a_loop_through_it() {
    let found = messages(
        "\
function main() {
  const ages = new Map<string, number>();
  ages.set(\"ann\", 30);
  for (const [name, age] of ages) {
    ages.set(name + \"!\", age);
  }
}
",
    );
    let expected = "\
error[borrowed-while-changed]: `set` changes `ages`, while `name` borrows `ages[key]`
 --> main.jolt:5:5
  |
4 |   for (const [name, age] of ages) {
  |                             ---- `name` borrows `ages[key]` here
5 |     ages.set(name + \"!\", age);
  |     ^^^^ the method is called on it here
  |              ---- `name` is used here
  |
help: to keep `name` apart from `ages[key]`, declare it with a copy
  |
4 |   for (const [name, age] of ages.clone()) {
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_map_is_gone_through_with_two_names() {
    let found = messages(
        "\
function main() {
  const ages = new Map<string, number>();
  for (const entry of ages) {
    console.log(entry);
  }
}
",
    );
    let expected = "\
error[invalid-operand]: a `Map` is gone through with a name for the key and one for the value
 --> main.jolt:3:14
  |
3 |   for (const entry of ages) {
  |              ^^^^^ not what the loop gives each time round
  |
help: write both names between `[` and `]`, as in `for (const [key, value] of ages)`
";
    assert_eq!(found, expected);
}

// types #arrays-map-and-set
#[test]
fn a_map_has_no_entries() {
    let found = messages(
        "\
function main() {
  const ages = new Map<string, number>();
  console.log(ages.entries());
}
",
    );
    let expected = "\
error[unknown-member]: a `Map<string, number>` has no method `entries`
 --> main.jolt:3:20
  |
3 |   console.log(ages.entries());
  |                    ^^^^^^^ not a method of a `Map<string, number>`
  |
help: a `Map` is gone through itself, with a name for the key and one for the value: `for (const [key, value] of map)`
";
    assert_eq!(found, expected);
}

// projects #modules
#[test]
fn an_import_names_a_file_that_is_there() {
    let found = messages(
        "\
import { nothing } from \"./nowhere\";

function main() {
  console.log(nothing());
}
",
    );
    let expected = "\
error[unknown-module]: there is no file `nowhere.jolt` to import from
 --> main.jolt:1:1
  |
1 | import { nothing } from \"./nowhere\";
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ `./nowhere` names the file `nowhere.jolt`
";
    assert_eq!(found, expected);
}

// objects #built-in-interfaces
#[test]
fn equal_needs_a_type_parameter_that_extends_equatable() {
    let found = messages(
        "\
function same<T>(first: T, second: T): boolean {
  return first === second;
}

function main() {
  console.log(same(1, 1));
}
",
    );
    let expected = "\
error[invalid-operand]: `===` needs values that can be compared, and nothing says a `T` can
 --> main.jolt:2:10
  |
2 |   return first === second;
  |          ^^^^^ this is a `T`
  |
help: write the type parameter as `T extends Equatable`, and the function is used only with types that can
";
    assert_eq!(found, expected);
}

// objects #built-in-interfaces
#[test]
fn comparable_is_met_by_numbers_and_strings() {
    let found = messages(
        "\
type User = { name: string };

function larger<T extends Comparable>(first: T, second: T): boolean {
  return first > second;
}

function main() {
  const ann: User = { name: \"ann\" };
  console.log(larger(ann, ann));
}
",
    );
    let expected = "\
error[type-mismatch]: `T` of `larger` extends `Comparable`, and this uses it with a `User`
 --> main.jolt:9:15
  |
9 |   console.log(larger(ann, ann));
  |               ^^^^^^ `T` is `User` here
  |
help: `User` is no number and no string, which `<` and `>` put in order
";
    assert_eq!(found, expected);
}

// objects #built-in-interfaces
#[test]
fn the_key_of_a_map_is_hashable() {
    let found = messages(
        "\
function index<T>(items: View<T>): number {
  const places = new Map<T, number>();
  return places.size + items.length;
}

function main() {
  console.log(index([1]));
}
",
    );
    let expected = "\
error[type-mismatch]: `K` of `Map` extends `Hashable`, and this uses it with a `T`
 --> main.jolt:2:22
  |
2 |   const places = new Map<T, number>();
  |                      ^^^ `K` is `T` here
  |
help: `T` is a type parameter that extends nothing
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_view_passed_to_a_task_that_goes_on() {
    let found = messages(
        "\
import { sleep } from \"std/time\";

async function total(values: View<number>): Promise<number> {
  await sleep(1);
  let sum = 0;
  for (const value of values) {
    sum += value;
  }
  return sum;
}

async function main() {
  const numbers = [1, 2, 3];
  const part = numbers.slice(1);
  const waiting = total(part);
  console.log(await waiting);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: a view borrows the array it is a part of, and cannot move into a task
  --> main.jolt:15:25
   |
15 |   const waiting = total(part);
   |                   ----- no `await` stands before this call, so its task keeps what it is passed
   |                         ^^^^ the task would keep this view
   |
help: `.clone()` gives the task an array of the same elements to keep, and with `await` before the call the task borrows the view
   |
15 |   const waiting = total(part.clone());
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_view_used_by_a_kept_function() {
    let found = messages(
        "\
function make(): () => number {
  const numbers = [1, 2, 3];
  const part = numbers.slice(1);
  return () => part[0] + part.length;
}

function main() {
  const sum = make();
  console.log(sum());
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: a view borrows the array it is a part of, and cannot be kept by a function
 --> main.jolt:4:16
  |
4 |   return () => part[0] + part.length;
  |          --------------------------- the function is kept here, past the array
  |                ^^^^ `part` is a view, and the function would keep it
  |
help: `.clone()` gives an array of the same elements, which the function keeps: declare `part` with it
  |
3 |   const part = numbers.slice(1).clone();
";
    assert_eq!(found, expected);
}

// types #a-part-of-an-array-is-a-view
#[test]
fn a_view_used_by_a_task_that_goes_on() {
    let found = messages(
        "\
function start(): Promise<number> {
  const numbers = [1, 2, 3];
  const part = numbers.slice(1);
  return spawn(() => part[0] + part.length);
}

async function main() {
  console.log(await start());
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: a view borrows the array it is a part of, and cannot move into a task
 --> main.jolt:4:22
  |
4 |   return spawn(() => part[0] + part.length);
  |                --------------------------- no `await` stands before this call, so its task keeps what the function uses
  |                      ^^^^ `part` is a view, and the task would keep it
  |
help: `.clone()` gives an array of the same elements, which the function keeps: declare `part` with it
  |
3 |   const part = numbers.slice(1).clone();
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

// concurrency #B
#[test]
fn a_variable_changed_by_one_of_two_spawned_functions() {
    let found = messages(
        "\
async function main() {
  let done = 0;
  await Promise.all([
    spawn(() => {
      done += 1;
    }),
    spawn(() => {
      console.log(done);
    }),
  ]);
}
",
    );
    let expected = "\
error[changed-by-tasks]: `done` is changed by a task while another task that runs at the same time uses it
 --> main.jolt:4:11
  |
4 |     spawn(() => {
  |           ^^^^^^^ the task of the function passed to `spawn` changes `done`
5 |       done += 1;
  |       ---- the function passed to `spawn` changes it here
 ...
7 |     spawn(() => {
  |           ------- the task of the function passed to `spawn` uses it at the same time
  |
help: tasks that are waited for together may read the same thing, and none of them may change or keep it: wait for the task that changes `done` on its own, with an `await` of its own
";
    assert_eq!(found, expected);
}

// concurrency #B
#[test]
fn an_object_kept_by_one_of_two_tasks() {
    let found = messages(
        "\
import { sleep } from \"std/time\";

type User = { name: string; tags: string[] };

async function keep(user: User): Promise<User> {
  await sleep(1);
  return user;
}

async function copy(user: User): Promise<User> {
  await sleep(1);
  return user.clone();
}

async function main() {
  const ann: User = { name: \"ann\", tags: [] };
  console.log(await Promise.all([copy(ann), keep(ann)]));
}
",
    );
    let expected = "\
error[changed-by-tasks]: `ann` is kept by a task while another task that runs at the same time uses it
  --> main.jolt:17:50
   |
 7 |   return user;
   |          ---- `keep` keeps it here
  ...
17 |   console.log(await Promise.all([copy(ann), keep(ann)]));
   |                                       --- the task of `copy` uses it at the same time
   |                                                  ^^^ the task of `keep` keeps `ann`
   |
help: tasks that are waited for together may read the same thing, and none of them may change or keep it: wait for the task that keeps `ann` on its own, with an `await` of its own
";
    assert_eq!(found, expected);
}

// concurrency #starting-tasks
#[test]
fn promises_of_two_types_waited_for_together() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

async function name(): Promise<string> {
  return \"ann\";
}

async function main() {
  console.log(await Promise.all([double(1), name()]));
}
",
    );
    let expected = "\
error[type-mismatch]: `Promise.all` waits for promises of one type, and this is a `Promise<string>`
  --> main.jolt:10:45
   |
10 |   console.log(await Promise.all([double(1), name()]));
   |                                  --------- the first is a `Promise<number>`
   |                                             ^^^^^^ expected a `Promise<number>`
";
    assert_eq!(found, expected);
}

// concurrency #tasks-cannot-outlive-their-owner
#[test]
fn an_array_of_promises_never_awaited() {
    let found = messages(
        "\
async function double(n: number): Promise<number> {
  return n * 2;
}

async function main() {
  const tasks = [double(1), double(2)];
  console.log(tasks.length);
}
",
    );
    let expected = "\
error[unused-promise]: `tasks` is never awaited or kept, so its tasks would be cancelled
 --> main.jolt:6:9
  |
6 |   const tasks = [double(1), double(2)];
  |         ^^^^^ `tasks` holds promises from here
  |
help: wait for them with a function of `Promise`, as in `await Promise.all(...)`, on every way through the code
";
    assert_eq!(found, expected);
}

// concurrency #B
#[test]
fn an_object_changed_by_the_tasks_of_a_map() {
    let found = messages(
        "\
import { sleep } from \"std/time\";

type User = { name: string; visits: number };
type Client = { host: string; sent: number };

async function upload(client: Client, user: User): Promise<string> {
  await sleep(1);
  client.sent += 1;
  return client.host + \"/\" + user.name;
}

async function main() {
  const client: Client = { host: \"h\", sent: 0 };
  const users: User[] = [{ name: \"a\", visits: 3 }];
  console.log(await Promise.all(users.map((user) => upload(client, user))));
}
",
    );
    let expected = "\
error[changed-by-tasks]: `client` is changed by a task while another task that runs at the same time uses it
  --> main.jolt:15:60
   |
 8 |   client.sent += 1;
   |   ----------- `upload` changes it here
  ...
15 |   console.log(await Promise.all(users.map((user) => upload(client, user))));
   |                                                            ^^^^^^ the task of `upload` changes `client`
   |
help: tasks that are waited for together may read the same thing, and none of them may change or keep it: wait for the task that changes `client` on its own, with an `await` of its own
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
fn a_channel_of_a_value_that_may_be_null() {
    let found = messages(
        "\
type Job = { name: string };

async function main() {
  const jobs = new Channel<Job?>(2);
  jobs.close();
}
",
    );
    let expected = "\
error[type-arguments]: a channel cannot send a value that may be `null`, and this is a `Job?`
 --> main.jolt:4:28
  |
4 |   const jobs = new Channel<Job?>(2);
  |                            ^^^^ `receive` gives `null` once the channel is closed and empty
  |
help: send an object that holds the value, or a `Result`, which is never `null`
";
    assert_eq!(found, expected);
}

// concurrency #two-ways-for-tasks-to-exchange-data
#[test]
fn a_channel_printed() {
    let found = messages(
        "\
async function main() {
  const words = new Channel<string>(1);
  console.log(words);
}
",
    );
    let expected = "\
error[invalid-operand]: a channel cannot be printed, and this is a `Channel<string>`
 --> main.jolt:3:15
  |
3 |   console.log(words);
  |               ^^^^^ this is a `Channel<string>`
  |
help: a channel is a handle to a queue: `receive` gives the values in it
";
    assert_eq!(found, expected);
}

// concurrency #two-ways-for-tasks-to-exchange-data
#[test]
fn a_borrow_leaves_the_lock_of_a_shared_object() {
    let found = messages(
        "\
type Config = { name: string; tags: string[] };

function main() {
  const cfg = new Shared({ name: \"c\", tags: [\"t\"] });
  const tags = cfg.read((c) => c.tags);
  console.log(tags);
}
",
    );
    let expected = "\
error[moved-out-of-borrow]: this is borrowed from the shared object, and a borrow cannot leave the lock
 --> main.jolt:5:32
  |
5 |   const tags = cfg.read((c) => c.tags);
  |                                ^^^^^^ it would be reached after the lock is given back
  |
help: return a copy of it, which the caller owns
  |
5 |   const tags = cfg.read((c) => c.tags.clone());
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

// concurrency #two-ways-for-tasks-to-exchange-data
#[test]
fn a_function_passed_to_update_that_waits() {
    let found = messages(
        "\
type Config = { depth: number };

async function main() {
  const cfg = new Shared({ depth: 1 });
  cfg.update(async (c) => {
    c.depth += 1;
  });
}
",
    );
    let expected = "\
error[invalid-operand]: the function `update` is passed cannot wait, and this one is `async`
 --> main.jolt:5:14
  |
5 |   cfg.update(async (c) => {
  |              ^^^^^^^^^^^^^^ the object is locked while this function runs
  |
help: copy what is needed out of the object, and `await` after the call
";
    assert_eq!(found, expected);
}

// concurrency #keeping-a-changing-set-of-tasks
#[test]
fn a_task_that_gives_a_value_added_to_a_group() {
    let found = messages(
        "\
async function count(): Promise<number> {
  return 1;
}

async function main() {
  const tasks = new TaskGroup();
  tasks.add(count());
  await tasks.join();
}
",
    );
    let expected = "\
error[type-mismatch]: a `TaskGroup` keeps tasks that give nothing, and this is a `Promise<number>`
 --> main.jolt:7:13
  |
7 |   tasks.add(count());
  |             ^^^^^^^ this is a `Promise<number>`
  |
help: what the task gives is never taken: have it deal with its value, or its error, itself, and give nothing
";
    assert_eq!(found, expected);
}
