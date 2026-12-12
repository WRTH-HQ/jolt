//! A check on the compiler's own work: that every string and every kept
//! closure a program makes is freed once, and not used after that.
//!
//! The check is off unless the program runs with `JOLT_CHECK_MEMORY` set,
//! which the compiler's tests do. With it on, what is freed is kept and
//! marked, so that a later use is seen and not left to chance.

use std::env;
use std::io::{self, Write};
use std::process;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use crate::test;

const EXIT_CODE: i32 = 71;

/// How many strings and closures are made and not yet freed.
static LIVE: AtomicIsize = AtomicIsize::new(0);
static CRASHED: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_checked() -> bool {
    static CHECKED: OnceLock<bool> = OnceLock::new();
    *CHECKED.get_or_init(|| env::var_os("JOLT_CHECK_MEMORY").is_some())
}

pub(crate) fn made() {
    LIVE.fetch_add(1, Ordering::Relaxed);
}

pub(crate) fn freed() {
    LIVE.fetch_sub(1, Ordering::Relaxed);
}

pub(crate) fn note_crash() {
    CRASHED.store(true, Ordering::Relaxed);
}

fn fail(message: &str) -> ! {
    crate::console::stopping();
    let _ = writeln!(io::stderr(), "memory check: {message}");
    process::exit(EXIT_CODE)
}

/// Ends the program: `what`, a string or a closure, was used after it
/// was freed.
pub(crate) fn used_after_free(what: &str) -> ! {
    fail(&format!("a {what} was used after it was freed"))
}

/// Called when `main` has returned. A program that ran tests says how
/// they went. Ends the program with an error when the check is on and a
/// string or a closure was never freed.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_end() {
    // projects #tests
    test::finish();
    if !is_checked() || CRASHED.load(Ordering::Relaxed) {
        return;
    }
    let live = LIVE.load(Ordering::Relaxed);
    if live != 0 {
        fail(&format!(
            "{live} strings or closures were made and never freed"
        ));
    }
}
