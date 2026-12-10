//! Files, for `std/fs`: each read and written whole.
// projects #the-standard-library

use std::cell::RefCell;
use std::fs;
use std::path::Path;

use crate::string::{self, JoltString, text};

thread_local! {
    /// What went wrong the last time a file could not be read or
    /// written.
    static ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn fail(error: &str) {
    ERROR.with(|last| error.clone_into(&mut last.borrow_mut()));
}

/// Writes the text of the file at `path` to `result`. For a file that
/// cannot be read, or that holds something other than text, writes
/// `null` and keeps what went wrong for [`jolt_fs_error`].
///
/// # Safety
///
/// `path` must be a live string of `length` bytes, and `result` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_read(path: *const u8, length: usize, result: *mut JoltString) {
    // SAFETY: the caller promises a live string of that length.
    let path = unsafe { text(path, length) };
    let read = match fs::read(Path::new(path)) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => Some(string::new(text.as_bytes())),
            Err(_) => {
                fail("the file does not hold text");
                None
            }
        },
        Err(error) => {
            fail(&error.to_string());
            None
        }
    };
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(read.unwrap_or_else(JoltString::null)) };
}

/// Makes the file at `path` hold `written` and nothing else. Returns 1,
/// or 0 with what went wrong kept for [`jolt_fs_error`].
///
/// # Safety
///
/// `path` must be a live string of `length` bytes and `written` one of
/// `written_length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_write(
    path: *const u8,
    length: usize,
    written: *const u8,
    written_length: usize,
) -> u8 {
    // SAFETY: the caller promises both are live strings of those lengths.
    let (path, written) = unsafe { (text(path, length), text(written, written_length)) };
    match fs::write(Path::new(path), written) {
        Ok(()) => 1,
        Err(error) => {
            fail(&error.to_string());
            0
        }
    }
}

/// Whether there is a file or a folder at `path`.
///
/// # Safety
///
/// `path` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_exists(path: *const u8, length: usize) -> u8 {
    // SAFETY: the caller promises a live string of that length.
    let path = unsafe { text(path, length) };
    u8::from(Path::new(path).exists())
}

/// Writes what went wrong the last time a file could not be read or
/// written to `result`.
///
/// # Safety
///
/// `result` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_error(result: *mut JoltString) {
    let error = ERROR.with(|last| string::new(last.borrow().as_bytes()));
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(error) };
}
