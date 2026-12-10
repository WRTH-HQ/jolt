//! The text `console.log` writes for an object: `{ name: 'ada', age: 36 }`
//! on one line while that is short, and one field on each line when it is
//! not. It is the text Node writes for the same object.
//!
//! The compiler opens an object with [`jolt_shown_open`], names each field
//! with [`jolt_shown_field`] before it adds the field's value, and closes
//! the object with [`jolt_shown_close`]. A value is added by one of the
//! `jolt_shown_add_` functions, or is an object opened in turn.

use crate::number;
use crate::string;

/// How wide a line may get before an object is written over several.
const LINE: usize = 80;

/// A string in an object shows this many characters at most.
const LONGEST_STRING: usize = 10_000;

/// An object that is being written, with the objects around it.
#[derive(Default)]
pub struct Shown {
    /// The objects that are open, outermost first.
    open: Vec<Open>,
    /// The text of the outermost value, once it is whole.
    text: String,
}

#[derive(Default)]
struct Open {
    /// Each field so far, as `name: value`.
    fields: Vec<String>,
    /// The name of the field whose value comes next, as it is written.
    name: String,
    /// The name of the class the object is of, when it is of one. It is
    /// written before the `{`.
    class: String,
}

impl Shown {
    fn add(&mut self, value: String) {
        match self.open.last_mut() {
            Some(object) => {
                let field = format!("{}: {value}", object.name);
                object.fields.push(field);
            }
            None => self.text = value,
        }
    }

    /// How far the lines of the innermost open object's fields are
    /// indented.
    fn indentation(&self) -> usize {
        2 * self.open.len()
    }

    fn close(&mut self) {
        let object = self.open.pop().expect("an object is open");
        let text = object_text(&object.class, &object.fields, self.indentation());
        self.add(text);
    }
}

/// The length of `text` as JavaScript counts it, which is what the widths
/// here are measured in.
fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// An object with these fields, whose first line starts `indentation`
/// spaces in. `class` is the name of its class, or empty for a plain
/// object.
fn object_text(class: &str, fields: &[String], indentation: usize) -> String {
    let named = if class.is_empty() {
        String::new()
    } else {
        format!("{class} ")
    };
    if fields.is_empty() {
        return format!("{named}{{}}");
    }
    let mut width = 2 * fields.len() + indentation + 11 + length(&named);
    let fits = fields.iter().all(|field| {
        width += length(field);
        width <= LINE
    });
    if fits && fields.iter().all(|field| !field.contains('\n')) {
        return format!("{named}{{ {} }}", fields.join(", "));
    }
    let line = format!("\n{}", " ".repeat(indentation));
    let between = format!(",{line}  ");
    format!("{named}{{{line}  {}{line}}}", fields.join(&between))
}

/// A field's name as it is written: as it is when it is a plain word, and
/// as a string when it is not.
fn name_text(name: &str) -> String {
    let mut letters = name.chars();
    let starts_plain = letters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_');
    if name == "__proto__" {
        "['__proto__']".to_owned()
    } else if starts_plain && letters.all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
    {
        name.to_owned()
    } else {
        quoted(&name.encode_utf16().collect::<Vec<_>>())
    }
}

/// A string that is a field's value, written `indentation` spaces in. One
/// too long for its line is cut after each line break it holds, into
/// pieces joined by `+`.
fn string_text(value: &str, indentation: usize) -> String {
    let mut units: Vec<u16> = value.encode_utf16().collect();
    let mut left_out = String::new();
    if units.len() > LONGEST_STRING {
        let more = units.len() - LONGEST_STRING;
        let characters = if more > 1 { "characters" } else { "character" };
        left_out = format!("... {more} more {characters}");
        units.truncate(LONGEST_STRING);
    }
    if units.len() <= 16 || units.len() + indentation + 4 <= LINE {
        return quoted(&units) + &left_out;
    }
    let lines: Vec<String> = units
        .split_inclusive(|&unit| unit == u16::from(b'\n'))
        .map(quoted)
        .collect();
    let between = format!(" +\n{}", " ".repeat(indentation + 2));
    lines.join(&between) + &left_out
}

