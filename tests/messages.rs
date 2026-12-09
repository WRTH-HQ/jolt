//! The text of whole compiler messages.

use std::path::Path;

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
