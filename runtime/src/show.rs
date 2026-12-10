//! The text `console.log` writes for a value that is more than a number
//! or a string: `{ name: "ada", age: 36 }`, `[1, 2, 3]`,
//! `Map { "a" => 1 }`, `Ok(4)`. A value is written the way it is written
//! in code, all of it, on one line.
//!
//! The compiler opens an object with [`jolt_shown_open`], names each field
//! with [`jolt_shown_field`] before it adds the field's value, and closes
//! the object with [`jolt_shown_close`]. Arrays, collections and the two
//! sides of a `Result` are opened and closed the same way. A value is
//! added by one of the `jolt_shown_add_` functions, or is opened in turn.
// objects #printing

use std::fmt::Write;

use crate::number;
use crate::string;

/// A value that is being written, with the values around it.
#[derive(Default)]
pub struct Shown {
    /// What is open, outermost first.
    open: Vec<Open>,
    /// The text so far.
    text: String,
    /// The name of the class of the object that is opened next.
    class: String,
}

/// One of the values that is open.
struct Open {
    /// What ends it: `}`, `]` or `)`.
    close: char,
    /// Whether it has a space inside its brackets, as `{ a: 1 }` has and
    /// `[1]` has not.
    is_spaced: bool,
    /// How many values it holds so far.
    count: usize,
    /// Whether what comes next is the value of a field just named, or
    /// the value an arrow points at: no comma goes in front of it.
    is_joined: bool,
}

impl Shown {
    /// Writes what goes between the value before and the one that comes
    /// next, in whatever is open.
    fn next(&mut self) {
        let Some(open) = self.open.last_mut() else {
            return;
        };
        if open.is_joined {
            open.is_joined = false;
            return;
        }
        match (open.count, open.is_spaced) {
            (0, true) => self.text.push(' '),
            (0, false) => {}
            _ => self.text.push_str(", "),
        }
        open.count += 1;
    }

    /// Writes `between` in place of what would go before the value that
    /// comes next, so that value belongs to the one before it.
    fn join(&mut self, between: &str) {
        self.text.push_str(between);
        if let Some(open) = self.open.last_mut() {
            open.is_joined = true;
        }
    }

    fn add(&mut self, value: &str) {
        self.next();
        self.text.push_str(value);
    }

    /// Starts a value that `start` opens and `close` ends.
    fn open(&mut self, start: &str, close: char, is_spaced: bool) {
        self.next();
        self.text.push_str(start);
        self.open.push(Open {
            close,
            is_spaced,
            count: 0,
            is_joined: false,
        });
    }

    fn close(&mut self) {
        let Some(open) = self.open.pop() else {
            return;
        };
        if open.is_spaced && open.count > 0 {
            self.text.push(' ');
        }
        self.text.push(open.close);
    }
}

/// A field's name as it is written: as it is when it is a plain word, and
/// as a string when it is not.
fn name_text(name: &str) -> String {
    let mut letters = name.chars();
    let starts_plain = letters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_');
    if starts_plain && letters.all(|letter| letter.is_ascii_alphanumeric() || letter == '_') {
        name.to_owned()
    } else {
        quoted(name)
    }
}

/// A string as it is written inside a value: between `"`, with what would
/// end it or cannot be seen written as an escape.
fn quoted(value: &str) -> String {
    let mut text = String::with_capacity(value.len() + 2);
    text.push('"');
    for character in value.chars() {
        match character {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\t' => text.push_str("\\t"),
            '\r' => text.push_str("\\r"),
            hidden if hidden.is_control() => {
                let _ = write!(text, "\\u{{{:x}}}", u32::from(hidden));
            }
            seen => text.push(seen),
        }
    }
    text.push('"');
    text
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_shown_new() -> *mut Shown {
    Box::into_raw(Box::default())
}

/// Starts an array, as the outermost value, as the value of the field
/// just named or as an element. [`jolt_shown_close`] ends it.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_open_array(shown: *mut Shown) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).open("[", ']', false) };
}

/// Starts an object, with the name of its class in front when
/// [`jolt_shown_class`] gave one. [`jolt_shown_close`] ends it.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_open(shown: *mut Shown) {
    // SAFETY: the caller promises `shown` is live.
    let shown = unsafe { &mut *shown };
    let start = match std::mem::take(&mut shown.class) {
        class if class.is_empty() => "{".to_owned(),
        class => format!("{class} {{"),
    };
    shown.open(&start, '}', true);
}

/// Says that the object opened next is of the class called `name`.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished, and
/// `name` must point to `length` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_class(shown: *mut Shown, name: *const u8, length: usize) {
    // SAFETY: the caller promises both.
    unsafe { string::text(name, length).clone_into(&mut (*shown).class) };
}