/// A string between quotes: single ones, unless it holds one and another
/// kind of quote is free.
fn quoted(units: &[u16]) -> String {
    let holds = |text: &str| {
        let text: Vec<u16> = text.encode_utf16().collect();
        units.windows(text.len()).any(|window| window == text)
    };
    let quote = if !holds("'") {
        '\''
    } else if !holds("\"") {
        '"'
    } else if !holds("`") && !holds("${") {
        '`'
    } else {
        '\''
    };
    let mut text = String::from(quote);
    for letter in char::decode_utf16(units.iter().copied()) {
        match letter {
            Ok('\'') if quote == '\'' => text.push_str("\\'"),
            Ok('\\') => text.push_str("\\\\"),
            Ok('\u{8}') => text.push_str("\\b"),
            Ok('\t') => text.push_str("\\t"),
            Ok('\n') => text.push_str("\\n"),
            Ok('\u{c}') => text.push_str("\\f"),
            Ok('\r') => text.push_str("\\r"),
            Ok(letter @ ('\0'..='\u{1f}' | '\u{7f}'..='\u{9f}')) => {
                text.push_str(&format!("\\x{:02X}", u32::from(letter)));
            }
            Ok(letter) => text.push(letter),
            // Half of a character that the cut of a long string left.
            Err(half) => text.push_str(&format!("\\u{:x}", half.unpaired_surrogate())),
        }
    }
    text.push(quote);
    text
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_shown_new() -> *mut Shown {
    Box::into_raw(Box::default())
}

/// Starts an object, as the outermost value or as the value of the field
/// just named.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_open(shown: *mut Shown) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).open.push(Open::default()) };
}

/// Says that the object opened last is of the class `name`.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`], not be finished and have an
/// object open, and `name` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_class(shown: *mut Shown, name: *const u8, length: usize) {
    // SAFETY: the caller promises `name` is a live string of that length.
    let name = String::from_utf8_lossy(unsafe { string::bytes(name, length) });
    // SAFETY: the caller promises `shown` is live.
    let object = unsafe { (*shown).open.last_mut() };
    object.expect("an object is open").class = name.into_owned();
}

/// Adds an object of the class `name` that is too deep inside the
/// outermost one to be written out.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished, and
/// `name` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_hidden_class(
    shown: *mut Shown,
    name: *const u8,
    length: usize,
) {
    // SAFETY: the caller promises `name` is a live string of that length.
    let name = String::from_utf8_lossy(unsafe { string::bytes(name, length) });
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add(format!("[{name}]")) };
}

/// Names the field whose value comes next.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`], not be finished and have an
/// object open, and `name` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_field(shown: *mut Shown, name: *const u8, length: usize) {
    // SAFETY: the caller promises `name` is a live string of that length.
    let name = String::from_utf8_lossy(unsafe { string::bytes(name, length) });
    // SAFETY: the caller promises `shown` is live.
    let object = unsafe { (*shown).open.last_mut() };
    object.expect("an object is open").name = name_text(&name);
}

/// Ends the object opened last.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`], not be finished and have an
/// object open.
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
    unsafe { (*shown).add(number::printed(value)) };
}

/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_f32(shown: *mut Shown, value: f32) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add(number::f32_printed(value)) };
}

/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_integer(shown: *mut Shown, value: i64) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add(value.to_string()) };
}

/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_unsigned(shown: *mut Shown, value: u64) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add(value.to_string()) };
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
    unsafe { (*shown).add(word.to_owned()) };
}

/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished, and
/// `start` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_string(shown: *mut Shown, start: *const u8, length: usize) {
    // SAFETY: the caller promises `start` is a live string of that length.
    let value = String::from_utf8_lossy(unsafe { string::bytes(start, length) });
    // SAFETY: the caller promises `shown` is live.
    let shown = unsafe { &mut *shown };
    shown.add(string_text(&value, shown.indentation()));
}

/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_null(shown: *mut Shown) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add("null".to_owned()) };
}

