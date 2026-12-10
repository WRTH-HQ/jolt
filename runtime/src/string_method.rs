//! The methods of strings that search, cut and change text. Each one
//! that gives a string gives a new one, held by one place, and leaves the
//! string it is called on as it was.
// types #strings

use std::str;

use crate::string::{self, JoltString};

/// The text of a string.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes.
unsafe fn text<'a>(start: *const u8, length: usize) -> &'a str {
    // SAFETY: the caller promises a live string of that length. Every
    // string is UTF-8: the compiler checks the ones a program is written
    // with, and the functions that make others keep characters whole.
    unsafe { str::from_utf8_unchecked(string::bytes(start, length)) }
}

/// `part`, a part of the string that starts at `start`, as a string of
/// its own. The string itself is shared when the part is all of it.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes.
unsafe fn part_of(start: *const u8, length: usize, part: &str) -> JoltString {
    if part.len() == length {
        // SAFETY: the caller promises a live string of that length.
        return unsafe { string::shared(start, length) };
    }
    string::new(part.as_bytes())
}

/// What JavaScript trims from the ends of a string.
fn is_space(character: char) -> bool {
    character == '\u{feff}' || (character.is_whitespace() && character != '\u{85}')
}

/// A count a program gives as a number: no part after the point, and
/// zero for a number below zero or one that is no number.
fn count_of(count: f64) -> usize {
    if count.is_nan() { 0 } else { count as usize }
}

/// Whether the string has `searched` in it.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes and `searched` one of
/// `searched_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_includes(
    start: *const u8,
    length: usize,
    searched: *const u8,
    searched_length: usize,
) -> u8 {
    // SAFETY: the caller promises both are live strings of those lengths.
    let (text, searched) = unsafe { (text(start, length), text(searched, searched_length)) };
    u8::from(text.contains(searched))
}

/// Whether the string starts with `searched`.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes and `searched` one of
/// `searched_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_starts_with(
    start: *const u8,
    length: usize,
    searched: *const u8,
    searched_length: usize,
) -> u8 {
    // SAFETY: the caller promises both are live strings of those lengths.
    let (text, searched) = unsafe { (text(start, length), text(searched, searched_length)) };
    u8::from(text.starts_with(searched))
}

/// Whether the string ends with `searched`.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes and `searched` one of
/// `searched_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_ends_with(
    start: *const u8,
    length: usize,
    searched: *const u8,
    searched_length: usize,
) -> u8 {
    // SAFETY: the caller promises both are live strings of those lengths.
    let (text, searched) = unsafe { (text(start, length), text(searched, searched_length)) };
    u8::from(text.ends_with(searched))
}

/// Writes the string without the spaces at its ends to `result`: at both
/// ends when `ends` is 0, at the start alone when it is 1, and at the end
/// alone when it is 2.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes, and `result` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_trim(
    start: *const u8,
    length: usize,
    ends: u8,
    result: *mut JoltString,
) {
    // SAFETY: the caller promises a live string of that length.
    let text = unsafe { text(start, length) };
    let trimmed = match ends {
        0 => text.trim_matches(is_space),
        1 => text.trim_start_matches(is_space),
        _ => text.trim_end_matches(is_space),
    };
    // SAFETY: the caller promises a live string and a writable `result`.
    unsafe { result.write(part_of(start, length, trimmed)) };
}

/// Writes the string in upper case to `result` when `upper` is not 0, and
/// in lower case when it is.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes, and `result` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_cased(
    start: *const u8,
    length: usize,
    upper: u8,
    result: *mut JoltString,
) {
    // SAFETY: the caller promises a live string of that length.
    let text = unsafe { text(start, length) };
    let cased = if upper == 0 {
        text.to_lowercase()
    } else {
        text.to_uppercase()
    };
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(string::new(cased.as_bytes())) };
}

