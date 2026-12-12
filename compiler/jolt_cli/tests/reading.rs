//! How a line is read when it could be read two ways. Each test gives the
//! line and the same line with brackets that spell out the reading.

use jolt::parser;
use jolt::source::SourceFile;
use jolt::syntax::Tree;

fn tree(text: &str) -> Tree {
    let source =
        SourceFile::new("reading.jolt".to_owned(), text.to_owned()).expect("a test line is small");
    let parsed = parser::parse(&source);
    let errors: Vec<String> = parsed
        .diagnostics
        .iter()
        .map(|d| d.render(&source))
        .collect();
    assert!(
        errors.is_empty(),
        "`{text}` has errors:\n{}",
        errors.join("\n")
    );
    parsed.tree
}

#[track_caller]
fn assert_same_reading(line: &str, spelled_out: &str) {
    assert!(
        tree(line).same_shape(&tree(spelled_out)),
        "`{line}` is not read as `{spelled_out}`"
    );
}

#[track_caller]
fn assert_different_reading(line: &str, other: &str) {
    assert!(
        !tree(line).same_shape(&tree(other)),
        "`{line}` is read as `{other}`"
    );
}

// types #optional
#[test]
fn optional_and_array_apply_left_to_right() {
    assert_same_reading("let ids: u64?[];", "let ids: (u64?)[];");
    assert_same_reading("let ids: u64[]?;", "let ids: (u64[])?;");
    assert_different_reading("let ids: u64?[];", "let ids: u64[]?;");
}

// types #optional
#[test]
fn optional_binds_tighter_than_union() {
    assert_same_reading("let x: A | B?;", "let x: A | (B?);");
    assert_different_reading("let x: A | B?;", "let x: (A | B)?;");
}

// types #optional
#[test]
fn optional_binds_tighter_than_arrow() {
    assert_same_reading("let done: () => void?;", "let done: () => (void?);");
    assert_different_reading("let done: () => void?;", "let done: (() => void)?;");
}

// types #not-supported
#[test]
fn question_mark_after_as_starts_a_conditional() {
    assert_same_reading("const y = x as T ? a : b;", "const y = (x as T) ? a : b;");
}

// types #not-supported
#[test]
fn less_than_after_as_is_a_comparison() {
    assert_same_reading("const y = x as T < z;", "const y = (x as T) < z;");
}

// low-level #fixed-size-arrays
#[test]
fn array_sizes_read_left_to_right() {
    assert_same_reading("let grid: u8[4][2];", "let grid: (u8[4])[2];");
    assert_different_reading("let grid: u8[4][2];", "let grid: u8[2][4];");
}

// errors #try
#[test]
fn try_covers_the_whole_call_chain() {
    assert_same_reading("const x = try f().g();", "const x = try (f().g());");
    assert_different_reading("const x = try f().g();", "const x = (try f()).g();");
}

// errors #try
#[test]
fn try_stops_at_the_next_operator() {
    assert_same_reading("const x = try a() + b();", "const x = (try a()) + b();");
    assert_different_reading("const x = try a() + b();", "const x = try (a() + b());");
}

// errors #try
#[test]
fn try_covers_await() {
    assert_same_reading(
        "const res = try await get(url);",
        "const res = try (await get(url));",
    );
}

// errors #catch
#[test]
fn catch_applies_to_the_awaited_call() {
    assert_same_reading(
        "const user = await fetchUser(id) catch guest;",
        "const user = (await fetchUser(id)) catch guest;",
    );
    assert_different_reading(
        "const user = await fetchUser(id) catch guest;",
        "const user = await (fetchUser(id) catch guest);",
    );
}

// errors #catch
#[test]
fn catch_brace_starts_a_block() {
    assert_different_reading("f() catch {};", "f() catch ({});");
}

// errors #catch
#[test]
fn catch_name_arrow_is_the_handler() {
    assert_different_reading(
        "const f = g() catch (x) => x;",
        "const f = g() catch ((x) => x);",
    );
}

// errors #catch
#[test]
fn catch_fallback_is_one_value() {
    assert_same_reading("const n = f() catch 0 + 1;", "const n = (f() catch 0) + 1;");
    assert_same_reading("const n = f() catch -1;", "const n = f() catch (-1);");
    assert_same_reading("const n = f() catch a.b;", "const n = f() catch (a.b);");
    assert_same_reading(
        "const n = f() catch await g();",
        "const n = f() catch (await g());",
    );
}

// low-level #unsafe
#[test]
fn unsafe_covers_the_whole_call_chain() {
    assert_same_reading(
        "const v = unsafe p.offset(1).read();",
        "const v = unsafe (p.offset(1).read());",
    );
}

// low-level #unsafe
#[test]
fn unsafe_stops_at_the_next_operator() {
    assert_same_reading(
        "const n = unsafe f(x) + g(y);",
        "const n = (unsafe f(x)) + g(y);",
    );
    assert_different_reading(
        "const n = unsafe f(x) + g(y);",
        "const n = unsafe (f(x) + g(y));",
    );
}
