//! The layout that `jolt fmt` gives a file. Each test gives a file and the
//! same file as the formatter must leave it.

use std::fs;
use std::path::{Path, PathBuf};

use jolt::diagnostic::ErrorName;
use jolt::format::{self, FormatError};
use jolt::parser;
use jolt::source::SourceFile;

fn format(text: &str) -> Result<String, FormatError> {
    let source =
        SourceFile::new("formatting.jolt".to_owned(), text.to_owned()).expect("a test is small");
    format::format(&source)
}

#[track_caller]
fn assert_formats(text: &str, expected: &str) {
    let formatted = format(text).expect("the file can be formatted");
    assert_eq!(formatted, expected);
    let again = format(&formatted).expect("a formatted file can be formatted");
    assert_eq!(again, formatted, "formatting a formatted file changed it");
}

#[track_caller]
fn assert_unchanged(text: &str) {
    assert_formats(text, text);
}

// projects #formatting
#[test]
fn statements_end_with_a_semicolon() {
    assert_formats(
        "let a=1\nconst b = a+2\nf(a,b)\n",
        "let a = 1;\nconst b = a + 2;\nf(a, b);\n",
    );
}

// projects #formatting
#[test]
fn levels_are_indented_by_two_spaces() {
    assert_formats(
        "function f(){if(a){b()}else{c()}}\n",
        "function f() {\n  if (a) {\n    b();\n  } else {\n    c();\n  }\n}\n",
    );
}

// projects #formatting
#[test]
fn a_list_that_fits_stays_on_its_line() {
    assert_formats(
        "f(\n  a,\n  b,\n);\nconst xs = [\n  1,\n  2,\n];\n",
        "f(a, b);\nconst xs = [1, 2];\n",
    );
}

// projects #formatting
#[test]
fn a_list_that_does_not_fit_gets_one_item_per_line() {
    assert_formats(
        "const result = computeTheTotal(firstArgumentName, secondArgumentName, thirdArgumentName);\n",
        "const result = computeTheTotal(\n  firstArgumentName,\n  secondArgumentName,\n  \
         thirdArgumentName,\n);\n",
    );
}

// projects #formatting
#[test]
fn an_object_that_starts_on_a_new_line_stays_one_field_per_line() {
    assert_unchanged("const p = {\n  x: 1,\n  y: 2,\n};\n");
    assert_formats(
        "const p = { x: 1,\n  y: 2 };\n",
        "const p = { x: 1, y: 2 };\n",
    );
}

// projects #formatting
#[test]
fn members_are_one_per_line() {
    assert_formats(
        "enum Color { Red, Green }\ninterface Shape { area(): number; name: string }\n",
        "enum Color {\n  Red,\n  Green,\n}\ninterface Shape {\n  area(): number;\n  name: string;\n}\n",
    );
    assert_formats(
        "class Counter { private count = 0; bump(): void { this.count += 1 } }\n",
        "class Counter {\n  private count = 0;\n  bump(): void {\n    this.count += 1;\n  }\n}\n",
    );
}

// projects #formatting
#[test]
fn the_type_an_enum_is_stored_as_follows_its_name() {
    assert_formats(
        "enum   Level :u8{Low,Mid=5}\n",
        "enum Level: u8 {\n  Low,\n  Mid = 5,\n}\n",
    );
}

// projects #formatting
#[test]
fn one_blank_line_is_kept() {
    assert_formats("a();\n\n\n\nb();\nc();\n", "a();\n\nb();\nc();\n");
}

// projects #formatting
#[test]
fn strings_and_numbers_are_written_as_they_were() {
    assert_unchanged("const a = 'one' + \"two\" + `three ${ 3 }` + 0xFF + 1_000;\n");
}

// projects #formatting
#[test]
fn brackets_that_change_nothing_are_removed() {
    assert_formats("const a = (b) + ((c * d));\n", "const a = b + c * d;\n");
    assert_formats("const a = (b + c) + d;\n", "const a = b + c + d;\n");
}

// projects #formatting
#[test]
fn brackets_that_change_the_reading_are_kept() {
    assert_unchanged("const a = (b + c) * d;\n");
    assert_unchanged("const a = b - (c - d);\n");
    assert_unchanged("const a = (b ** c) ** d;\n");
    assert_unchanged("const a = -(-b);\n");
    assert_unchanged("const a = (b as T) | c;\n");
    assert_unchanged("const a = (f() catch (e) => 0) + 1;\n");
    assert_unchanged("const a = b as (T?);\n");
    assert_unchanged("let a: (A | B)?;\n");
    assert_unchanged("const f = () => ({ a: 1 });\n");
}

