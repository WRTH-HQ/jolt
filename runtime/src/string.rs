//! Strings: text that is shared by counting who holds it.
//!
//! A string is the address of its first byte, its length, and the buffer
//! those bytes are in. In front of the bytes of a buffer sits a [`Header`]
//! with the count. A string may be all of its buffer or a part of it, and
//! each string in a buffer is one place that holds the buffer. A buffer
//! that is part of the program, such as a literal, has a count of zero
//! and is never freed.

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
    /// The first byte of the buffer the string is in, which is where its
    /// header ends. When the top bit is set (little-endian byte `SSO_MAX`),
    /// the string is stored inline in bytes `0..len` with `len = tag & 0x7f`.
    buffer: *const u8,
}

const _: () = assert!(mem::size_of::<JoltString>() == 3 * mem::size_of::<usize>());

const SSO_MAX: usize = mem::size_of::<JoltString>() - 1;

#[inline(always)]
fn is_sso_buffer(buffer: *const u8) -> bool {
    (buffer as usize as isize) < 0
}

#[cfg(target_endian = "little")]
#[inline]
fn new_inline(bytes: &[u8]) -> JoltString {
    debug_assert!(bytes.len() <= SSO_MAX);
    let mut raw = [0u8; mem::size_of::<JoltString>()];
    raw[..bytes.len()].copy_from_slice(bytes);
    raw[SSO_MAX] = 0x80 | (bytes.len() as u8);
    // SAFETY: `JoltString` is 3 pointer-sized words with no padding; byte `SSO_MAX`
    // sets the high bit of `buffer`, marking an inline SSO string of `bytes.len()` bytes.
    unsafe { mem::transmute(raw) }
}

impl JoltString {
    /// What a `string?` holds for `null`: a string with no address.
    pub(crate) fn null() -> Self {
        Self {
            start: ptr::null(),
            length: 0,
            buffer: ptr::null(),
        }
    }

    /// Borrows the UTF-8 bytes of a live `JoltString` (inline SSO or heap/static).
    pub(crate) fn as_bytes(&self) -> &[u8] {
        if is_sso_buffer(self.buffer) {
            let len = ((self.buffer as usize) >> (usize::BITS - 8)) & 0x7f;
            // SAFETY: inline bytes occupy offsets `0..len` inside `self`.
            unsafe { slice::from_raw_parts(ptr::from_ref(self).cast::<u8>(), len) }
        } else {
            // SAFETY: non-SSO live string has valid `start..start+length`.
            unsafe { bytes(self.start, self.length) }
        }
    }

    /// Releases a live string buffer held by this value.
    pub(crate) fn release(self) {
        if !self.buffer.is_null() && !is_sso_buffer(self.buffer) {
            // SAFETY: `self` is a live heap/static `JoltString` whose buffer is released here.
            unsafe { jolt_string_release(self.buffer) };
        }
    }

    /// Which of two live strings comes first, the lower code point
    /// deciding.
    pub(crate) fn compare(&self, other: &Self) -> cmp::Ordering {
        self.as_bytes().cmp(other.as_bytes())
    }
}

#[repr(C)]
struct Header {
    /// How many places hold the string. Zero for a string that is part of
    /// the program.
    count: AtomicUsize,
    /// How many bytes follow the header.
    size: usize,
}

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

/// `part` as a string that shares the bytes of the buffer it is in, which
/// one place more holds for it. Short slices fit inline with no allocation.
///
/// # Safety
///
/// `buffer` must be the buffer of a string that has not been freed, and
/// `part` must lie inside that string.
pub(crate) unsafe fn part(buffer: *const u8, part: &[u8]) -> JoltString {
    if part.is_empty() || cfg!(target_endian = "little") && part.len() <= SSO_MAX {
        return new(part);
    }
    // SAFETY: `part.len() > SSO_MAX`, so the source string was heap/static with a live `buffer`.
    unsafe { jolt_string_retain(buffer) };
    JoltString {
        start: part.as_ptr(),
        length: part.len(),
        buffer,
    }
}

/// The string of `length` bytes at `start` with bytes of its own: the
/// same string, held by one place more, where it is all of its buffer,
/// and a copy where it is a part of a larger one.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes in `buffer`.
pub(crate) unsafe fn own(start: *const u8, length: usize, buffer: *const u8) -> JoltString {
    if is_sso_buffer(buffer) || (cfg!(target_endian = "little") && length <= SSO_MAX) {
        // SAFETY: the caller promises `start..start+length` is readable.
        return new(unsafe { bytes(start, length) });
    }
    // SAFETY: the caller promises a live heap/static string in that buffer.
    let (bytes, held) = unsafe { (bytes(start, length), header(buffer).size) };
    if length == held {
        // SAFETY: the caller promises a live string in that buffer.
        return unsafe { part(buffer, bytes) };
    }
    new(bytes)
}

