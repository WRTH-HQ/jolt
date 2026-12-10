//! Files, for `std/fs`: each read and written whole.
// projects #the-standard-library

use std::cell::{Cell, RefCell};
use std::fs;
use std::io;
use std::path::Path;

use crate::string::{self, JoltString, text};

/// The file is not there, as `std/fs` numbers the kinds of failure.
const NOT_FOUND: u8 = 1;
/// The system does not let the program at the file.
const DENIED: u8 = 2;
/// The file holds something other than text.
const NOT_TEXT: u8 = 3;
/// Any other failure.
const OTHER: u8 = 4;

thread_local! {
    /// What went wrong the last time a file could not be read or
    /// written.
    static ERROR: RefCell<String> = const { RefCell::new(String::new()) };
    /// Which kind of failure that was.
    static KIND: Cell<u8> = const { Cell::new(OTHER) };
}

fn fail(kind: u8, error: &str) {
    KIND.set(kind);
    ERROR.with(|last| error.clone_into(&mut last.borrow_mut()));
}

/// Keeps what the system said went wrong with a file.
fn fail_with(error: &io::Error) {
    let kind = match error.kind() {
        io::ErrorKind::NotFound => NOT_FOUND,
        io::ErrorKind::PermissionDenied => DENIED,
        _ => OTHER,
    };
    fail(kind, &error.to_string());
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
                fail(NOT_TEXT, "the file does not hold text");
                None
            }
        },
        Err(error) => {
            fail_with(&error);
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
            fail_with(&error);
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

/// Which kind of failure the last one with a file was: 1 for a file that
/// is not there, 2 for one the system does not let the program at, 3 for
/// one that holds something other than text, and 4 for any other.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_fs_error_kind() -> f64 {
    f64::from(KIND.get())
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::{DENIED, NOT_FOUND, OTHER, fail_with, jolt_fs_error_kind};

    // projects #the-standard-library
    #[test]
    fn a_failure_of_the_system_has_its_kind() {
        let kinds = [
            (io::ErrorKind::NotFound, NOT_FOUND),
            (io::ErrorKind::PermissionDenied, DENIED),
            (io::ErrorKind::IsADirectory, OTHER),
            (io::ErrorKind::Interrupted, OTHER),
        ];
        for (failure, kind) in kinds {
            fail_with(&io::Error::from(failure));
            assert_eq!(jolt_fs_error_kind(), f64::from(kind));
        }
    }
}
