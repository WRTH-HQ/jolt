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
//! Tasks run on every core. The thread the program started on and one
//! more thread for each other core take the task that has waited longest
//! from one line, and run it until it waits or ends. What the runtime
//! keeps of every task is behind one lock, the scheduler's: a task's
//! code runs without it.
// concurrency #starting-tasks

use std::alloc::{self, Layout};
use std::collections::VecDeque;
use std::io::Write;
use std::process;
use std::sync::{Condvar, Mutex, MutexGuard, Once};
use std::thread;
use std::time::{Duration, Instant};

use crate::memory;

mod abort;
mod channel;
mod group;
pub(crate) mod io;
mod set;

pub use abort::{
    jolt_abort_aborted, jolt_abort_new, jolt_abort_reason, jolt_abort_release, jolt_abort_retain,
    jolt_abort_trigger, jolt_abort_wait,
};
pub use channel::{
    jolt_channel_close, jolt_channel_closed, jolt_channel_new, jolt_channel_receive,
    jolt_channel_release, jolt_channel_retain, jolt_channel_send,
};
pub use group::jolt_tasks_group;
pub use set::{jolt_taskset_add, jolt_taskset_join, jolt_taskset_new, jolt_taskset_release};

const CODE: usize = 2 * size_of::<usize>();

const BEFORE: usize = 16;
const ALIGN: usize = 16;

const BUG: i32 = 70;

const STACK: usize = 8 << 20;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum State {
    /// It has not given its value yet.
    Going = 0,
    /// Its value is in its block, for the one that waits for it.
    Done = 1,
    /// Its value was taken out of its block.
    Taken = 2,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Run {
    /// A thread is running it.
    Running = 0,
    /// It waits for something, and nothing runs it until that is there.
    Waiting = 1,
    /// It is in the line of tasks that can go on.
    Queued = 2,
    /// It is being ended: nothing puts it in the line again.
    Ended = 3,
}

#[repr(C)]
struct Header {
    state: State,
    run: Run,
    /// What the block is: a coroutine of the program, or a task of the
    /// runtime, which has no code.
    kind: Kind,
    /// The task that waits for this one, to go on when it is done.
    waiter: *mut u8,
    /// When a timer is due, counted from the start of the program. For a
    /// group or a task of a channel, how far into its block what it
    /// keeps starts.
    due: u64,
    /// The rest of the four words, after which the compiled code keeps
    /// the value the task gives.
    _rest: u64,
}

const _: () = assert!(size_of::<Header>() == 4 * size_of::<u64>());

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    Coroutine = 0,
    Timer = 1,
    Group = 2,
    /// A value on its way into a channel.
    Send = 3,
    /// A value on its way out of a channel.
    Receive = 4,
    /// A changing set of tasks, which is never done.
    Set = 5,
    /// What waits for a set of tasks to have no task left.
    Join = 6,
    /// A coroutine that unwound from a crash inside `isolate`.
    Crashed = 7,
    /// An async I/O operation waiting on the reactor or a connect worker.
    Io = 8,
    /// A task waiting for an `AbortController` to abort.
    Abort = 9,
}

type CrashHandler = unsafe extern "C" fn(*mut u8, *const crate::string::JoltString);