/// Makes a non-owning string view over `bytes` backed by the static empty header
/// (`count == 0`, so retain/release are no-ops).
///
/// # Safety
///
/// `bytes` must stay valid for the entire lifetime of the returned `JoltString`,
/// and the returned value must not be retained past that lifetime.
pub(crate) unsafe fn borrowed_static(bytes: &[u8]) -> JoltString {
    // SAFETY: one past `EMPTY` has `count == 0`, so retain/release never free it.
    let buffer = unsafe { ptr::from_ref(&EMPTY).add(1) }.cast();
    JoltString {
        start: bytes.as_ptr(),
        length: bytes.len(),
        buffer,
    }
}

/// Makes a string that one place holds.
pub(crate) fn new(bytes: &[u8]) -> JoltString {
    if bytes.is_empty() {
        // SAFETY: one past a `Header` is a valid address to hold, and with
        // a length of zero nothing is read from it.
        let start = unsafe { ptr::from_ref(&EMPTY).add(1) }.cast();
        return JoltString {
            start,
            length: 0,
            buffer: start,
        };
    }
    #[cfg(target_endian = "little")]
    if bytes.len() <= SSO_MAX {
        return new_inline(bytes);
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
            buffer: start,
        }
    }
}

/// The header of the buffer whose bytes start at `buffer`.
///
/// # Safety
///
/// `buffer` must be the buffer of a string made by the compiler or by
/// [`new`].
unsafe fn header<'a>(buffer: *const u8) -> &'a Header {
    // SAFETY: every such buffer has a header in front of its bytes.
    unsafe { &*buffer.cast::<Header>().sub(1) }
}

const FREED_BYTE: u8 = 0xff;

/// The bytes of a string. With the memory check on, ends the program when
/// the buffer they are in was freed.
///
/// # Safety
///
/// `start` must be the start of a string of `length` bytes that has not
/// been freed, made by the compiler or by [`new`] or a part of one.
pub(crate) unsafe fn bytes<'a>(start: *const u8, length: usize) -> &'a [u8] {
    // SAFETY: the caller promises the string has `length` bytes, and the
    // check keeps the bytes of a buffer that was freed.
    let bytes = unsafe { slice::from_raw_parts(start, length) };
    if memory::is_checked() && bytes.first() == Some(&FREED_BYTE) {
        memory::used_after_free("string");
    }
    bytes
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

/// Writes the string with bytes of its own to `result`: a copy where the
/// string is a part of a larger buffer, and the string itself where it
/// is all of its buffer.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes in `buffer`, and
/// `result` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_own(
    start: *const u8,
    length: usize,
    buffer: *const u8,
    result: *mut JoltString,
) {
    // SAFETY: the caller promises a live string in that buffer and a
    // writable `result`.
    unsafe { result.write(own(start, length, buffer)) };
}

