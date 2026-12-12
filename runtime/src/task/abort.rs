//! Cooperative cancellation (`AbortController` and `AbortSignal`) for `std/time`.
// concurrency #cancellation

use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering, fence};

use super::{
    CODE, Header, Kind, Run, State, finished_in, header, jolt_task_free, jolt_task_room, lock,
    runtime_task,
};
use crate::memory;
use crate::string::{self, JoltString, text};

struct AbortState {
    count: AtomicUsize,
    aborted: AtomicBool,
    reason: Option<String>,
    waiters: Vec<*mut u8>,
}

#[repr(C)]
struct AbortMeta {
    state: *mut AbortState,
}

/// # Safety
/// `task` must be a live `Kind::Abort` task block.
unsafe fn meta_ptr(task: *mut u8) -> *mut AbortMeta {
    // SAFETY: `header(task).due` stores the aligned byte offset of `AbortMeta`.
    unsafe { task.add(header(task).due as usize).cast::<AbortMeta>() }
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_abort_new() -> usize {
    memory::made();
    let state = AbortState {
        count: AtomicUsize::new(1),
        aborted: AtomicBool::new(false),
        reason: None,
        waiters: Vec::new(),
    };
    Box::into_raw(Box::new(state)) as usize
}

/// # Safety
/// `handle` must be 0 or a live handle returned by `jolt_abort_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_abort_retain(handle: usize) -> usize {
    if handle != 0 {
        // SAFETY: caller promises a live `AbortState` handle.
        unsafe {
            (*(handle as *const AbortState))
                .count
                .fetch_add(1, Ordering::Relaxed)
        };
    }
    handle
}

/// # Safety
/// `handle` must be 0 or a live handle returned by `jolt_abort_new`, and the
/// caller must not use it again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_abort_release(handle: usize) {
    if handle == 0 {
        return;
    }
    let ptr = handle as *mut AbortState;
    // SAFETY: caller promises a live `AbortState` handle.
    let held = unsafe { &*ptr };
    if held.count.fetch_sub(1, Ordering::Release) != 1 {
        return;
    }
    fence(Ordering::Acquire);
    // SAFETY: reference count reached zero; this is the sole remaining owner.
    let _ = unsafe { Box::from_raw(ptr) };
    memory::freed();
}

/// # Safety
/// `handle` must be 0 or a live handle returned by `jolt_abort_new`, and
/// `reason..reason+length` must be valid UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_abort_trigger(handle: usize, reason: *const u8, length: usize) {
    if handle == 0 {
        return;
    }
    // SAFETY: caller guarantees readable UTF-8 slice.
    let msg = unsafe { text(reason, length) }.to_owned();
    let ptr = handle as *mut AbortState;
    let mut tasks = lock();
    // SAFETY: `handle` is live and `tasks` holds the scheduler lock guarding `reason`/`waiters`.
    unsafe {
        let state = &mut *ptr;
        if state.aborted.load(Ordering::Relaxed) {
            return;
        }
        state.reason = Some(msg);
        state.aborted.store(true, Ordering::Release);
        for waiter in state.waiters.drain(..) {
            finished_in(&mut tasks, waiter);
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live handle returned by `jolt_abort_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_abort_aborted(handle: usize) -> u8 {
    if handle == 0 {
        return 0;
    }
    // SAFETY: caller promises a live `AbortState` handle.
    u8::from(
        unsafe { &*(handle as *const AbortState) }
            .aborted
            .load(Ordering::Acquire),
    )
}

/// # Safety
/// `handle` must be 0 or a live handle returned by `jolt_abort_new`, and `out`
/// must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_abort_reason(handle: usize, out: *mut JoltString) {
    if handle == 0 {
        // SAFETY: `out` is promised writable.
        unsafe { out.write(JoltString::null()) };
        return;
    }
    let _tasks = lock();
    // SAFETY: `handle` is live and scheduler lock guards `reason`.
    let result = match unsafe { &*(handle as *const AbortState) }.reason.as_deref() {
        Some(msg) => string::new(msg.as_bytes()),
        None => JoltString::null(),
    };
    // SAFETY: `out` is promised writable.
    unsafe { out.write(result) };
}

/// Returns a `Promise<void>` that resolves when the abort controller fires.
///
/// # Safety
/// `handle` must be 0 or a live handle returned by `jolt_abort_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_abort_wait(handle: usize) -> *mut u8 {
    let meta_at = (CODE + size_of::<Header>()).next_multiple_of(16);
    let task = jolt_task_room(meta_at + size_of::<AbortMeta>());
    // SAFETY: the block holds code pointers, header, and `AbortMeta`.
    unsafe {
        runtime_task(task, Kind::Abort, meta_at as u64);
        task.add(meta_at).cast::<AbortMeta>().write(AbortMeta {
            state: ptr::null_mut(),
        });
    }
    if handle == 0 {
        // SAFETY: `task` is newly allocated and exclusively owned here.
        unsafe { header(task).state = State::Done };
        return task;
    }
    let ptr = handle as *mut AbortState;
    let _tasks = lock();
    // SAFETY: `handle` is live and scheduler lock guards `waiters`.
    unsafe {
        let state = &mut *ptr;
        if state.aborted.load(Ordering::Acquire) {
            header(task).state = State::Done;
        } else {
            state.count.fetch_add(1, Ordering::Relaxed);
            (*meta_ptr(task)).state = ptr;
            state.waiters.push(task);
        }
    }
    task
}

/// Releases a `Kind::Abort` task, removing it from the state's waiter list if
/// still waiting.
///
/// # Safety
/// `task` must be a live `Kind::Abort` task block owned by the caller.
pub(super) unsafe fn release(task: *mut u8) {
    // SAFETY: `task` is a live `Kind::Abort` task with valid `AbortMeta`.
    let state_ptr = unsafe { (*meta_ptr(task)).state };
    {
        let _tasks = lock();
        // SAFETY: scheduler lock guards `header` and `state.waiters`.
        unsafe {
            header(task).waiter = ptr::null_mut();
            header(task).run = Run::Ended;
            if !state_ptr.is_null() {
                (*state_ptr).waiters.retain(|&w| w != task);
            }
        }
    }
    if !state_ptr.is_null() {
        // SAFETY: `task` retained one reference to `state_ptr` when waiting.
        unsafe { jolt_abort_release(state_ptr as usize) };
    }
    // SAFETY: `task` is detached and no longer referenced anywhere.
    unsafe { jolt_task_free(task) };
}