/// Adds an object too deep inside the outermost one to be written out.
///
/// # Safety
///
/// `shown` must come from [`jolt_shown_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shown_add_hidden(shown: *mut Shown) {
    // SAFETY: the caller promises `shown` is live.
    unsafe { (*shown).add("[Object]".to_owned()) };
}

/// The text of the outermost value.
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
    use super::{name_text, object_text, quoted, string_text};

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn an_object_goes_over_several_lines_past_the_width() {
        let field = |length: usize| format!("a: '{}'", "x".repeat(length - 5));
        assert_eq!(object_text("Point", &[], 0), "Point {}");
        assert_eq!(
            object_text("Point", &["x: 1".to_owned()], 0),
            "Point { x: 1 }"
        );
        assert!(object_text("Point", &[field(62)], 0).contains('\n'));
        assert!(!object_text("Point", &[field(61)], 0).contains('\n'));
        assert_eq!(object_text("", &[], 0), "{}");
        assert_eq!(object_text("", &["x: 1".to_owned()], 0), "{ x: 1 }");
        let widest = object_text("", &[field(67)], 0);
        assert_eq!(widest.len(), 71);
        assert!(!widest.contains('\n'));
        assert_eq!(
            object_text("", &[field(68)], 0),
            format!("{{\n  {}\n}}", field(68))
        );
        assert!(object_text("", &[field(66)], 2).contains('\n'));
        assert_eq!(
            object_text(
                "",
                &["a: 1".to_owned(), "b: {\n    c: 2\n  }".to_owned()],
                0
            ),
            "{\n  a: 1,\n  b: {\n    c: 2\n  }\n}"
        );
    }

    #[test]
    fn a_string_takes_the_quotes_it_does_not_hold() {
        assert_eq!(quoted(&units("plain")), "'plain'");
        assert_eq!(quoted(&units("it's")), "\"it's\"");
        assert_eq!(quoted(&units("'a' \"b\"")), "`'a' \"b\"`");
        assert_eq!(quoted(&units("' \" `")), "'\\' \" `'");
        assert_eq!(quoted(&units("' \" ${")), "'\\' \" ${'");
        assert_eq!(quoted(&units("say \"hi\"")), "'say \"hi\"'");
    }

    #[test]
    fn what_cannot_be_seen_is_written_as_an_escape() {
        assert_eq!(quoted(&units("a\tb\nc\\")), "'a\\tb\\nc\\\\'");
        assert_eq!(
            quoted(&units("\0\u{b}\u{1f}\u{7f}\u{9f}")),
            "'\\x00\\x0B\\x1F\\x7F\\x9F'"
        );
        assert_eq!(quoted(&units("é😀\u{a0}")), "'é😀\u{a0}'");
        assert_eq!(quoted(&[0xd83d]), "'\\ud83d'");
    }

    #[test]
    fn a_long_string_is_cut_at_its_line_breaks() {
        let long = format!("{}\nend", "x".repeat(70));
        assert_eq!(string_text(&long, 2), format!("'{}\\nend'", "x".repeat(70)));
        let longer = format!("{}\nend", "x".repeat(71));
        assert_eq!(
            string_text(&longer, 2),
            format!("'{}\\n' +\n    'end'", "x".repeat(71))
        );
        assert_eq!(string_text("short\nlines", 70), "'short\\nlines'");
    }

    #[test]
    fn a_very_long_string_says_how_much_it_leaves_out() {
        let text = string_text(&"x".repeat(10_001), 2);
        assert_eq!(
            text,
            format!("'{}'... 1 more character", "x".repeat(10_000))
        );
        let text = string_text(&"x".repeat(10_002), 2);
        assert!(text.ends_with("'... 2 more characters"));
    }

    #[test]
    fn a_name_that_is_not_a_plain_word_is_quoted() {
        assert_eq!(name_text("name_1"), "name_1");
        assert_eq!(name_text("_"), "_");
        assert_eq!(name_text("$x"), "'$x'");
        assert_eq!(name_text("é"), "'é'");
        assert_eq!(name_text("__proto__"), "['__proto__']");
    }
}