/// Records one more place that holds the buffer of a string.
///
/// # Safety
///
/// `buffer` must be the buffer of a string that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_retain(buffer: *const u8) {
    if is_sso_buffer(buffer) {
        return;
    }
    // SAFETY: the caller promises `buffer` is the buffer of a heap/static string.
    let header = unsafe { header(buffer) };
    match header.count.load(Ordering::Relaxed) {
        0 => {}
        FREED => memory::used_after_free("string"),
        _ => {
            header.count.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Records one place fewer that holds the buffer of a string, and frees
/// the buffer when that was the last.
///
/// # Safety
///
/// `buffer` must be the buffer of a string that has not been freed, and
/// the caller must not use the string it held again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_release(buffer: *const u8) {
    if is_sso_buffer(buffer) {
        return;
    }
    // SAFETY: the caller promises `buffer` is the buffer of a heap/static string.
    let header = unsafe { header(buffer) };
    match header.count.load(Ordering::Relaxed) {
        0 => return,
        1 => std::sync::atomic::fence(Ordering::Acquire),
        FREED => memory::used_after_free("string"),
        _ => {
            if header.count.fetch_sub(1, Ordering::Release) != 1 {
                return;
            }
            // Another thread that let go just before must be done with the bytes
            // before they are freed.
            std::sync::atomic::fence(Ordering::Acquire);
        }
    }
    memory::freed();
    if memory::is_checked() {
        header.count.store(FREED, Ordering::Relaxed);
        // SAFETY: the buffer has `size` bytes that no place holds any
        // more, and the check keeps them.
        unsafe { ptr::write_bytes(buffer.cast_mut(), FREED_BYTE, header.size) };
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

thread_local! {
    static TEXT_POOL: std::cell::RefCell<Vec<Box<Text>>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn return_text(mut text: Box<Text>) {
    text.0.clear();
    if text.0.capacity() <= 4096 {
        let _ = TEXT_POOL.try_with(|pool| {
            let mut pool = pool.borrow_mut();
            if pool.len() < 8 {
                pool.push(text);
            }
        });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_text_new() -> *mut Text {
    let text = TEXT_POOL
        .try_with(|pool| pool.borrow_mut().pop())
        .ok()
        .flatten()
        .unwrap_or_else(|| Box::new(Text(Vec::with_capacity(128))));
    Box::into_raw(text)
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
    unsafe { number::push_f64(&mut (*text).0, value) };
}

/// # Safety
///
/// `text` must come from [`jolt_text_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_text_add_f32(text: *mut Text, value: f32) {
    // SAFETY: the caller promises `text` is live.
    unsafe { number::push_f32(&mut (*text).0, value) };
}

/// # Safety
///
/// `text` must come from [`jolt_text_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_text_add_integer(text: *mut Text, value: i64) {
    // SAFETY: the caller promises `text` is live.
    unsafe { number::push_i64(&mut (*text).0, value) };
}

/// # Safety
///
/// `text` must come from [`jolt_text_new`] and not be finished.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_text_add_unsigned(text: *mut Text, value: u64) {
    // SAFETY: the caller promises `text` is live.
    unsafe { number::push_u64(&mut (*text).0, value) };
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
    let made = new(&text.0);
    return_text(text);
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(made) };
}

/// Lets go of a text that will not be finished.
///
/// # Safety
///
/// `text` must come from [`jolt_text_new`] and not be finished, and the
/// caller gives it up here.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_text_drop(text: *mut Text) {
    // SAFETY: the caller promises `text` is live and gives it up here.
    return_text(unsafe { Box::from_raw(text) });
}

#[cfg(test)]
mod tests {
    use super::{
        is_sso_buffer, jolt_string_compare, jolt_string_release, jolt_string_retain, new, own, part,
    };

    const LONG_SAMPLE: &[u8] = b"a heap-allocated string longer than 23 bytes";

    // types #strings
    #[test]
    fn a_string_lives_until_its_last_holder_lets_go() {
        let string = new(LONG_SAMPLE);
        assert!(!is_sso_buffer(string.buffer));
        // SAFETY: the string is live until the second release.
        unsafe {
            jolt_string_retain(string.buffer);
            jolt_string_release(string.buffer);
            assert_eq!(string.as_bytes(), LONG_SAMPLE);
            jolt_string_release(string.buffer);
        }
    }

    #[test]
    fn a_short_string_is_stored_inline() {
        let string = new(b"shared");
        assert!(is_sso_buffer(string.buffer));
        // SAFETY: inline strings require no heap buffer and ignore retain/release.
        unsafe {
            jolt_string_retain(string.buffer);
            jolt_string_release(string.buffer);
            assert_eq!(string.as_bytes(), b"shared");
            jolt_string_release(string.buffer);
        }
    }

    #[test]
    fn an_empty_string_is_never_freed() {
        let string = new(b"");
        assert_eq!(string.length, 0);
        // SAFETY: the empty string is part of the program.
        unsafe {
            jolt_string_release(string.buffer);
            jolt_string_release(string.buffer);
        }
    }

    #[test]
    fn a_part_shares_the_bytes_of_its_buffer() {
        let whole = new(LONG_SAMPLE);
        // SAFETY: the buffer is live until the part, its last holder,
        // lets go.
        unsafe {
            let text = whole.as_bytes();
            let end = part(whole.buffer, &text[2..]);
            assert_eq!(end.start, whole.start.add(2));
            assert_eq!(end.buffer, whole.buffer);
            jolt_string_release(whole.buffer);
            assert_eq!(end.as_bytes(), &LONG_SAMPLE[2..]);
            jolt_string_release(end.buffer);
        }
    }

    #[test]
    fn a_part_of_no_bytes_holds_no_buffer() {
        let whole = new(LONG_SAMPLE);
        // SAFETY: the buffer is live until it is released.
        unsafe {
            let text = whole.as_bytes();
            let none = part(whole.buffer, &text[2..2]);
            assert_eq!(none.length, 0);
            assert_ne!(none.buffer, whole.buffer);
            jolt_string_release(whole.buffer);
        }
    }

    #[test]
    fn a_part_is_given_bytes_of_its_own() {
        let whole = new(LONG_SAMPLE);
        // SAFETY: each buffer is live until it is released.
        unsafe {
            let same = own(whole.start, whole.length, whole.buffer);
            assert_eq!(same.start, whole.start);
            let copy = own(whole.start.add(2), LONG_SAMPLE.len() - 2, whole.buffer);
            assert_ne!(copy.buffer, whole.buffer);
            assert_eq!(copy.start, copy.buffer);
            assert_eq!(copy.as_bytes(), &LONG_SAMPLE[2..]);
            jolt_string_release(same.buffer);
            jolt_string_release(whole.buffer);
            jolt_string_release(copy.buffer);
        }
    }

    #[test]
    fn strings_are_ordered_by_code_point() {
        let compare = |left: &str, right: &str| {
            let (left, right) = (new(left.as_bytes()), new(right.as_bytes()));
            // SAFETY: both strings are live until they are released.
            unsafe {
                let lb = left.as_bytes();
                let rb = right.as_bytes();
                let order = jolt_string_compare(lb.as_ptr(), lb.len(), rb.as_ptr(), rb.len());
                jolt_string_release(left.buffer);
                jolt_string_release(right.buffer);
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
