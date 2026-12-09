//! How a program stops on a bug.

use std::io::{self, Write};
use std::process;
use std::slice;

/// What the program's exit code is after a bug: the code `sysexits.h`
/// gives to an error inside the software itself.
const EXIT_CODE: i32 = 70;

/// Writes `message` to the error output and ends the program.
///
/// # Safety
///
/// `message` must point to `length` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_bug(message: *const u8, length: usize) -> ! {
    // SAFETY: the caller promises the range is readable.
    let message = unsafe { slice::from_raw_parts(message, length) };
    let _ = io::stdout().flush();
    let _ = io::stderr().write_all(message);
    process::exit(EXIT_CODE)
}
