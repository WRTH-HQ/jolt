//! Standard I/O streams and UTF-8 text encoding/decoding for `std/io`.
// projects #the-standard-library

use std::cell::{Cell, RefCell};
use std::io::{self, BufRead, Read, Write};
use std::ptr;
use std::slice;

use crate::array;
use crate::string::{self, JoltString};

const OK: u8 = 0;
const EOF: u8 = 1;
const BROKEN_PIPE: u8 = 2;
const NOT_TEXT: u8 = 3;
const OTHER: u8 = 4;

thread_local! {
    static ERROR: RefCell<String> = const { RefCell::new(String::new()) };
    static KIND: Cell<u8> = const { Cell::new(OK) };
}

fn succeed() {
    KIND.set(OK);
}

fn fail(kind: u8, message: &str) {
    KIND.set(kind);
    ERROR.with(|last| message.clone_into(&mut last.borrow_mut()));
}

fn fail_io(error: &io::Error) {
    let kind = match error.kind() {
        io::ErrorKind::UnexpectedEof => EOF,
        io::ErrorKind::BrokenPipe => BROKEN_PIPE,
        io::ErrorKind::InvalidData => NOT_TEXT,
        _ => OTHER,
    };
    fail(kind, &error.to_string());
}

/// Reads one line from stdin without trailing `\n` or `\r\n`.
/// Writes `JoltString::null()` on EOF (`kind == 0`) or error (`kind != 0`).
///
/// # Safety
/// `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_io_read_line(out: *mut JoltString) {
    let mut line = String::new();
    match io::stdin().lock().read_line(&mut line) {
        Ok(0) => {
            succeed();
            // SAFETY: `out` is promised writable.
            unsafe { out.write(JoltString::null()) };
        }
        Ok(_) => {
            if line.ends_with('\n') {
                line.pop();
                if line.ends_with('\r') {
                    line.pop();
                }
            }
            succeed();
            // SAFETY: `out` is promised writable.
            unsafe { out.write(string::new(line.as_bytes())) };
        }
        Err(error) => {
            fail_io(&error);
            // SAFETY: `out` is promised writable.
            unsafe { out.write(JoltString::null()) };
        }
    }
}

/// Reads all UTF-8 text from stdin into `out`.
///
/// # Safety
/// `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_io_read_all(out: *mut JoltString) {
    let mut buf = Vec::new();
    match io::stdin().lock().read_to_end(&mut buf) {
        Ok(_) => match std::str::from_utf8(&buf) {
            Ok(text) => {
                succeed();
                // SAFETY: `out` is promised writable.
                unsafe { out.write(string::new(text.as_bytes())) };
            }
            Err(error) => {
                fail(NOT_TEXT, &error.to_string());
                // SAFETY: `out` is promised writable.
                unsafe { out.write(JoltString::null()) };
            }
        },
        Err(error) => {
            fail_io(&error);
            // SAFETY: `out` is promised writable.
            unsafe { out.write(JoltString::null()) };
        }
    }
}

/// Reads all bytes from stdin into a `Bytes` array block.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_io_read_all_bytes() -> *mut u8 {
    let mut buf = Vec::new();
    match io::stdin().lock().read_to_end(&mut buf) {
        Ok(_) => {
            succeed();
            array::from_bytes(&buf)
        }
        Err(error) => {
            fail_io(&error);
            ptr::null_mut()
        }
    }
}

/// Writes `data..data+length` to stdout and flushes. Returns 1 on success, 0 on error.
///
/// # Safety
/// `data..data+length` must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_io_write_stdout(data: *const u8, length: usize) -> u8 {
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees readable slice.
        unsafe { slice::from_raw_parts(data, length) }
    };
    let mut out = io::stdout().lock();
    match out.write_all(bytes).and_then(|()| out.flush()) {
        Ok(()) => {
            succeed();
            1
        }
        Err(error) => {
            fail_io(&error);
            0
        }
    }
}

/// Writes `data..data+length` to stderr and flushes. Returns 1 on success, 0 on error.
///
/// # Safety
/// `data..data+length` must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_io_write_stderr(data: *const u8, length: usize) -> u8 {
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees readable slice.
        unsafe { slice::from_raw_parts(data, length) }
    };
    let mut out = io::stderr().lock();
    match out.write_all(bytes).and_then(|()| out.flush()) {
        Ok(()) => {
            succeed();
            1
        }
        Err(error) => {
            fail_io(&error);
            0
        }
    }
}

/// Encodes a UTF-8 string into a `Bytes` array block.
///
/// # Safety
/// `data..data+length` must be readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_io_encode_utf8(data: *const u8, length: usize) -> *mut u8 {
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees readable slice.
        unsafe { slice::from_raw_parts(data, length) }
    };
    array::from_bytes(bytes)
}

/// Decodes a `Bytes` array block as UTF-8 into `out` (`JoltString::null()` on invalid UTF-8).
///
/// # Safety
/// `bytes` must be null or a live `Bytes` block, and `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_io_decode_utf8(bytes: *mut u8, out: *mut JoltString) {
    // SAFETY: caller promises null or live `Bytes` block.
    let slice = unsafe { array::as_bytes(bytes) };
    match std::str::from_utf8(slice) {
        Ok(text) => {
            succeed();
            // SAFETY: `out` is promised writable.
            unsafe { out.write(string::new(text.as_bytes())) };
        }
        Err(error) => {
            fail(NOT_TEXT, &error.to_string());
            // SAFETY: `out` is promised writable.
            unsafe { out.write(JoltString::null()) };
        }
    }
}

/// # Safety
/// `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_io_error(out: *mut JoltString) {
    let error = ERROR.with(|last| string::new(last.borrow().as_bytes()));
    // SAFETY: `out` is promised writable.
    unsafe { out.write(error) };
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_io_error_kind() -> f64 {
    f64::from(KIND.get())
}
