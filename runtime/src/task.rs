//! Tasks: what a call of an `async` function starts, and what runs them.
//!
//! A task is one block of memory. A task of the program is a coroutine:
//! the block holds its variables between the places it waits at, and
//! starts with two addresses that the compiled code keeps for going on
//! with it and for ending it early. A task of the runtime, such as a
//! timer, has a block that starts the same way and has no code. After
//! those two addresses comes the [`Header`], which this module keeps, and
//! after the header the value the task gives, which the compiled code
//! writes and reads.
//!
//! A promise is the address of the block, and has one owner. Letting go
//! of it ends the task where it waits: the compiled code lets go of what
//! the task holds, which ends the tasks it is waiting for in turn.
//!
//! Tasks run on the thread the program started on, one at a time: a task
//! goes on until it waits or ends, and then the one that has waited
//! longest goes on.
// concurrency #starting-tasks

use std::alloc::{self, Layout};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{self, Write};
use std::process;
use std::thread;
use std::time::{Duration, Instant};

use crate::memory;

mod channel;
mod group;

pub use channel::{
    jolt_channel_close, jolt_channel_closed, jolt_channel_new, jolt_channel_receive,
    jolt_channel_release, jolt_channel_retain, jolt_channel_send,
};
pub use group::jolt_tasks_group;

/// What the compiled code keeps at the start of a coroutine's block.
const CODE: usize = 2 * size_of::<usize>();

/// How a block is laid out before its first byte: its size, kept for
/// freeing it. The block itself is aligned as a coroutine asks.
const BEFORE: usize = 16;
const ALIGN: usize = 16;

/// The exit code of a program that stopped on a bug.
const BUG: i32 = 70;

/// What a task is doing.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
enum State {
    /// It has not given its value yet.
    Going = 0,
    /// Its value is in its block, for the one that waits for it.
    Done = 1,
    /// Its value was taken out of its block.
    Taken = 2,
}

/// What the runtime keeps of a task, after the code's two addresses.
#[repr(C)]
struct Header {
    state: State,
    /// The task that waits for this one, to go on when it is done.
    waiter: *mut u8,
    /// What the block is: a coroutine of the program, or a task of the
    /// runtime, which has no code.
    kind: Kind,
    /// When a timer is due, counted from the start of the program. For a
    /// group, how far into its block what it keeps of its tasks starts.
    due: u64,
}

/// What the block of a task is.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
enum Kind {
    Coroutine = 0,
    Timer = 1,
    Group = 2,
    /// A value on its way into a channel.
    Send = 3,
    /// A value on its way out of a channel.
    Receive = 4,
}

/// What goes on with a coroutine, and what ends it early: the compiled
/// code gives both when the program starts.
#[derive(Clone, Copy)]
struct Code {
    resume: unsafe extern "C" fn(*mut u8),
    destroy: unsafe extern "C" fn(*mut u8),
}

#[derive(Default)]
struct Tasks {
    code: Option<Code>,
    /// The tasks that can go on, the one that has waited longest first.
    ready: VecDeque<*mut u8>,
    /// The timers that are not due yet, the next one first.
    timers: Vec<*mut u8>,
    started: Option<Instant>,
}

thread_local! {
    static TASKS: RefCell<Tasks> = RefCell::new(Tasks::default());
}

/// # Safety
///
/// `task` must be the block of a task that has not been freed.
unsafe fn header<'a>(task: *mut u8) -> &'a mut Header {
    // SAFETY: the header follows the two addresses of the code, and the
    // caller promises the block is live.
    unsafe { &mut *task.add(CODE).cast::<Header>() }
}

/// Room for a task whose block is `size` bytes.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_task_room(size: usize) -> *mut u8 {
    let layout = Layout::from_size_align(size + BEFORE, ALIGN).expect("a task is small");
    // SAFETY: the layout has a size above zero.
    let room = unsafe { alloc::alloc(layout) };
    if room.is_null() {
        alloc::handle_alloc_error(layout);
    }
    memory::made();
    // SAFETY: the room starts with `BEFORE` bytes for the size.
    unsafe {
        room.cast::<usize>().write(size);
        room.add(BEFORE)
    }
}

/// Frees the block of a task.
///
/// # Safety
///
/// `block` must come from [`jolt_task_room`] and not be freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_free(block: *mut u8) {
    if block.is_null() {
        return;
    }
    // SAFETY: the size is kept in front of the block.
    unsafe {
        let room = block.sub(BEFORE);
        let size = room.cast::<usize>().read();
        let layout = Layout::from_size_align(size + BEFORE, ALIGN).expect("a task is small");
        memory::freed();
        alloc::dealloc(room, layout);
    }
}

