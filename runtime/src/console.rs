//! `console.log`.
//!
//! The compiler turns one `console.log(a, b)` into a call for each value
//! with [`jolt_console_log_space`] between them and
//! [`jolt_console_log_end`] after the last.

use std::io::{self, Write};

use crate::number;
use crate::string;

/// Writes to standard output. A program whose output is closed keeps
/// running, as it does when it prints nothing.
fn write(bytes: &[u8]) {
    let _ = io::stdout().lock().write_all(bytes);
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_number(value: f64) {
    // `console.log` is the one place that shows the sign of a zero.
    if value == 0.0 && value.is_sign_negative() {
        write(b"-0");
    } else {
        write(number::text(value).as_bytes());
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_f32(value: f32) {
    if value == 0.0 && value.is_sign_negative() {
        write(b"-0");
    } else {
        write(number::f32_text(value).as_bytes());
    }
}

/// Writes a signed integer of any size.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_integer(value: i64) {
    write(value.to_string().as_bytes());
}

/// Writes an unsigned integer of any size.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_unsigned(value: u64) {
    write(value.to_string().as_bytes());
}

/// `value` is 0 for `false` and 1 for `true`.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_boolean(value: u8) {
    write(if value == 0 { b"false" } else { b"true" });
}

/// # Safety
///
/// `text` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_console_log_string(text: *const u8, length: usize) {
    // SAFETY: the caller promises it is a live string of that length.
    write(unsafe { string::bytes(text, length) });
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_space() {
    write(b" ");
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_end() {
    write(b"\n");
}
