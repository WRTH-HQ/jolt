//! The program as the system started it: the arguments it was given, and
//! the way out of it.
// projects #the-program-entry

use std::env;
use std::io::{self, Write};
use std::process;

use crate::string::{self, JoltString};

/// What `process.argv` starts with, where Node has the path of `node`.
const TOOL: &str = "jolt";

/// Writes the argument with the number `index` to `result` and returns 1,
/// or returns 0 when the program was given no such argument. The first
/// is [`TOOL`] and the second the program as it was started, so that
/// what follows the program's name starts at 2, as in Node.
///
/// # Safety
///
/// `result` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_process_argument(index: usize, result: *mut JoltString) -> u8 {
    let argument = match index {
        0 => Some(TOOL.to_owned()),
        index => {
            let given = env::args_os().nth(index - 1);
            given.map(|given| given.to_string_lossy().into_owned())
        }
    };
    let Some(argument) = argument else {
        return 0;
    };
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(string::new(argument.as_bytes())) };
    1
}

/// Ends the program at once with `code` as its exit code.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_process_exit(code: f64) -> ! {
    let _ = io::stdout().flush();
    let code = if code.is_nan() { 0 } else { code as i32 };
    process::exit(code)
}
