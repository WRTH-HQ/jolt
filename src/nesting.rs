//! How deep code may nest, and the room the compiler's walks over it need.
//! Every walk over a tree goes as deep as the code is nested, so the parser
//! turns away code nested deeper than [`DEEPEST`], and [`with_room`] gives
//! the walks a stack that takes code that deep.

use std::panic;
use std::thread;

/// The most levels of code inside one another that the parser reads.
pub(crate) const DEEPEST: u32 = 5000;

const STACK_BYTES: usize = 256 * 1024 * 1024;

/// Runs `work` where a walk over code nested [`DEEPEST`] levels has room.
pub(crate) fn with_room<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        let worker = thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, work)
            .expect("the system starts a thread");
        match worker.join() {
            Ok(done) => done,
            Err(panic) => panic::resume_unwind(panic),
        }
    })
}