/// Notes what goes on with a coroutine and what ends one early.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_tasks_code(
    resume: unsafe extern "C" fn(*mut u8),
    destroy: unsafe extern "C" fn(*mut u8),
) {
    TASKS.with_borrow_mut(|tasks| {
        tasks.code = Some(Code { resume, destroy });
        tasks.started.get_or_insert_with(Instant::now);
    });
}

/// Sets up the header of a task that has just started.
///
/// # Safety
///
/// `task` must be the block of a task, with room for its header.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_begin(task: *mut u8) {
    // SAFETY: the caller promises room for the header.
    unsafe {
        task.add(CODE).cast::<Header>().write(Header {
            state: State::Going,
            waiter: std::ptr::null_mut(),
            kind: Kind::Coroutine,
            due: 0,
        });
    }
}

/// Whether `task` has given its value: 1 when it has.
///
/// # Safety
///
/// `task` must be a task that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_done(task: *mut u8) -> u8 {
    // SAFETY: the caller promises a live task.
    u8::from(unsafe { header(task) }.state != State::Going)
}

/// Makes `waiter`, which is about to stop and wait, the task that goes
/// on when `task` is done.
///
/// # Safety
///
/// Both must be tasks that have not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_await(waiter: *mut u8, task: *mut u8) {
    // SAFETY: the caller promises live tasks.
    let awaited = unsafe { header(task) };
    awaited.waiter = waiter;
    if awaited.state != State::Going {
        TASKS.with_borrow_mut(|tasks| tasks.ready.push_back(waiter));
    }
}

/// Puts `task`, which is about to stop before its first line, in the
/// line of those that can go on: it starts as a task of its own, after
/// the ones that were ready before it.
///
/// # Safety
///
/// `task` must be a task that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_later(task: *mut u8) {
    TASKS.with_borrow_mut(|tasks| tasks.ready.push_back(task));
}

/// Notes that `task` has written its value, and lets the task that waits
/// for it go on.
///
/// # Safety
///
/// `task` must be a task that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_finished(task: *mut u8) {
    // SAFETY: the caller promises a live task.
    let done = unsafe { header(task) };
    done.state = State::Done;
    let waiter = done.waiter;
    if waiter.is_null() {
        return;
    }
    // SAFETY: a task that waits has not been freed: letting go of the
    // task it waits for comes first, and takes it out of there.
    unsafe {
        match header(waiter).kind {
            Kind::Group => group::member_done(waiter),
            Kind::Coroutine | Kind::Timer | Kind::Send | Kind::Receive => {
                TASKS.with_borrow_mut(|tasks| tasks.ready.push_back(waiter));
            }
        }
    }
}

/// Notes that the value of `task` has been taken out of its block.
///
/// # Safety
///
/// `task` must be a task that is done and not freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_take(task: *mut u8) {
    // SAFETY: the caller promises a live task.
    unsafe { header(task) }.state = State::Taken;
}

/// Whether the block of `task` still holds a value nobody took: 1 when
/// it does. The task lets go of that value as it ends.
///
/// # Safety
///
/// `task` must be a task that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_holds_value(task: *mut u8) -> u8 {
    // SAFETY: the caller promises a live task.
    u8::from(unsafe { header(task) }.state == State::Done)
}

/// Lets go of a promise: its task ends where it waits, and its block is
/// freed. No task waits for it any more. Nothing is done for no promise.
///
/// # Safety
///
/// `task` must be null or a task that has not been freed, and its owner
/// must not use it again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_release(task: *mut u8) {
    if task.is_null() {
        return;
    }
    // SAFETY: the caller promises a live task.
    let let_go = unsafe { header(task) };
    let_go.waiter = std::ptr::null_mut();
    match let_go.kind {
        Kind::Timer => {
            TASKS.with_borrow_mut(|tasks| tasks.timers.retain(|&timer| timer != task));
            // SAFETY: a task of the runtime is a block of its own.
            unsafe { jolt_task_free(task) };
            return;
        }
        Kind::Group => {
            // SAFETY: the caller promises a live task that it owns.
            unsafe { group::release(task) };
            return;
        }
        Kind::Send | Kind::Receive => {
            // SAFETY: as above.
            unsafe { channel::release(task) };
            return;
        }
        Kind::Coroutine => {}
    }
    let code = TASKS.with_borrow(|tasks| tasks.code);
    let code = code.expect("the program gives its code before it starts a task");
    // The task may be in the line of those that can go on.
    TASKS.with_borrow_mut(|tasks| tasks.ready.retain(|&ready| ready != task));
    // SAFETY: the task is a coroutine that waits, and ending it frees it.
    unsafe { (code.destroy)(task) };
}

