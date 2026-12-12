//! How a program stops on a bug.

use std::io::{self, Write};
use std::process;
use std::slice;

const EXIT_CODE: i32 = 70;

/// Writes `message` to the error output and ends the program.
///
/// # Safety
///
/// `message` must point to `length` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn jolt_bug(message: *const u8, length: usize) -> ! {
    // SAFETY: the caller promises the range is readable.
    let message = unsafe { slice::from_raw_parts(message, length) };
    if crate::isolate::is_isolated() {
        let text = String::from_utf8_lossy(message);
        let first = text.lines().next().unwrap_or("").trim().to_owned();
        crate::isolate::raise(first);
    }
    crate::console::stopping();
    let _ = io::stderr().write_all(message);
    process::exit(EXIT_CODE)
}

/// Writes that the program stopped itself with `message` at `place`, and
/// ends the program as a bug does.
///
/// # Safety
///
/// `message` must point to `length` readable bytes, and `place` to
/// `place_length`.
// errors #errors-and-bugs-are-different-things
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn jolt_panic(
    message: *const u8,
    length: usize,
    place: *const u8,
    place_length: usize,
) -> ! {
    // SAFETY: the caller promises both ranges are readable.
    let (message, place) = unsafe {
        (
            slice::from_raw_parts(message, length),
            slice::from_raw_parts(place, place_length),
        )
    };
    if crate::isolate::is_isolated() {
        let text = String::from_utf8_lossy(message).into_owned();
        crate::isolate::raise(text);
    }
    crate::console::stopping();
    let mut error = io::stderr();
    let _ = error.write_all(b"bug[panic]: ");
    let _ = error.write_all(message);
    let _ = error.write_all(b"\n --> ");
    let _ = error.write_all(place);
    let _ = error.write_all(b"\n");
    process::exit(EXIT_CODE)
}

/// Ends the program as one that failed: `main` returned an error, which
/// has been printed.
// errors #main
#[unsafe(no_mangle)]
pub extern "C" fn jolt_failed() -> ! {
    crate::console::stopping();
    process::exit(1)
}