/// Writes the string `count` times over to `result`.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes, and `result` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_repeat(
    start: *const u8,
    length: usize,
    count: f64,
    result: *mut JoltString,
) {
    // SAFETY: the caller promises a live string of that length.
    let text = unsafe { text(start, length) };
    let repeated = match count_of(count) {
        // SAFETY: the caller promises a live string of that length.
        1 => unsafe { string::shared(start, length) },
        count => string::new(text.repeat(count).as_bytes()),
    };
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(repeated) };
}

/// Writes the first `count` characters of the string to `result`, or the
/// last ones when `from_end` is not 0. A string with fewer characters is
/// given whole.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes, and `result` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_first(
    start: *const u8,
    length: usize,
    count: f64,
    from_end: u8,
    result: *mut JoltString,
) {
    // SAFETY: the caller promises a live string of that length.
    let text = unsafe { text(start, length) };
    let count = count_of(count);
    let mut starts = text.char_indices().map(|(at, _)| at);
    let part = match (from_end, count) {
        (0, _) => &text[..starts.nth(count).unwrap_or(text.len())],
        (_, 0) => "",
        (_, _) => &text[starts.nth_back(count - 1).unwrap_or(0)..],
    };
    // SAFETY: the caller promises a live string and a writable `result`.
    unsafe { result.write(part_of(start, length, part)) };
}

/// Writes the string to `result`, made `target` characters long with
/// `fill` over and over: in front of it, or behind it when `at_end` is
/// not 0. A string that long already is given as it is.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes and `fill` one of
/// `fill_length` bytes, and `result` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_pad(
    start: *const u8,
    length: usize,
    target: f64,
    fill: *const u8,
    fill_length: usize,
    at_end: u8,
    result: *mut JoltString,
) {
    // SAFETY: the caller promises both are live strings of those lengths.
    let (text, fill) = unsafe { (text(start, length), text(fill, fill_length)) };
    let missing = count_of(target).saturating_sub(text.chars().count());
    if missing == 0 || fill.is_empty() {
        // SAFETY: the caller promises a live string and a writable
        // `result`.
        unsafe { result.write(string::shared(start, length)) };
        return;
    }
    let padding: String = fill.chars().cycle().take(missing).collect();
    let padded = if at_end == 0 {
        padding + text
    } else {
        text.to_owned() + &padding
    };
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(string::new(padded.as_bytes())) };
}

/// Writes the string to `result` with `to` in the place of `from`: of the
/// first `from` in it, or of every one when `every` is not 0.
///
/// # Safety
///
/// `start`, `from` and `to` must be live strings of the lengths given
/// after them, and `result` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_replace(
    start: *const u8,
    length: usize,
    from: *const u8,
    from_length: usize,
    to: *const u8,
    to_length: usize,
    every: u8,
    result: *mut JoltString,
) {
    // SAFETY: the caller promises live strings of those lengths.
    let (text, from, to) = unsafe {
        (
            text(start, length),
            text(from, from_length),
            text(to, to_length),
        )
    };
    let replaced = if every == 0 {
        text.replacen(from, to, 1)
    } else {
        text.replace(from, to)
    };
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(string::new(replaced.as_bytes())) };
}

/// What a search gives in place of a position when it finds nothing.
const NOT_FOUND: usize = usize::MAX;

/// Whether `at` is a position in the string: the start of one of its
/// characters, or its end.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_is_position(start: *const u8, length: usize, at: usize) -> u8 {
    // SAFETY: the caller promises a live string of that length.
    let text = unsafe { text(start, length) };
    u8::from(text.is_char_boundary(at))
}

/// The position of the first `searched` in the string that starts at
/// `from` or after it, or the highest number there is when there is none.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes and `searched` one of
/// `searched_length` bytes, and `from` a position in the first.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_index_of(
    start: *const u8,
    length: usize,
    searched: *const u8,
    searched_length: usize,
    from: usize,
) -> usize {
    // SAFETY: the caller promises both are live strings of those lengths.
    let (text, searched) = unsafe { (text(start, length), text(searched, searched_length)) };
    let found = text[from..].find(searched);
    found.map_or(NOT_FOUND, |found| from + found)
}

