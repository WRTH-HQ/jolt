//! Task groups: a changing set of tasks that one owner keeps, which
//! `new TaskGroup()` makes.
//!
//! A group is a task of the runtime that is never done. It owns the
//! tasks added to it, and each of them wakes it when it is done: the
//! group then lets go of the tasks that are done, which frees them. Its
//! `join` is a task that is done once the group has no task left.
//! Letting go of the group ends every task still in it.
// concurrency #keeping-a-changing-set-of-tasks

use std::ptr;

use super::{
    CODE, Header, Kind, Run, State, Task, Tasks, finished_in, header, jolt_task_free,
    jolt_task_release, jolt_task_room, lock, queue, runtime_task, when_stopped,
};

/// What a group keeps, after its header.
struct Set {
    members: Vec<Task>,
    /// The `join` that waits for the group to have no task left, where
    /// one does.
    join: *mut u8,
}

/// Where what the task keeps starts: after the header, at a place that
/// its header names.
const KEPT_AT: usize = (CODE + size_of::<Header>()).next_multiple_of(16);

/// # Safety
///
/// `task` must be a group or a `join` that has not been freed.
unsafe fn kept<'a, T>(task: *mut u8) -> &'a mut T {
    // SAFETY: what the task keeps follows its header.
    unsafe { &mut *task.add(KEPT_AT).cast::<T>() }
}

/// Makes a group with no task in it.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_taskset_new() -> *mut u8 {
    let set = jolt_task_room(KEPT_AT + size_of::<Set>());
    // SAFETY: the room holds the code's two addresses, a header and what
    // the group keeps.
    unsafe {
        runtime_task(set, Kind::Set, KEPT_AT as u64);
        set.add(KEPT_AT).cast::<Set>().write(Set {
            members: Vec::new(),
            join: ptr::null_mut(),
        });
    }
    set
}

/// Adds `task`, which the group owns from here.
///
/// # Safety
///
/// `set` must be a live group, and `task` a live task that nothing else
/// owns or waits for.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_taskset_add(set: *mut u8, task: *mut u8) {
    let mut tasks = lock();
    // SAFETY: the caller promises both are live.
    unsafe {
        kept::<Set>(set).members.push(Task(task));
        header(task).waiter = set;
        if header(task).state != State::Going {
            member_done(&mut tasks, set);
        }
    }
}

/// A task that is done once the group has no task left.
///
/// # Safety
///
/// `set` must be a live group that no other `join` waits for.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_taskset_join(set: *mut u8) -> *mut u8 {
    let join = jolt_task_room(KEPT_AT + size_of::<*mut u8>());
    // SAFETY: the room holds the code's two addresses, a header and the
    // group it waits for.
    unsafe {
        runtime_task(join, Kind::Join, KEPT_AT as u64);
        join.add(KEPT_AT).cast::<*mut u8>().write(set);
        let _tasks = lock();
        if kept::<Set>(set).members.is_empty() {
            header(join).state = State::Done;
        } else {
            kept::<Set>(set).join = join;
        }
    }
    join
}

/// Puts the group at `set` in the line, where one of its tasks is done:
/// it lets go of the tasks that are done when it has its turn.
///
/// # Safety
///
/// `set` must be a live group, and `tasks` the locked scheduler.
pub(super) unsafe fn member_done(tasks: &mut Tasks, set: *mut u8) {
    // SAFETY: the caller promises a live group.
    if unsafe { header(set) }.run == Run::Waiting {
        // SAFETY: as above.
        unsafe { queue(tasks, set) };
    }
}

/// Gives the group at `set` its turn: it lets go of the tasks that are
/// done, and the `join` that waits for it is done once none is left.
///
/// # Safety
///
/// `set` must be a live group, which this thread was given to run.
pub(super) unsafe fn run(set: *mut u8) {
    // SAFETY: the caller promises a live group. A task that is done is
    // touched by nothing but the group that owns it.
    unsafe {
        let mut tasks = lock();
        let members = &mut kept::<Set>(set).members;
        let done: Vec<Task> = members
            .iter()
            .copied()
            .filter(|&Task(member)| header(member).state != State::Going)
            .collect();
        members.retain(|&Task(member)| header(member).state == State::Going);
        drop(tasks);
        for Task(member) in done {
            jolt_task_release(member);
        }
        tasks = lock();
        let kept = kept::<Set>(set);
        if kept.members.is_empty() && !kept.join.is_null() {
            let join = std::mem::replace(&mut kept.join, ptr::null_mut());
            finished_in(&mut tasks, join);
        }
        // A task that was done while the group ran puts it in the line
        // again.
        let again = kept
            .members
            .iter()
            .any(|&Task(member)| header(member).state != State::Going);
        if again {
            queue(&mut tasks, set);
        } else {
            header(set).run = Run::Waiting;
        }
    }
}

/// Lets go of the group at `set`: every task still in it is ended, and
/// its block is freed.
///
/// # Safety
///
/// `set` must be null or a live group, which its owner does not use
/// again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_taskset_release(set: *mut u8) {
    if set.is_null() {
        return;
    }
    // SAFETY: the caller promises a live group. Once it is not running,
    // nothing else touches it.
    unsafe {
        let mut tasks = when_stopped(set);
        header(set).run = Run::Ended;
        tasks.ready.retain(|&ready| ready != Task(set));
        let kept = set.add(KEPT_AT).cast::<Set>().read();
        if !kept.join.is_null() {
            header(kept.join).waiter = ptr::null_mut();
        }
        drop(tasks);
        for Task(member) in kept.members {
            jolt_task_release(member);
        }
        jolt_task_free(set);
    }
}

/// Lets go of a `join`: the group no longer wakes it.
///
/// # Safety
///
/// `join` must be a live `join`, which its owner does not use again.
pub(super) unsafe fn release_join(join: *mut u8) {
    // SAFETY: the caller promises a live `join`. Its group is live while
    // it waits: the owner of the group waits for it.
    unsafe {
        let tasks = lock();
        let set = *kept::<*mut u8>(join);
        if header(join).state == State::Going && kept::<Set>(set).join == join {
            kept::<Set>(set).join = ptr::null_mut();
        }
        drop(tasks);
        jolt_task_free(join);
    }
}