/// Starts a `Map` or a `Set`, called `name`: `Map { ... }`.
/// [`jolt_shown_close`] ends it.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished, and
/// `name` must point to `length` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_open_collection(
    shown: *mut Shown,
    name: *const u8,
    length: usize,
) {
    // SAFETY: the caller promises both.
    unsafe { (*shown).open(&format!("{} {{", string::text(name, length)), '}', true) };
}

/// Starts one side of a `Result`, called `name`: `Ok(...)`.
/// [`jolt_shown_close`] ends it.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished, and
/// `name` must point to `length` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_open_call(shown: *mut Shown, name: *const u8, length: usize) {
    // SAFETY: the caller promises both.
    unsafe { (*shown).open(&format!("{}(", string::text(name, length)), ')', false) };
}

/// Names the field whose value is added next.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] with an object open, and
/// `name` must point to `length` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_field(shown: *mut Shown, name: *const u8, length: usize) {
    // SAFETY: the caller promises both.
    let (shown, name) = unsafe { (&mut *shown, string::text(name, length)) };
    shown.add(&format!("{}: ", name_text(name)));
    shown.join("");
}

/// Writes the arrow between a key of a `Map`, which was added last, and
/// its value, which is added next.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] with a collection open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_arrow(shown: *mut Shown) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).join(" => ") };
}

/// Ends the value opened last.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] with a value open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_close(shown: *mut Shown) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).close() };
}

/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_number(shown: *mut Shown, value: f64) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add(&number::printed(value)) };
}

/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_f32(shown: *mut Shown, value: f32) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add(&number::f32_printed(value)) };
}

/// Adds a signed integer of any size.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_integer(shown: *mut Shown, value: i64) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add(&value.to_string()) };
}

/// Adds an unsigned integer of any size.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_unsigned(shown: *mut Shown, value: u64) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add(&value.to_string()) };
}

/// `value` is 0 for `false` and 1 for `true`.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_boolean(shown: *mut Shown, value: u8) {
    let word = if value == 0 { "false" } else { "true" };
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add(word) };
}

/// Adds a string, in quotes.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished, and
/// `start` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_string(shown: *mut Shown, start: *const u8, length: usize) {
    // SAFETY: the caller promises both.
    unsafe { (*shown).add(&quoted(string::text(start, length))) };
}

/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_null(shown: *mut Shown) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add("null") };
}

/// The text of what was put together, which is given up here.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished before.
/// Nothing is open in it.
pub(crate) unsafe fn finish(shown: *mut Shown) -> String {
    // SAFETY: the caller promises `shown` is live and gives it up here.
    unsafe { Box::from_raw(shown) }.text
}

#[cfg(test)]
mod tests {
    use super::{Shown, name_text, quoted};

    // objects #printing
    #[test]
    fn a_value_is_written_as_it_is_in_code_on_one_line() {
        let mut shown = Shown::default();
        shown.open("{", '}', true);
        shown.add("name: ");
        shown.join("");
        shown.add(&quoted("ada"));
        shown.add("tags: ");
        shown.join("");
        shown.open("[", ']', false);
        shown.add("1");
        shown.add("2");
        shown.close();
        shown.add("empty: ");
        shown.join("");
        shown.open("{", '}', true);
        shown.close();
        shown.close();
        assert_eq!(shown.text, "{ name: \"ada\", tags: [1, 2], empty: {} }");
    }

    // objects #printing
    #[test]
    fn a_string_in_a_value_is_quoted_with_its_escapes() {
        assert_eq!(quoted("plain"), "\"plain\"");
        assert_eq!(quoted("it's"), "\"it's\"");
        assert_eq!(quoted("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(quoted("a\\b\nc\td\re"), "\"a\\\\b\\nc\\td\\re\"");
        assert_eq!(quoted("\u{1b}[0m\0"), "\"\\u{1b}[0m\\u{0}\"");
        assert_eq!(quoted("\u{7f}\u{9f}\u{a0}"), "\"\\u{7f}\\u{9f}\u{a0}\"");
        assert_eq!(quoted("héllo 😀"), "\"héllo 😀\"");
    }

    // objects #printing
    #[test]
    fn a_name_that_is_not_a_plain_word_is_quoted() {
        assert_eq!(name_text("name"), "name");
        assert_eq!(name_text("_private1"), "_private1");
        assert_eq!(name_text("content-type"), "\"content-type\"");
        assert_eq!(name_text("1st"), "\"1st\"");
        assert_eq!(name_text(""), "\"\"");
    }
}
