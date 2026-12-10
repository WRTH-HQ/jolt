//! Strings: text that is shared by counting who holds it.
//!
//! A string is the address of its first byte and its length. In front of
//! the bytes sits a [`Header`] with the count. A string that is part of the
//! program, such as a literal, has a count of zero and is never freed.

use std::alloc::{self, Layout};
use std::cmp;
use std::mem;
use std::ptr;
use std::slice;
use std::str;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::memory;
use crate::number;

/// A string as compiled code holds it.
#[repr(C)]
pub struct JoltString {
    start: *const u8,
    length: usize,
}

impl JoltString {
    /// What a `string?` holds for `null`: a string with no address.
    pub(crate) fn null() -> Self {
        Self {
            start: ptr::null(),
            length: 0,
        }
    }

    /// Which of two live strings comes first, the lower code point
    /// deciding.
    pub(crate) fn compare(&self, other: &Self) -> cmp::Ordering {
        // SAFETY: both are live strings, as every `JoltString` that
        // compiled code holds is.
        let (left, right) = unsafe {
            (
                bytes(self.start, self.length),
                bytes(other.start, other.length),
            )
        };
        left.cmp(right)
    }
}

/// What sits in front of a string's bytes.
#[repr(C)]
struct Header {
    /// How many places hold the string. Zero for a string that is part of
    /// the program.
    count: AtomicUsize,
    /// How many bytes follow the header.
    size: usize,
}

/// The count of a string that the memory check has freed.
const FREED: usize = usize::MAX;

/// The text for a string with no bytes, so that none is ever made at run
/// time.
static EMPTY: Header = Header {
    count: AtomicUsize::new(0),
    size: 0,
};

fn layout(size: usize) -> Layout {
    let size = mem::size_of::<Header>() + size;
    Layout::from_size_align(size, mem::align_of::<Header>()).expect("a string fits in memory")
}

/// A string of one ASCII character, with its header in front as every
/// string has.
#[repr(C)]
struct Single {
    header: Header,
    byte: u8,
}

/// The strings of one ASCII character, so that none is ever made at run
/// time.
static SINGLES: [Single; 128] = {
    let mut singles = [const {
        Single {
            header: Header {
                count: AtomicUsize::new(0),
                size: 1,
            },
            byte: 0,
        }
    }; 128];
    let mut code = 0;
    while code < singles.len() {
        singles[code].byte = code as u8;
        code += 1;
    }
    singles
};

/// The string that holds one character.
pub(crate) fn character(character: char) -> JoltString {
    if let Some(single) = SINGLES.get(character as usize) {
        return JoltString {
            start: ptr::from_ref(&single.byte),
            length: 1,
        };
    }
    new(character.encode_utf8(&mut [0; 4]).as_bytes())
}

/// The string of `length` bytes that starts at `start`, held by one place
/// more.
///
/// # Safety
///
/// `start` must be the start of a string of `length` bytes that has not
/// been freed.
pub(crate) unsafe fn shared(start: *const u8, length: usize) -> JoltString {
    // SAFETY: the caller promises `start` is the start of a live string.
    unsafe { jolt_string_retain(start) };
    JoltString { start, length }
}

/// Makes a string that one place holds.
pub(crate) fn new(bytes: &[u8]) -> JoltString {
    if bytes.is_empty() {
        // SAFETY: one past a `Header` is a valid address to hold, and with
        // a length of zero nothing is read from it.
        let start = unsafe { ptr::from_ref(&EMPTY).add(1) };
        return JoltString {
            start: start.cast(),
            length: 0,
        };
    }
    let layout = layout(bytes.len());
    // SAFETY: the layout is larger than a `Header`, so it is not empty.
    let block = unsafe { alloc::alloc(layout) };
    if block.is_null() {
        alloc::handle_alloc_error(layout);
    }
    let header = block.cast::<Header>();
    // SAFETY: the block is large enough for the header and the bytes, and
    // nothing else has its address yet.
    unsafe {
        header.write(Header {
            count: AtomicUsize::new(1),
            size: bytes.len(),
        });
        let start = header.add(1).cast::<u8>();
        ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
        memory::made();
        JoltString {
            start,
            length: bytes.len(),
        }
    }
}

