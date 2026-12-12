//! Non-blocking I/O reactor and async I/O tasks for the runtime scheduler.
// projects #the-standard-library

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once};
use std::thread;
use std::time::{Duration, Instant};

use super::{
    CODE, Header, Kind, Run, State, finished_in, header, jolt_task_free, jolt_task_room, lock,
    runtime_task,
};
use crate::array;
use crate::string::JoltString;

pub(crate) const POLLIN: i16 = 0x0001;
pub(crate) const POLLOUT: i16 = 0x0004;
const POLLERR: i16 = 0x0008;
const POLLHUP: i16 = 0x0010;
const POLLNVAL: i16 = 0x0020;

#[repr(C)]
#[derive(Clone, Copy)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

#[cfg(unix)]
unsafe extern "C" {
    fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
    fn pipe(fds: *mut i32) -> i32;
    fn read(fd: i32, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: i32, buf: *const c_void, count: usize) -> isize;
}

/// How an unconsumed value sitting in a completed `Kind::Io` task block is
/// cleaned up when the task's promise is dropped before `await` takes it.
#[derive(Clone, Copy)]
pub(crate) enum IoCleanup {
    None,
    StringOpt,
    Bytes,
    ListenerHandle,
    StreamHandle,
    TlsHandle,
}

enum IoKind {
    Reactor,
    Blocking(Arc<Mutex<BlockingSlot>>),
}

struct BlockingSlot {
    task: Option<*mut u8>,
    io_counted: bool,
}

// SAFETY: `task` is a live runtime task block whose completion and release are
// synchronized by `BlockingSlot`'s mutex and the scheduler lock.
unsafe impl Send for BlockingSlot {}

#[repr(C)]
struct IoMeta {
    cleanup: IoCleanup,
    kind: IoKind,
}

struct PendingIo {
    task: *mut u8,
    fd: i32,
    events: i16,
    deadline: Option<Instant>,
    try_complete: Box<dyn FnMut(*mut u8, bool) -> bool + Send>,
}

// SAFETY: `PendingIo` entries are only accessed while holding `REACTOR` or as
// the sole `in_flight` task on the reactor thread.
unsafe impl Send for PendingIo {}

struct ReactorState {
    pending: Vec<PendingIo>,
    in_flight: Option<usize>,
    wake_read: i32,
    wake_write: i32,
}

static REACTOR: Mutex<ReactorState> = Mutex::new(ReactorState {
    pending: Vec::new(),
    in_flight: None,
    wake_read: -1,
    wake_write: -1,
});
static REACTOR_CV: Condvar = Condvar::new();
static WAKE_PENDING: AtomicBool = AtomicBool::new(false);

/// Pointer to the result slot of a `Kind::Io` task block.
///
/// # Safety
/// `task` must be a live `Kind::Io` task block.
pub(crate) unsafe fn value_ptr(task: *mut u8) -> *mut u8 {
    // SAFETY: the result value follows the code pointers and header.
    unsafe { task.add(CODE + size_of::<Header>()) }
}

/// # Safety
/// `task` must be a live `Kind::Io` task block.
unsafe fn meta_ptr(task: *mut u8) -> *mut IoMeta {
    // SAFETY: `header(task).due` stores the aligned byte offset of `IoMeta`.
    unsafe { task.add(header(task).due as usize).cast::<IoMeta>() }
}

unsafe fn alloc_io_task(value_size: usize, cleanup: IoCleanup, kind: IoKind) -> *mut u8 {
    let meta_at = (CODE + size_of::<Header>() + value_size).next_multiple_of(16);
    let task = jolt_task_room(meta_at + size_of::<IoMeta>());
    // SAFETY: the allocated block holds code slots, header, value, and `IoMeta`.
    unsafe {
        runtime_task(task, Kind::Io, meta_at as u64);
        task.add(meta_at)
            .cast::<IoMeta>()
            .write(IoMeta { cleanup, kind });
    }
    task
}

/// Creates a `Kind::Io` task that is already done with `value`.
pub(crate) fn new_done_task<T>(cleanup: IoCleanup, value: T) -> *mut u8 {
    // SAFETY: allocates room for `T` and writes `value` before exposing the task.
    unsafe {
        let task = alloc_io_task(size_of::<T>(), cleanup, IoKind::Reactor);
        value_ptr(task).cast::<T>().write(value);
        header(task).state = State::Done;
        task
    }
}

fn ensure_reactor() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        #[cfg(unix)]
        {
            let mut fds = [-1i32; 2];
            // SAFETY: `fds` points to two writable `i32` slots.
            assert_eq!(unsafe { pipe(fds.as_mut_ptr()) }, 0, "pipe failed");
            {
                let mut state = REACTOR
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                state.wake_read = fds[0];
                state.wake_write = fds[1];
            }
            thread::Builder::new()
                .name("jolt-io".to_owned())
                .spawn(reactor_loop)
                .expect("the system starts the I/O reactor thread");
        }
    });
}