#[derive(Clone, Copy)]
struct Code {
    resume: unsafe extern "C-unwind" fn(*mut u8),
    destroy: unsafe extern "C" fn(*mut u8),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Task(*mut u8);

// SAFETY: a task is reached from any thread, and what the runtime keeps
// of it is changed only under the scheduler's lock.
unsafe impl Send for Task {}

struct Tasks {
    code: Option<Code>,
    /// The tasks that can go on, the one that has waited longest first.
    ready: VecDeque<Task>,
    /// The timers that are not due yet, the next one first.
    timers: Vec<Task>,
    /// Isolated tasks paired with the callback that writes `Err(CrashError)`
    /// into the task's result slot when the task or a child it awaits crashes.
    isolated: Vec<(usize, CrashHandler)>,
    /// How many threads are running a task.
    busy: usize,
    /// How many async I/O operations are currently in flight outside the ready queue.
    io_pending: usize,
}

static SCHEDULER: Mutex<Tasks> = Mutex::new(Tasks {
    code: None,
    ready: VecDeque::new(),
    timers: Vec::new(),
    isolated: Vec::new(),
    busy: 0,
    io_pending: 0,
});

/// Woken whenever a task changes where it is, for the threads that wait
/// for work, for a task to stop running, or for the program's task to be
/// done.
static CHANGED: Condvar = Condvar::new();

fn started() -> Instant {
    static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *STARTED.get_or_init(Instant::now)
}

/// The scheduler, locked. A thread that stopped while it held the lock
/// stopped the whole program, so the lock is never left poisoned for
/// another to see.
fn lock() -> MutexGuard<'static, Tasks> {
    SCHEDULER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn wait(tasks: MutexGuard<'static, Tasks>, limit: Option<Duration>) -> MutexGuard<'static, Tasks> {
    match limit {
        Some(limit) => {
            let (tasks, _) = CHANGED
                .wait_timeout(tasks, limit)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tasks
        }
        None => CHANGED
            .wait(tasks)
            .unwrap_or_else(|poisoned| poisoned.into_inner()),
    }
}

/// # Safety
///
/// `task` must be the block of a task that has not been freed, and what
/// is read or changed of it must be under the scheduler's lock.
unsafe fn header<'a>(task: *mut u8) -> &'a mut Header {
    // SAFETY: the header follows the two addresses of the code, and the
    // caller promises the block is live.
    unsafe { &mut *task.add(CODE).cast::<Header>() }
}

/// Puts `task` in the line of tasks that can go on.
///
/// # Safety
///
/// `task` must be live, and `tasks` the locked scheduler.
unsafe fn queue(tasks: &mut Tasks, task: *mut u8) {
    // SAFETY: the caller promises a live task.
    unsafe { header(task) }.run = Run::Queued;
    tasks.ready.push_back(Task(task));
    CHANGED.notify_all();
}

/// Notes that `task` has written its value, and lets the task that waits
/// for it go on.
///
/// # Safety
///
/// `task` must be live, and `tasks` the locked scheduler.
unsafe fn finished_in(tasks: &mut Tasks, task: *mut u8) {
    // SAFETY: the caller promises a live task. One that waits has not
    // been freed: ending it lets go of what it waits for first, which
    // takes it out of there, under the same lock.
    unsafe {
        let done = header(task);
        done.state = State::Done;
        done.run = Run::Waiting;
        CHANGED.notify_all();
        let waiter = done.waiter;
        if waiter.is_null() || header(waiter).run != Run::Waiting {
            return;
        }
        match header(waiter).kind {
            Kind::Group => group::member_done(tasks, waiter),
            Kind::Set => set::member_done(tasks, waiter),
            _ => queue(tasks, waiter),
        }
    }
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
    resume: unsafe extern "C-unwind" fn(*mut u8),
    destroy: unsafe extern "C" fn(*mut u8),
) {
    started();
    lock().code = Some(Code { resume, destroy });
}

/// Registers `task` as an isolated task whose crashes invoke `on_crash`
/// with `(task, &message)` to store `Err(CrashError)` in the task result.
///
/// # Safety
///
/// `task` must be a live coroutine task whose result slot matches `on_crash`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_isolate(task: *mut u8, on_crash: CrashHandler) {
    lock().isolated.push((task as usize, on_crash));
}

/// Writes the header of a task of the runtime at `task`, which is going
/// and waits: the kind `kind`, and `due`.
///
/// # Safety
///
/// `task` must have room for the code's two addresses and a header.
unsafe fn runtime_task(task: *mut u8, kind: Kind, due: u64) {
    // SAFETY: the caller promises the room.
    unsafe {
        task.cast::<[usize; 2]>().write([0, 0]);
        task.add(CODE).cast::<Header>().write(Header {
            state: State::Going,
            run: Run::Waiting,
            kind,
            waiter: std::ptr::null_mut(),
            due,
            _rest: 0,
        });
    }
}

/// Sets up the header of a task that has just started: it runs on the
/// thread that called it.
///
/// # Safety
///
/// `task` must be the block of a task, with room for its header.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_begin(task: *mut u8) {
    // SAFETY: the caller promises room for the header, which nothing
    // else reaches before the task is returned.
    unsafe {
        task.add(CODE).cast::<Header>().write(Header {
            state: State::Going,
            run: Run::Running,
            kind: Kind::Coroutine,
            waiter: std::ptr::null_mut(),
            due: 0,
            _rest: 0,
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
    let _tasks = lock();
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
    let mut tasks = lock();
    // SAFETY: the caller promises live tasks.
    unsafe {
        header(task).waiter = waiter;
        if header(task).state == State::Going {
            header(waiter).run = Run::Waiting;
            CHANGED.notify_all();
        } else {
            queue(&mut tasks, waiter);
        }
    }
}

/// Puts `task`, which is about to stop before its first line, in the
/// line of those that can go on: it starts as a task of its own.
///
/// # Safety
///
/// `task` must be a task that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_later(task: *mut u8) {
    start_threads();
    // SAFETY: the caller promises a live task.
    unsafe { queue(&mut lock(), task) };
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
    unsafe { finished_in(&mut lock(), task) };
}

/// Notes that the value of `task` has been taken out of its block.
///
/// # Safety
///
/// `task` must be a task that is done and not freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_task_take(task: *mut u8) {
    let _tasks = lock();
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
    let _tasks = lock();
    // SAFETY: the caller promises a live task.
    u8::from(unsafe { header(task) }.state == State::Done)
}

/// The scheduler, locked, once `task` is not running: a task that is
/// being run on another thread is waited for until it stops.
///
/// # Safety
///
/// `task` must be a task that has not been freed.
unsafe fn when_stopped(task: *mut u8) -> MutexGuard<'static, Tasks> {
    let mut tasks = lock();
    // SAFETY: the caller promises a live task.
    while unsafe { header(task) }.run == Run::Running {
        tasks = wait(tasks, None);
    }
    tasks
}