/// The header of the string that starts at `start`.
///
/// # Safety
///
/// `start` must be the start of a string made by the compiler or by
/// [`new`].
unsafe fn header<'a>(start: *const u8) -> &'a Header {
    // SAFETY: every such string has a header in front of its bytes.
    unsafe { &*start.cast::<Header>().sub(1) }
}

/// The bytes of a string. With the memory check on, ends the program when
/// the string was freed.
///
/// # Safety
///
/// `start` must be the start of a string of `length` bytes that has not
/// been freed, made by the compiler or by [`new`].
pub(crate) unsafe fn bytes<'a>(start: *const u8, length: usize) -> &'a [u8] {
    // SAFETY: the caller promises `start` is the start of a string, and
    // the check keeps the header of one that was freed.
    if memory::is_checked() && unsafe { header(start) }.count.load(Ordering::Relaxed) == FREED {
        memory::used_after_free("string");
    }
    // SAFETY: the caller promises the string has `length` bytes.
    unsafe { slice::from_raw_parts(start, length) }
}

/// The text of a string.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes.
pub(crate) unsafe fn text<'a>(start: *const u8, length: usize) -> &'a str {
    // SAFETY: the caller promises a live string of that length. Every
    // string is UTF-8: the compiler checks the ones a program is written
    // with, and the functions that make others keep characters whole.
    unsafe { str::from_utf8_unchecked(bytes(start, length)) }
}

/// Whether JavaScript counts the character as a space at the end of a
/// string or around a number.
pub(crate) fn is_space(character: char) -> bool {
    character == '\u{feff}' || (character.is_whitespace() && character != '\u{85}')
}

/// Records one more place that holds the string.
///
/// # Safety
///
/// `start` must be the start of a string that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_retain(start: *const u8) {
    // SAFETY: the caller promises `start` is the start of a string.
    let header = unsafe { header(start) };
    match header.count.load(Ordering::Relaxed) {
        0 => {}
        FREED => memory::used_after_free("string"),
        _ => {
            header.count.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Records one place fewer that holds the string, and frees the string
/// when that was the last.
///
/// # Safety
///
/// `start` must be the start of a string that has not been freed, and the
/// caller must not use it again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_release(start: *const u8) {
    // SAFETY: the caller promises `start` is the start of a string.
    let header = unsafe { header(start) };
    match header.count.load(Ordering::Relaxed) {
        0 => return,
        FREED => memory::used_after_free("string"),
        _ => {}
    }
    if header.count.fetch_sub(1, Ordering::Release) != 1 {
        return;
    }
    // Another thread that let go just before must be done with the bytes
    // before they are freed.
    header.count.load(Ordering::Acquire);
    memory::freed();
    if memory::is_checked() {
        header.count.store(FREED, Ordering::Relaxed);
        return;
    }
    let layout = layout(header.size);
    // SAFETY: the block was made by `new` with this layout, and no place
    // holds it any more.
    unsafe { alloc::dealloc(ptr::from_ref(header).cast_mut().cast(), layout) };
}

/// Whether two strings hold the same bytes.
///
/// # Safety
///
/// `left` must be a live string of `left_length` bytes and `right` one of
/// `right_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_equal(
    left: *const u8,
    left_length: usize,
    right: *const u8,
    right_length: usize,
) -> u8 {
    // SAFETY: the caller promises both are live strings of those lengths.
    let (left, right) = unsafe { (bytes(left, left_length), bytes(right, right_length)) };
    u8::from(left == right)
}

/// Which of two strings comes first: below zero when `left` does, above
/// zero when `right` does, and zero when they hold the same bytes. UTF-8
/// keeps the order of code points, so the bytes are compared as they are.
///
/// # Safety
///
/// `left` must be a live string of `left_length` bytes and `right` one of
/// `right_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_compare(
    left: *const u8,
    left_length: usize,
    right: *const u8,
    right_length: usize,
) -> i32 {
    // SAFETY: the caller promises both are live strings of those lengths.
    let (left, right) = unsafe { (bytes(left, left_length), bytes(right, right_length)) };
    left.cmp(right) as i32
}

/// The pieces of a string that is being put together, by `+` or by a
/// template string.
pub struct Text(Vec<u8>);

#[unsafe(no_mangle)]
pub extern "C" fn jolt_text_new() -> *mut Text {
    Box::into_raw(Box::new(Text(Vec::new())))
}

/// # Safety
///
/// `text` must come from [`jolt_text_new`] and not be finished, and
/// `start` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_text_add_string(text: *mut Text, start: *const u8, length: usize) {
    // SAFETY: the caller promises both.
    unsafe { (*text).0.extend_from_slice(bytes(start, length)) };
}

