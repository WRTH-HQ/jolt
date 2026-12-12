//! Files and directories for `std/fs`.
// projects #the-standard-library

use std::cell::{Cell, RefCell};
use std::fs;
use std::io;
use std::path::Path;
use std::ptr;

use crate::array;
use crate::memory;
use crate::string::{self, JoltString, text};

const OK: u8 = 0;
const NOT_FOUND: u8 = 1;
const DENIED: u8 = 2;
const NOT_TEXT: u8 = 3;
const OTHER: u8 = 4;

thread_local! {
    /// What went wrong the last time a file could not be read or
    /// written.
    static ERROR: RefCell<String> = const { RefCell::new(String::new()) };
    /// Which kind of failure that was (`0` when the last call succeeded).
    static KIND: Cell<u8> = const { Cell::new(OK) };
}

fn succeed() {
    KIND.set(OK);
}

fn fail(kind: u8, error: &str) {
    KIND.set(kind);
    ERROR.with(|last| error.clone_into(&mut last.borrow_mut()));
}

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
            Ok(text) => {
                succeed();
                Some(string::new(text.as_bytes()))
            }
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
        Ok(()) => {
            succeed();
            1
        }
        Err(error) => {
            fail_with(&error);
            0
        }
    }
}

/// Reads the raw bytes of the file at `path` into a `Bytes` array block.
/// Check `jolt_fs_error_kind() !== 0` to detect failure.
///
/// # Safety
/// `path` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_read_bytes(path: *const u8, length: usize) -> *mut u8 {
    // SAFETY: caller promises readable UTF-8 slice.
    let path = unsafe { text(path, length) };
    match fs::read(Path::new(path)) {
        Ok(bytes) => {
            succeed();
            array::from_bytes(&bytes)
        }
        Err(error) => {
            fail_with(&error);
            ptr::null_mut()
        }
    }
}

/// Writes `bytes` (`Bytes` array block) to the file at `path`.
///
/// # Safety
/// `path` must be a live string of `length` bytes and `bytes` must be null or a
/// live `Bytes` array block.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_write_bytes(path: *const u8, length: usize, bytes: *mut u8) -> u8 {
    // SAFETY: caller promises live path string and valid `Bytes` array.
    let path = unsafe { text(path, length) };
    let data = unsafe { array::as_bytes(bytes) };
    match fs::write(Path::new(path), data) {
        Ok(()) => {
            succeed();
            1
        }
        Err(error) => {
            fail_with(&error);
            0
        }
    }
}

struct DirList {
    entries: Vec<String>,
    index: usize,
}

/// Opens a sorted directory listing of `path`, returning a handle (or 0 on error).
///
/// # Safety
/// `path` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_readdir_open(path: *const u8, length: usize) -> usize {
    // SAFETY: caller promises live UTF-8 path.
    let path = unsafe { text(path, length) };
    match fs::read_dir(Path::new(path)) {
        Ok(iter) => {
            let mut entries = Vec::new();
            for entry in iter {
                match entry {
                    Ok(item) => {
                        if let Some(name) = item.file_name().to_str() {
                            entries.push(name.to_owned());
                        } else {
                            entries.push(item.file_name().to_string_lossy().into_owned());
                        }
                    }
                    Err(error) => {
                        fail_with(&error);
                        return 0;
                    }
                }
            }
            entries.sort();
            succeed();
            memory::made();
            Box::into_raw(Box::new(DirList { entries, index: 0 })) as usize
        }
        Err(error) => {
            fail_with(&error);
            0
        }
    }
}

/// Reads the next entry name from a `DirList` handle, or `null` when finished.
///
/// # Safety
/// `handle` must be a live handle from `jolt_fs_readdir_open` and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_readdir_next(handle: usize, out: *mut JoltString) {
    if handle == 0 {
        // SAFETY: `out` is writable.
        unsafe { out.write(JoltString::null()) };
        return;
    }
    // SAFETY: caller guarantees live handle.
    let list = unsafe { &mut *(handle as *mut DirList) };
    let next = list
        .entries
        .get(list.index)
        .map(|name| string::new(name.as_bytes()));
    if next.is_some() {
        list.index += 1;
    }
    // SAFETY: `out` is writable.
    unsafe { out.write(next.unwrap_or_else(JoltString::null)) };
}

/// Frees a `DirList` handle.
///
/// # Safety
/// `handle` must be 0 or a live handle from `jolt_fs_readdir_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_readdir_close(handle: usize) {
    if handle != 0 {
        // SAFETY: caller transfers ownership.
        let _ = unsafe { Box::from_raw(handle as *mut DirList) };
        memory::freed();
    }
}

/// Creates a directory and all missing parent directories.
///
/// # Safety
/// `path` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_create_dir(path: *const u8, length: usize) -> u8 {
    // SAFETY: caller promises live string.
    let path = unsafe { text(path, length) };
    match fs::create_dir_all(Path::new(path)) {
        Ok(()) => {
            succeed();
            1
        }
        Err(error) => {
            fail_with(&error);
            0
        }
    }
}

/// Removes a file at `path`.
///
/// # Safety
/// `path` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_remove_file(path: *const u8, length: usize) -> u8 {
    // SAFETY: caller promises live string.
    let path = unsafe { text(path, length) };
    match fs::remove_file(Path::new(path)) {
        Ok(()) => {
            succeed();
            1
        }
        Err(error) => {
            fail_with(&error);
            0
        }
    }
}

/// Removes a directory and all of its contents.
///
/// # Safety
/// `path` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_remove_dir(path: *const u8, length: usize) -> u8 {
    // SAFETY: caller promises live string.
    let path = unsafe { text(path, length) };
    match fs::remove_dir_all(Path::new(path)) {
        Ok(()) => {
            succeed();
            1
        }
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

/// Whether `path` points to a regular file.
///
/// # Safety
/// `path` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_is_file(path: *const u8, length: usize) -> u8 {
    // SAFETY: caller promises live string.
    let path = unsafe { text(path, length) };
    u8::from(Path::new(path).is_file())
}

/// Whether `path` points to a directory.
///
/// # Safety
/// `path` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_fs_is_dir(path: *const u8, length: usize) -> u8 {
    // SAFETY: caller promises live string.
    let path = unsafe { text(path, length) };
    u8::from(Path::new(path).is_dir())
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

/// Which kind of failure the last one with a file was: 0 for success, 1 for
/// not-found, 2 for permission denied, 3 for non-text, and 4 for any other.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_fs_error_kind() -> f64 {
    f64::from(KIND.get())
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::{DENIED, NOT_FOUND, OTHER, fail_with, jolt_fs_error_kind};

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