/// The position of the last `searched` in the string, or the highest
/// number there is when there is none.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes and `searched` one of
/// `searched_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_last_index_of(
    start: *const u8,
    length: usize,
    searched: *const u8,
    searched_length: usize,
) -> usize {
    // SAFETY: the caller promises both are live strings of those lengths.
    let (text, searched) = unsafe { (text(start, length), text(searched, searched_length)) };
    text.rfind(searched).unwrap_or(NOT_FOUND)
}

/// Writes the part of the string from `from` up to `to` to `result`: no
/// characters when `to` is not after `from`.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes, `from` and `to`
/// positions in it, and `result` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_slice(
    start: *const u8,
    length: usize,
    from: usize,
    to: usize,
    result: *mut JoltString,
) {
    // SAFETY: the caller promises a live string of that length.
    let text = unsafe { text(start, length) };
    let part = text.get(from..to).unwrap_or("");
    // SAFETY: the caller promises a live string and a writable `result`.
    unsafe { result.write(part_of(start, length, part)) };
}

/// Writes the character at `at` to `result`, or a string of no characters
/// when `at` is the end of the string.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes, `at` a position in
/// it, and `result` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_char_at(
    start: *const u8,
    length: usize,
    at: usize,
    result: *mut JoltString,
) {
    // SAFETY: the caller promises a live string of that length.
    let text = unsafe { text(start, length) };
    let found = match text[at..].chars().next() {
        Some(character) => string::character(character),
        None => string::new(&[]),
    };
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(found) };
}

/// The position one character after `at`, or one before it when `back` is
/// not 0. The ends of the string stay where they are.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes and `at` a position
/// in it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_step(
    start: *const u8,
    length: usize,
    at: usize,
    back: u8,
) -> usize {
    // SAFETY: the caller promises a live string of that length.
    let text = unsafe { text(start, length) };
    if back == 0 {
        let after = text[at..].chars().next();
        after.map_or(at, |character| at + character.len_utf8())
    } else {
        let before = text[..at].chars().next_back();
        before.map_or(at, |character| at - character.len_utf8())
    }
}

/// Where [`jolt_string_split_next`] has no piece left to give.
const DONE: usize = usize::MAX;

/// Writes the next piece of a string that is cut at each `separator` to
/// `result`, and returns 1, or returns 0 when the last piece was given.
/// With a separator of no bytes each character is a piece. `at` is where
/// the piece starts: it holds 0 before the first call, and is moved on by
/// each.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes and `separator` one of
/// `separator_length` bytes, `at` must hold what the call before left in
/// it for the same strings, and `result` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_split_next(
    start: *const u8,
    length: usize,
    separator: *const u8,
    separator_length: usize,
    at: *mut usize,
    result: *mut JoltString,
) -> u8 {
    // SAFETY: the caller promises both are live strings of those lengths.
    let (text, separator) = unsafe { (text(start, length), text(separator, separator_length)) };
    // SAFETY: the caller promises `at` holds where the next piece starts.
    let from = unsafe { at.read() };
    let Some(rest) = text.get(from..) else {
        return 0;
    };
    let (piece, next) = if separator.is_empty() {
        let Some(character) = rest.chars().next() else {
            return 0;
        };
        (string::character(character), from + character.len_utf8())
    } else {
        match rest.find(separator) {
            Some(found) => {
                let piece = string::new(&rest.as_bytes()[..found]);
                (piece, from + found + separator.len())
            }
            None => (string::new(rest.as_bytes()), DONE),
        }
    };
    // SAFETY: the caller promises `at` and `result` are writable.
    unsafe {
        at.write(next);
        result.write(piece);
    }
    1
}