/// # Safety
///
/// `text` must come from [`jolt_text_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_text_add_number(text: *mut Text, value: f64) {
    // SAFETY: the caller promises `text` is live.
    unsafe { (*text).0.extend_from_slice(number::text(value).as_bytes()) };
}

/// # Safety
///
/// `text` must come from [`jolt_text_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_text_add_f32(text: *mut Text, value: f32) {
    // SAFETY: the caller promises `text` is live.
    unsafe {
        (*text)
            .0
            .extend_from_slice(number::f32_text(value).as_bytes())
    };
}

/// # Safety
///
/// `text` must come from [`jolt_text_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_text_add_integer(text: *mut Text, value: i64) {
    // SAFETY: the caller promises `text` is live.
    unsafe { (*text).0.extend_from_slice(value.to_string().as_bytes()) };
}

/// # Safety
///
/// `text` must come from [`jolt_text_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_text_add_unsigned(text: *mut Text, value: u64) {
    // SAFETY: the caller promises `text` is live.
    unsafe { (*text).0.extend_from_slice(value.to_string().as_bytes()) };
}

/// `value` is 0 for `false` and 1 for `true`.
///
/// # Safety
///
/// `text` must come from [`jolt_text_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_text_add_boolean(text: *mut Text, value: u8) {
    let word: &[u8] = if value == 0 { b"false" } else { b"true" };
    // SAFETY: the caller promises `text` is live.
    unsafe { (*text).0.extend_from_slice(word) };
}

/// Writes the finished string to `result`, held by one place.
///
/// # Safety
///
/// `text` must come from [`jolt_text_new`] and not be finished before, and
/// `result` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_text_finish(text: *mut Text, result: *mut JoltString) {
    // SAFETY: the caller promises `text` is live and gives it up here.
    let text = unsafe { Box::from_raw(text) };
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(new(&text.0)) };
}

#[cfg(test)]
mod tests {
    use std::slice;

    use super::{character, jolt_string_compare, jolt_string_release, jolt_string_retain, new};

    // types #strings
    #[test]
    fn a_string_lives_until_its_last_holder_lets_go() {
        let string = new(b"shared");
        // SAFETY: the string is live until the second release.
        unsafe {
            jolt_string_retain(string.start);
            jolt_string_release(string.start);
            assert_eq!(
                slice::from_raw_parts(string.start, string.length),
                b"shared"
            );
            jolt_string_release(string.start);
        }
    }

    // types #strings
    #[test]
    fn an_empty_string_is_never_freed() {
        let string = new(b"");
        assert_eq!(string.length, 0);
        // SAFETY: the empty string is part of the program.
        unsafe {
            jolt_string_release(string.start);
            jolt_string_release(string.start);
        }
    }

    // types #strings
    #[test]
    fn a_string_of_one_ascii_character_is_never_freed() {
        let letter = character('a');
        // SAFETY: the string is part of the program.
        unsafe {
            jolt_string_release(letter.start);
            jolt_string_release(letter.start);
            assert_eq!(slice::from_raw_parts(letter.start, letter.length), b"a");
        }
    }

    // types #strings
    #[test]
    fn a_wider_character_is_a_string_of_its_bytes() {
        let letter = character('é');
        // SAFETY: the string is live until it is released.
        unsafe {
            assert_eq!(
                slice::from_raw_parts(letter.start, letter.length),
                "é".as_bytes()
            );
            jolt_string_release(letter.start);
        }
    }

    // types #strings
    #[test]
    fn strings_are_ordered_by_code_point() {
        let compare = |left: &str, right: &str| {
            let (left, right) = (new(left.as_bytes()), new(right.as_bytes()));
            // SAFETY: both strings are live until they are released.
            unsafe {
                let order = jolt_string_compare(left.start, left.length, right.start, right.length);
                jolt_string_release(left.start);
                jolt_string_release(right.start);
                order
            }
        };
        assert!(compare("Zoo", "apple") < 0);
        assert!(compare("app", "apple") < 0);
        assert!(compare("apply", "apple") > 0);
        assert_eq!(compare("same", "same"), 0);
        // In UTF-16 the second of these comes first.
        assert!(compare("\u{ffff}", "\u{1f600}") < 0);
    }
}