/// Lets go of a promise: its task ends where it waits, and its block is
/// freed. A task that is running is waited for until it stops. No task
/// waits for it any more. Nothing is done for no promise.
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
    // SAFETY: the caller promises a live task that it owns.
    unsafe {
        let kind = header(task).kind;
        match kind {
            Kind::Group => return group::release(task),
            Kind::Send | Kind::Receive => return channel::release(task),
            Kind::Set => return set::jolt_taskset_release(task),
            Kind::Join => return set::release_join(task),
            Kind::Io => return io::release(task),
            Kind::Abort => return abort::release(task),
            Kind::Crashed => {
                let mut tasks = when_stopped(task);
                tasks.ready.retain(|&ready| ready != Task(task));
                tasks.isolated.retain(|&(addr, _)| addr != task as usize);
                drop(tasks);
                jolt_task_free(task);
                return;
            }
            Kind::Timer | Kind::Coroutine => {}
        }
        let mut tasks = when_stopped(task);
        let let_go = header(task);
        let_go.waiter = std::ptr::null_mut();
        let_go.run = Run::Ended;
        tasks.ready.retain(|&ready| ready != Task(task));
        tasks.isolated.retain(|&(addr, _)| addr != task as usize);
        if kind == Kind::Timer {
            tasks.timers.retain(|&timer| timer != Task(task));
            drop(tasks);
            jolt_task_free(task);
            return;
        }
        let code = tasks
            .code
            .expect("the program gives its code before it starts a task");
        drop(tasks);
        // The task waits, and ending it frees it.
        (code.destroy)(task);
    }
}

fn find_isolated(tasks: &Tasks, start: *mut u8) -> Option<(*mut u8, CrashHandler)> {
    if tasks.isolated.is_empty() {
        return None;
    }
    let mut current = start;
    for _ in 0..1024 {
        if current.is_null() {
            return None;
        }
        if let Some(&(_, on_crash)) = tasks
            .isolated
            .iter()
            .find(|&&(addr, _)| addr == current as usize)
        {
            return Some((current, on_crash));
        }
        // SAFETY: `current` is a live task whose waiter is protected by `tasks`.
        current = unsafe { header(current) }.waiter;
    }
    None
}

fn start_threads() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let cores = thread::available_parallelism()
            .map_or(2, usize::from)
            .max(2);
        for _ in 1..cores {
            let builder = thread::Builder::new().stack_size(STACK);
            let started = builder.spawn(|| work(std::ptr::null_mut()));
            started.expect("the system starts a thread for tasks");
        }
    });
}