// projects #formatting
#[test]
fn brackets_are_added_where_a_line_is_easy_to_misread() {
    assert_formats(
        "const a = b - c as usize;\n",
        "const a = (b - c) as usize;\n",
    );
    assert_formats("const a = b && c || d;\n", "const a = (b && c) || d;\n");
    assert_unchanged("const a = (-b) ** c;\n");
}

// projects #formatting
#[test]
fn a_comment_on_its_own_line_stays_above_the_same_code() {
    assert_unchanged("// first\na();\n\n// second\nb();\n");
    assert_formats(
        "function f() {\n      // inside\n  a()\n  // last\n}\n",
        "function f() {\n  // inside\n  a();\n  // last\n}\n",
    );
}

// projects #formatting
#[test]
fn a_comment_at_the_end_of_a_line_stays_there() {
    assert_formats(
        "a()      // one\nb(); /* two */\n",
        "a(); // one\nb(); /* two */\n",
    );
    assert_formats(
        "f(\n  a, // first\n  b\n)\n",
        "f(\n  a, // first\n  b,\n);\n",
    );
}

// projects #formatting
#[test]
fn a_comment_inside_an_expression_is_reported() {
    let Err(FormatError::Comment(diagnostic)) = format("const a = b + /* why */ c;\n") else {
        panic!("the file was formatted");
    };
    assert_eq!(diagnostic.name, ErrorName::CommentNotKept);
}

// projects #formatting
#[test]
fn a_file_with_syntax_errors_is_not_formatted() {
    assert!(matches!(
        format("const = 1;\n"),
        Err(FormatError::Syntax(_))
    ));
}

// projects #formatting
#[test]
fn a_long_condition_breaks_at_its_operators() {
    assert_formats(
        "if (theFirstConditionIsTrue && theSecondConditionIsAlsoTrue && theThirdOneHoldsAsWell) {}\n",
        "if (\n  theFirstConditionIsTrue &&\n  theSecondConditionIsAlsoTrue &&\n  \
         theThirdOneHoldsAsWell\n) {}\n",
    );
}

// projects #formatting
#[test]
fn a_long_chain_of_calls_gets_one_call_per_line() {
    assert_formats(
        "const names = users.filter((user) => user.active).map((user) => user.name).sort(byName);\n",
        "const names = users\n  .filter((user) => user.active)\n  .map((user) => user.name)\n  \
         .sort(byName);\n",
    );
}

// projects #formatting
#[test]
fn a_function_as_last_argument_stays_on_the_line_of_the_call() {
    assert_unchanged("items.forEach((item) => {\n  save(item);\n});\n");
}

// projects #formatting
#[test]
fn a_long_union_gets_one_member_per_line() {
    assert_formats(
        "type Event = \"connection-opened\" | \"connection-closed\" | \"message-received\" | \"timeout\";\n",
        "type Event =\n  | \"connection-opened\"\n  | \"connection-closed\"\n  | \
         \"message-received\"\n  | \"timeout\";\n",
    );
}

/// Every test program that is free of syntax errors can be formatted, and
/// formatting it twice gives what formatting it once gives.
// projects #commands
#[test]
fn blocks_thousands_deep_are_laid_out() {
    let text = format!("{}f();\n{}", "{\n".repeat(2000), "}\n".repeat(2000));
    let formatted = format(&text).expect("the file can be formatted");
    assert_eq!(formatted.lines().count(), 4001);
}

// projects #formatting
#[test]
fn a_layout_nested_too_deep_leaves_the_file_as_it_is() {
    let text = format!("const a = {}b;\n", "- ".repeat(1500));
    assert!(matches!(format(&text), Err(FormatError::TooDeep)));
}

// projects #formatting
#[test]
fn test_programs_can_be_formatted() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    let mut files = Vec::new();
    collect_programs(&root, &mut files);
    let mut formatted_count = 0;
    for file in files {
        let text = fs::read_to_string(&file).expect("a test program can be read");
        let source = SourceFile::new(file.display().to_string(), text).expect("a test is small");
        if !parser::parse(&source).diagnostics.is_empty() {
            continue;
        }
        let formatted = format::format(&source)
            .unwrap_or_else(|error| panic!("{} is not formatted: {error:?}", file.display()));
        let again = format(&formatted).expect("a formatted file can be formatted");
        assert_eq!(
            again,
            formatted,
            "{} changes when formatted twice",
            file.display()
        );
        formatted_count += 1;
    }
    assert!(
        formatted_count > 0,
        "no test program without syntax errors was found"
    );
}

fn collect_programs(directory: &Path, files: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(directory).expect("the tests directory can be read");
    for entry in entries {
        let path = entry.expect("a directory entry can be read").path();
        if path.is_dir() {
            collect_programs(&path, files);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "jolt")
        {
            files.push(path);
        }
    }
}