fn wake_reactor() {
    #[cfg(unix)]
    {
        if WAKE_PENDING.swap(true, Ordering::AcqRel) {
            return;
        }
        let fd = {
            let state = REACTOR
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.wake_write
        };
        if fd >= 0 {
            let byte: u8 = 1;
            // SAFETY: `fd` is the live write end of the reactor wakeup pipe.
            let _ = unsafe { write(fd, (&raw const byte).cast::<c_void>(), 1) };
        }
    }
}

/// Submits a non-blocking fd operation to the reactor.
pub(crate) fn submit_fd_op(
    fd: i32,
    events: i16,
    deadline: Option<Instant>,
    cleanup: IoCleanup,
    value_size: usize,
    try_complete: Box<dyn FnMut(*mut u8, bool) -> bool + Send>,
) -> *mut u8 {
    ensure_reactor();
    // SAFETY: allocates a live `Kind::Io` task block for `value_size` bytes.
    let task = unsafe { alloc_io_task(value_size, cleanup, IoKind::Reactor) };
    {
        let mut tasks = lock();
        tasks.io_pending += 1;
    }
    {
        let mut state = REACTOR
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.pending.push(PendingIo {
            task,
            fd,
            events,
            deadline,
            try_complete,
        });
    }
    wake_reactor();
    task
}

/// Submits a blocking operation (such as TCP connect with DNS resolution) on a
/// detached worker thread, supporting cancellation without waiting for the OS call.
pub(crate) fn submit_blocking<T, F>(cleanup: IoCleanup, op: F) -> *mut u8
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let slot = Arc::new(Mutex::new(BlockingSlot {
        task: None,
        io_counted: true,
    }));
    // SAFETY: allocates a live `Kind::Io` task block for `T`.
    let task =
        unsafe { alloc_io_task(size_of::<T>(), cleanup, IoKind::Blocking(Arc::clone(&slot))) };
    {
        let mut guard = slot.lock().unwrap_or_else(|p| p.into_inner());
        guard.task = Some(task);
    }
    {
        let mut tasks = lock();
        tasks.io_pending += 1;
    }
    thread::Builder::new()
        .name("jolt-connect".to_owned())
        .spawn(move || {
            let mut result = Some(op());
            let mut guard = slot.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(task) = guard.task.take() {
                let val = result.take().expect("result computed once");
                // SAFETY: `slot` still owns `task`, so `release` has not freed it.
                unsafe { value_ptr(task).cast::<T>().write(val) };
                let mut tasks = lock();
                if guard.io_counted {
                    guard.io_counted = false;
                    tasks.io_pending -= 1;
                }
                // SAFETY: `task` is live and `tasks` holds the scheduler lock.
                unsafe { finished_in(&mut tasks, task) };
            } else {
                if guard.io_counted {
                    guard.io_counted = false;
                    let mut tasks = lock();
                    tasks.io_pending -= 1;
                }
                drop(guard);
                if let Some(val) = result.take() {
                    // SAFETY: clean up unconsumed result when the task was cancelled.
                    unsafe { drop_unconsumed_value(cleanup, &raw const val as *mut u8) };
                    std::mem::forget(val);
                }
            }
        })
        .expect("the system starts a thread for blocking network connect");
    task
}

#[cfg(unix)]
fn reactor_loop() {
    loop {
        let (mut pollfds, timeout_ms, wake_read) = {
            let state = REACTOR
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut fds = Vec::with_capacity(state.pending.len() + 1);
            fds.push(PollFd {
                fd: state.wake_read,
                events: POLLIN,
                revents: 0,
            });
            let now = Instant::now();
            let mut nearest: Option<Duration> = None;
            for entry in &state.pending {
                fds.push(PollFd {
                    fd: entry.fd,
                    events: entry.events,
                    revents: 0,
                });
                if let Some(deadline) = entry.deadline {
                    let rem = deadline.saturating_duration_since(now);
                    nearest = Some(match nearest {
                        Some(cur) => cur.min(rem),
                        None => rem,
                    });
                }
            }
            let timeout = match nearest {
                None => -1,
                Some(d) => i32::try_from(d.as_millis()).unwrap_or(i32::MAX).max(1),
            };
            (fds, timeout, state.wake_read)
        };

        // SAFETY: `pollfds` is a valid contiguous slice of `PollFd` structs.
        let rc = unsafe { poll(pollfds.as_mut_ptr(), pollfds.len(), timeout_ms) };
        if rc < 0 {
            continue;
        }

        if pollfds[0].revents & POLLIN != 0 {
            let mut byte = 0u8;
            // SAFETY: `wake_read` is ready to read at least 1 byte.
            let _ = unsafe { read(wake_read, (&raw mut byte).cast::<c_void>(), 1) };
            WAKE_PENDING.store(false, Ordering::Release);
        }

        let now = Instant::now();
        let ready_fds: Vec<(i32, i16)> = pollfds[1..]
            .iter()
            .filter(|p| p.revents != 0)
            .map(|p| (p.fd, p.revents))
            .collect();

        loop {
            let next = {
                let mut state = REACTOR
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let pos = state.pending.iter().position(|entry| {
                    let timed_out = entry.deadline.is_some_and(|d| d <= now);
                    if timed_out {
                        return true;
                    }
                    ready_fds.iter().any(|&(fd, revents)| {
                        fd == entry.fd
                            && (revents & (entry.events | POLLERR | POLLHUP | POLLNVAL) != 0)
                    })
                });
                match pos {
                    Some(idx) => {
                        let entry = state.pending.swap_remove(idx);
                        let timed_out = entry.deadline.is_some_and(|d| d <= now);
                        state.in_flight = Some(entry.task as usize);
                        Some((entry, timed_out))
                    }
                    None => None,
                }
            };
            let Some((mut entry, timed_out)) = next else {
                break;
            };
            // SAFETY: `entry.task` is held as `in_flight`, preventing `release` from freeing it.
            let val_ptr = unsafe { value_ptr(entry.task) };
            let done = (entry.try_complete)(val_ptr, timed_out);
            if done {
                {
                    let mut tasks = lock();
                    tasks.io_pending -= 1;
                    // SAFETY: `entry.task` is live and `tasks` holds the scheduler lock.
                    unsafe { finished_in(&mut tasks, entry.task) };
                }
                let mut state = REACTOR
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                state.in_flight = None;
                REACTOR_CV.notify_all();
            } else {
                let mut state = REACTOR
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                state.pending.push(entry);
                state.in_flight = None;
                REACTOR_CV.notify_all();
            }
        }
    }
}

