//! The tests of a test file, for `std/test`: what each one is called,
//! whether it failed, and the count at the end.
// projects #tests

use std::io::{self, Write};
use std::process;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::string::text;

/// How many tests have run, and how many of them failed.
static RAN: AtomicUsize = AtomicUsize::new(0);
static FAILED: AtomicUsize = AtomicUsize::new(0);
/// Whether the test that is running has failed already.
static FAILING: AtomicBool = AtomicBool::new(false);

/// The name of the test that is running. A test that waits goes on on
/// any thread.
static NAME: Mutex<String> = Mutex::new(String::new());

fn name() -> std::sync::MutexGuard<'static, String> {
    NAME.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_line(line: &str) {
    let mut output = io::stdout().lock();
    let _ = output.write_all(line.as_bytes());
    let _ = output.write_all(b"\n");
}

/// Notes that the test called `name` starts.
///
/// # Safety
///
/// `name` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_test_start(name: *const u8, length: usize) {
    // SAFETY: the caller promises a live string of that length.
    let name = unsafe { text(name, length) };
    name.clone_into(&mut self::name());
    FAILING.store(false, Ordering::Relaxed);
}

/// Notes that the test that is running found something wrong. The first
/// time, writes the line that says the test failed: what was wrong is
/// written after it by the code that found it.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_test_fail() {
    if !FAILING.swap(true, Ordering::Relaxed) {
        write_line(&format!("FAIL {}", self::name()));
    }
}

/// Notes that the test that is running is done, and writes that it
/// passed when nothing was wrong.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_test_end() {
    RAN.fetch_add(1, Ordering::Relaxed);
    if FAILING.load(Ordering::Relaxed) {
        FAILED.fetch_add(1, Ordering::Relaxed);
    } else {
        write_line(&format!("ok   {}", self::name()));
    }
}

/// Writes how the tests of the program went, when it ran any, and ends
/// the program as one that failed when one of them did.
pub(crate) fn finish() {
    let (ran, failed) = (RAN.load(Ordering::Relaxed), FAILED.load(Ordering::Relaxed));
    if ran == 0 {
        return;
    }
    let tests = if ran == 1 { "test" } else { "tests" };
    write_line(&format!("{ran} {tests}, {failed} failed"));
    if failed > 0 {
        crate::console::stopping();
        process::exit(1);
    }
}
