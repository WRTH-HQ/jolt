//! `console.log` and the calls that write a line as it does.
//!
//! The compiler turns one `console.log(a, b)` into a call for each value
//! with [`jolt_console_log_space`] between them and
//! [`jolt_console_log_end`] after the last. An object is put together
//! first, as a [`Shown`]. Each call takes the stream the line goes to:
//! [`ERRORS`] for `console.error` and `console.warn`, anything else for
//! standard output.

use std::io::{self, Write};

use crate::number;
use crate::show::{self, Shown};
use crate::string;

/// The stream number of standard error.
const ERRORS: u32 = 2;

/// Writes to standard output, or to standard error when `stream` is
/// [`ERRORS`]. A program whose output is closed keeps running, as it does
/// when it prints nothing.
fn write(stream: u32, bytes: &[u8]) {
    let _ = match stream {
        ERRORS => io::stderr().lock().write_all(bytes),
        _ => io::stdout().lock().write_all(bytes),
    };
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_number(stream: u32, value: f64) {
    write(stream, number::printed(value).as_bytes());
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_f32(stream: u32, value: f32) {
    write(stream, number::f32_printed(value).as_bytes());
}

/// Writes a signed integer of any size.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_integer(stream: u32, value: i64) {
    write(stream, value.to_string().as_bytes());
}

/// Writes an unsigned integer of any size.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_unsigned(stream: u32, value: u64) {
    write(stream, value.to_string().as_bytes());
}

/// `value` is 0 for `false` and 1 for `true`.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_boolean(stream: u32, value: u8) {
    write(stream, if value == 0 { b"false" } else { b"true" });
}

/// # Safety
///
/// `text` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_console_log_string(stream: u32, text: *const u8, length: usize) {
    // SAFETY: the caller promises it is a live string of that length.
    write(stream, unsafe { string::bytes(text, length) });
}

/// Writes an object that was put together as a [`Shown`].
///
/// # Safety
///
/// `shown` must come from [`show::jolt_shown_new`] and not be finished
/// before, with every object in it closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_console_log_shown(stream: u32, shown: *mut Shown) {
    // SAFETY: the caller promises all of it.
    write(stream, unsafe { show::finish(shown) }.as_bytes());
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_space(stream: u32) {
    write(stream, b" ");
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_end(stream: u32) {
    write(stream, b"\n");
}