/// Runs tasks until `task` is done, on every core.
///
/// # Safety
///
/// `task` must be a task that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_tasks_run(task: *mut u8) {
    started();
    start_threads();
    work(task);
}

fn work(until: *mut u8) {
    let mut tasks = lock();
    loop {
        // SAFETY: the task the program waits for is live until it is
        // let go of, after this returns.
        if !until.is_null() && unsafe { header(until) }.state != State::Going {
            return;
        }
        if let Some(Task(next)) = tasks.ready.pop_front() {
            tasks.busy += 1;
            // SAFETY: a task in the line has not been freed: letting go
            // of one takes it out of the line, under the same lock.
            let kind = unsafe { header(next) }.kind;
            unsafe { header(next) }.run = Run::Running;
            let code = tasks.code;
            let isolated = find_isolated(&tasks, next);
            drop(tasks);
            let mut crashed: Option<(*mut u8, String)> = None;
            // SAFETY: as above, and the task is this thread's to run.
            unsafe {
                match kind {
                    Kind::Group => group::run(next),
                    Kind::Set => set::run(next),
                    _ => {
                        let code = code.expect("the program gives its code before a task");
                        if let Some((owner, _)) = isolated {
                            if let Err(message) =
                                crate::isolate::run_guarded(|| (code.resume)(next))
                            {
                                crashed = Some((owner, message));
                            }
                        } else {
                            (code.resume)(next);
                        }
                    }
                }
            }
            if let Some((owner, message)) = crashed
                && let Some((_, on_crash)) = isolated
            {
                let text = crate::string::new(message.as_bytes());
                // SAFETY: `owner` is live and `on_crash` writes its result slot.
                unsafe { on_crash(owner, &raw const text) };
                tasks = lock();
                tasks.isolated.retain(|&(addr, _)| addr != owner as usize);
                // SAFETY: both `next` and `owner` are live tasks held by the scheduler.
                unsafe {
                    header(next).kind = Kind::Crashed;
                    header(next).run = Run::Waiting;
                    if next != owner {
                        header(next).state = State::Taken;
                    }
                    header(owner).kind = Kind::Crashed;
                    header(owner).run = Run::Waiting;
                    finished_in(&mut tasks, owner);
                }
                tasks.busy -= 1;
                CHANGED.notify_all();
                continue;
            }
            tasks = lock();
            tasks.busy -= 1;
            CHANGED.notify_all();
            continue;
        }
        let now = now();
        // SAFETY: every timer in the list is live.
        let next_due = tasks
            .timers
            .first()
            .map(|&Task(timer)| unsafe { header(timer) }.due);
        match next_due {
            Some(due) if due <= now => {
                let Task(timer) = tasks.timers.remove(0);
                // SAFETY: as above.
                unsafe { finished_in(&mut tasks, timer) };
            }
            Some(due) => tasks = wait(tasks, Some(Duration::from_nanos(due - now))),
            None if tasks.busy == 0 && tasks.io_pending == 0 && !until.is_null() => stuck(),
            None => tasks = wait(tasks, None),
        }
    }
}

fn now() -> u64 {
    u64::try_from(started().elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn stuck() -> ! {
    crate::console::stopping();
    let message = "bug[stuck]: every task is waiting, and nothing is left to wake one\n";
    let _ = std::io::stderr().write_all(message.as_bytes());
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
    unsafe { runtime_task(task, Kind::Timer, due) };
    let mut tasks = lock();
    // SAFETY: every timer in the list is live.
    let later = |&Task(timer): &Task| unsafe { header(timer) }.due > due;
    let at = tasks.timers.iter().position(later);
    let at = at.unwrap_or(tasks.timers.len());
    tasks.timers.insert(at, Task(task));
    CHANGED.notify_all();
    task
}

/// Milliseconds since the Unix epoch (wall clock).
// projects #the-standard-library
#[unsafe(no_mangle)]
pub extern "C" fn jolt_time_now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.0
}

/// Milliseconds elapsed since process start (monotonic clock).
// projects #the-standard-library
#[unsafe(no_mangle)]
pub extern "C" fn jolt_time_monotonic_ms() -> f64 {
    started().elapsed().as_secs_f64() * 1000.0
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
