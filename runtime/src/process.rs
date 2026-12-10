//! The program as the system started it: what it was started with, and
//! the way out of it.
// projects #the-program-entry

use std::env;
use std::io::{self, Write};
use std::process;

use crate::string::{self, JoltString};

/// Writes what the program was started with under the number `index` to
/// `result`: the path of the program for 0, and its arguments from 1 on.
/// Writes `null` where there is none.
///
/// # Safety
///
/// `result` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_os_argument(index: f64, result: *mut JoltString) {
    let given = env::args_os().nth(index as usize);
    let given = given.map(|given| string::new(given.to_string_lossy().as_bytes()));
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(given.unwrap_or_else(JoltString::null)) };
}

/// Ends the program at once with `code` as its exit code.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_process_exit(code: f64) -> ! {
    let _ = io::stdout().flush();
    let code = if code.is_nan() { 0 } else { code as i32 };
    process::exit(code)
}
