//! Crash containment for `isolate`: catches runtime bugs and `panic(...)`
//! calls inside an isolated function or task and turns them into an error
//! message while poisoning any `Shared` write-locks held during the crash.
// errors #containing-a-bug-to-one-task

use std::cell::Cell;
use std::panic::{self, AssertUnwindSafe};

use crate::memory;
use crate::shared;
use crate::string::{self, JoltString};

struct CrashMessage(String);

thread_local! {
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}

pub(crate) fn is_isolated() -> bool {
    DEPTH.with(|depth| depth.get() > 0)
}

pub(crate) fn raise(message: String) -> ! {
    panic::resume_unwind(Box::new(CrashMessage(message)))
}

pub(crate) fn run_guarded<F: FnOnce()>(f: F) -> Result<(), String> {
    let shared_depth = shared::held_count();
    DEPTH.with(|depth| depth.set(depth.get() + 1));
    let outcome = panic::catch_unwind(AssertUnwindSafe(f));
    DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
    match outcome {
        Ok(()) => Ok(()),
        Err(payload) => {
            shared::poison_and_unlock_since(shared_depth);
            memory::note_crash();
            let message = if let Some(crash) = payload.downcast_ref::<CrashMessage>() {
                crash.0.clone()
            } else if let Some(text) = payload.downcast_ref::<&str>() {
                (*text).to_owned()
            } else if let Some(text) = payload.downcast_ref::<String>() {
                text.clone()
            } else {
                "isolated task crashed".to_owned()
            };
            Err(message)
        }
    }
}

/// Runs `func(env, out)` inside an isolation boundary. Returns `1` when
/// `func` completes normally, or `0` when a bug or `panic` occurred, in
/// which case a newly allocated message string is written to `err_out`.
///
/// # Safety
///
/// `func` must be callable with `(env, out)` and `err_out` must point to
/// writable storage for a [`JoltString`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_isolate_run(
    func: unsafe extern "C-unwind" fn(*mut u8, *mut u8),
    env: *mut u8,
    out: *mut u8,
    err_out: *mut JoltString,
) -> u8 {
    // SAFETY: the caller promises `func` is valid for `(env, out)`.
    match run_guarded(|| unsafe { func(env, out) }) {
        Ok(()) => 1,
        Err(message) => {
            let text = string::new(message.as_bytes());
            // SAFETY: the caller promises `err_out` is writable.
            unsafe { err_out.write(text) };
            0
        }
    }
}