/// Runs tasks until `task` is done.
///
/// # Safety
///
/// `task` must be a task that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_tasks_run(task: *mut u8) {
    // SAFETY: the caller promises a live task.
    while unsafe { header(task) }.state == State::Going {
        let next = TASKS.with_borrow_mut(|tasks| tasks.ready.pop_front());
        if let Some(next) = next {
            // SAFETY: a task in the line waits, and has not been freed:
            // letting go of one takes it out of the line.
            unsafe {
                if header(next).kind == Kind::Group {
                    group::run(next);
                    continue;
                }
                let code = TASKS.with_borrow(|tasks| tasks.code);
                let code = code.expect("the program gives its code before it starts a task");
                (code.resume)(next);
            }
            continue;
        }
        if !next_timer() {
            stuck();
        }
    }
}

/// Waits for the timer that is due next, and lets the task that waits
/// for it go on. `false` when there is no timer.
fn next_timer() -> bool {
    let next = TASKS.with_borrow(|tasks| tasks.timers.first().copied());
    let Some(timer) = next else {
        return false;
    };
    // SAFETY: a timer in the list has not been freed: letting go of one
    // takes it out of the list.
    let due = unsafe { header(timer) }.due;
    let now = now();
    if due > now {
        thread::sleep(Duration::from_nanos(due - now));
    }
    TASKS.with_borrow_mut(|tasks| tasks.timers.remove(0));
    // SAFETY: as above.
    unsafe { jolt_task_finished(timer) };
    true
}

/// How long the program has run, in nanoseconds.
fn now() -> u64 {
    let started = TASKS.with_borrow_mut(|tasks| *tasks.started.get_or_insert_with(Instant::now));
    u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Ends the program: the task it waits for waits itself, and nothing is
/// left that could let it go on.
fn stuck() -> ! {
    let _ = io::stdout().flush();
    let message = "bug[stuck]: every task is waiting, and nothing is left to wake one\n";
    let _ = io::stderr().write_all(message.as_bytes());
    process::exit(BUG)
}

/// A task that is done once `milliseconds` have passed. It gives nothing.
// projects #the-standard-library
#[unsafe(no_mangle)]
pub extern "C" fn jolt_time_sleep(milliseconds: f64) -> *mut u8 {
    let wait = if milliseconds.is_finite() && milliseconds > 0.0 {
        (milliseconds * 1_000_000.0) as u64
    } else {
        0
    };
    let task = jolt_task_room(CODE + size_of::<Header>());
    let due = now().saturating_add(wait);
    // SAFETY: the room is that of the code's two addresses and a header.
    unsafe {
        task.cast::<[usize; 2]>().write([0, 0]);
        task.add(CODE).cast::<Header>().write(Header {
            state: State::Going,
            waiter: std::ptr::null_mut(),
            kind: Kind::Timer,
            due,
        });
    }
    TASKS.with_borrow_mut(|tasks| {
        // SAFETY: every timer in the list is live.
        let later = |&timer: &*mut u8| unsafe { header(timer) }.due > due;
        let at = tasks.timers.iter().position(later);
        tasks.timers.insert(at.unwrap_or(tasks.timers.len()), task);
    });
    task
}

#[cfg(test)]
mod tests {
    use super::{
        CODE, Header, jolt_task_begin, jolt_task_done, jolt_task_finished, jolt_task_free,
        jolt_task_holds_value, jolt_task_release, jolt_task_room, jolt_task_take, jolt_tasks_run,
        jolt_time_sleep,
    };

    #[test]
    fn a_task_is_done_once_it_has_written_its_value() {
        let task = jolt_task_room(CODE + size_of::<Header>());
        // SAFETY: the block has room for a header, and is freed once.
        unsafe {
            jolt_task_begin(task);
            assert_eq!(jolt_task_done(task), 0);
            jolt_task_finished(task);
            assert_eq!((jolt_task_done(task), jolt_task_holds_value(task)), (1, 1));
            jolt_task_take(task);
            assert_eq!((jolt_task_done(task), jolt_task_holds_value(task)), (1, 0));
            jolt_task_free(task);
        }
    }

    #[test]
    fn a_timer_is_done_when_it_is_due() {
        let timer = jolt_time_sleep(1.0);
        // SAFETY: the timer is live until it is let go of.
        unsafe {
            assert_eq!(jolt_task_done(timer), 0);
            jolt_tasks_run(timer);
            assert_eq!(jolt_task_done(timer), 1);
            jolt_task_release(timer);
        }
    }

    #[test]
    fn a_timer_that_is_let_go_of_is_not_waited_for() {
        let long = jolt_time_sleep(60_000.0);
        let short = jolt_time_sleep(1.0);
        // SAFETY: each timer is live until it is let go of.
        unsafe {
            jolt_task_release(long);
            jolt_tasks_run(short);
            jolt_task_release(short);
        }
    }
}