/// # Safety
/// `value` must point to a valid, unconsumed value matching `cleanup`.
unsafe fn drop_unconsumed_value(cleanup: IoCleanup, value: *mut u8) {
    // SAFETY: caller guarantees `value` holds an unconsumed result of `cleanup` kind.
    unsafe {
        match cleanup {
            IoCleanup::None => {}
            IoCleanup::StringOpt => {
                let text = value.cast::<JoltString>().read();
                text.release();
            }
            IoCleanup::Bytes => {
                let block = value.cast::<*mut u8>().read();
                array::jolt_array_release(block);
            }
            IoCleanup::ListenerHandle => {
                let handle = value.cast::<usize>().read();
                crate::net::jolt_net_listener_close(handle);
            }
            IoCleanup::StreamHandle => {
                let handle = value.cast::<usize>().read();
                crate::net::jolt_net_stream_close(handle);
            }
            IoCleanup::TlsHandle => {
                let handle = value.cast::<usize>().read();
                crate::tls::jolt_tls_close(handle);
            }
        }
    }
}

/// Releases a `Kind::Io` task, cancelling any pending wait on the reactor or
/// blocking worker and freeing any unconsumed value in its result slot.
///
/// # Safety
/// `task` must be a live `Kind::Io` task block owned by the caller.
pub(super) unsafe fn release(task: *mut u8) {
    // SAFETY: `task` is a live `Kind::Io` task whose `IoMeta` lives at `meta_ptr`.
    let (cleanup, kind) = unsafe {
        let meta = meta_ptr(task);
        let cleanup = (*meta).cleanup;
        let kind = ptr::read(&raw const (*meta).kind);
        (cleanup, kind)
    };
    match kind {
        IoKind::Reactor => {
            let removed = {
                let mut state = REACTOR
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                loop {
                    if let Some(pos) = state.pending.iter().position(|e| e.task == task) {
                        state.pending.swap_remove(pos);
                        break true;
                    }
                    if state.in_flight == Some(task as usize) {
                        state = REACTOR_CV
                            .wait(state)
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        continue;
                    }
                    break false;
                }
            };
            let state = {
                let mut tasks = lock();
                if removed {
                    tasks.io_pending -= 1;
                }
                // SAFETY: `task` is detached from the reactor and still live.
                unsafe {
                    let hdr = header(task);
                    hdr.waiter = ptr::null_mut();
                    hdr.run = Run::Ended;
                    hdr.state
                }
            };
            if !removed && state == State::Done {
                // SAFETY: result was written and never taken by `await`.
                unsafe { drop_unconsumed_value(cleanup, value_ptr(task)) };
            }
        }
        IoKind::Blocking(slot) => {
            let cancelled = {
                let mut guard = slot.lock().unwrap_or_else(|p| p.into_inner());
                let took = guard.task.take().is_some();
                if took && guard.io_counted {
                    guard.io_counted = false;
                    let mut tasks = lock();
                    tasks.io_pending -= 1;
                }
                took
            };
            let state = {
                let _tasks = lock();
                // SAFETY: `task` is detached from the blocking slot and still live.
                unsafe {
                    let hdr = header(task);
                    hdr.waiter = ptr::null_mut();
                    hdr.run = Run::Ended;
                    hdr.state
                }
            };
            if !cancelled && state == State::Done {
                // SAFETY: worker already wrote the result before release ran.
                unsafe { drop_unconsumed_value(cleanup, value_ptr(task)) };
            }
        }
    }
    // SAFETY: `task` is completely detached and no longer referenced anywhere.
    unsafe { jolt_task_free(task) };
}
