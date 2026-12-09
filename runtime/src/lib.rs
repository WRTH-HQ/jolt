//! The code every Jolt program is linked with.
//!
//! The compiler builds this crate into a static library and keeps it inside
//! the `jolt` tool. Compiled programs call the `jolt_` functions; nothing
//! else here is visible to them.

mod bug;
mod console;
mod integer;
mod number;

pub use bug::jolt_bug;
pub use console::{
    jolt_console_log_boolean, jolt_console_log_end, jolt_console_log_integer,
    jolt_console_log_number, jolt_console_log_space, jolt_console_log_string,
    jolt_console_log_unsigned,
};
pub use integer::jolt_integer_power;
pub use number::jolt_number_power;

use std::slice;

/// Whether two strings hold the same bytes.
///
/// # Safety
///
/// `left` must point to `left_length` readable bytes and `right` to
/// `right_length` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_string_equal(
    left: *const u8,
    left_length: usize,
    right: *const u8,
    right_length: usize,
) -> u8 {
    // SAFETY: the caller promises both ranges are readable.
    let (left, right) = unsafe {
        (
            slice::from_raw_parts(left, left_length),
            slice::from_raw_parts(right, right_length),
        )
    };
    u8::from(left == right)
}
