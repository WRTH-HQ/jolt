//! Groups: a task that waits for several tasks at once, which
//! `Promise.all`, `Promise.allSettled`, `Promise.race` and `timeout`
//! start.
//!
//! A group is a task of the runtime: one block, with no code of its own.
//! After the header and the value it gives, the block holds what the
//! group keeps, and then the addresses of its tasks, which it owns. A
//! task that is done puts its group in the line of tasks that can go on.
//! When the group has its turn, no task of the program is running, so it
//! can take what its tasks gave and let go of them: the compiled code
//! writes the group's value, and the tasks that were still going are
//! ended.
// concurrency #starting-tasks

use std::ptr;
use std::slice;

use super::{
    CODE, Header, Kind, State, TASKS, header, jolt_task_finished, jolt_task_free,
    jolt_task_release, jolt_task_room,
};

/// What a group waits for before it gives its value.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
enum Waits {
    /// Every task.
    Every = 0,
    /// Every task, or the first whose value is a failure.
    EveryOk = 1,
    /// The first task that is done.
    First = 2,
}

/// Whether the value at the address is a failure: 1 when it is.
type Failed = unsafe extern "C" fn(*const u8) -> u8;

/// Writes the value of a group, from its tasks and how many they are,
/// to the address given third. The last says which task decided it: the
/// one that failed or came first, or -1 when it is made of what every
/// task gave. The values it reads move into what it writes.
type Finish = unsafe extern "C" fn(*const *mut u8, usize, *mut u8, isize);

/// Lets go of the value of a group that nobody took.
type LetGo = unsafe extern "C" fn(*mut u8);

/// What a group keeps, in front of the addresses of its tasks.
#[repr(C)]
struct Group {
    waits: Waits,
    count: usize,
    /// Whether the group is in the line of tasks that can go on.
    in_line: usize,
    failed: Option<Failed>,
    finish: Finish,
    let_go: Option<LetGo>,
}

/// Where the value of the task at `task` is kept.
///
/// # Safety
///
/// `task` must be a task that has not been freed.
unsafe fn value(task: *mut u8) -> *mut u8 {
    // SAFETY: the value follows the header.
    unsafe { task.add(CODE + size_of::<Header>()) }
}

/// # Safety
///
/// `task` must be a group that has not been freed.
unsafe fn kept<'a>(task: *mut u8) -> &'a mut Group {
    // SAFETY: the header of a group says where what it keeps starts.
    unsafe { &mut *task.add(header(task).due as usize).cast::<Group>() }
}

/// The tasks of the group at `task`. One it has let go of is null.
///
/// # Safety
///
/// `task` must be a group that has not been freed.
unsafe fn members<'a>(task: *mut u8) -> &'a mut [*mut u8] {
    // SAFETY: the addresses follow what the group keeps.
    unsafe {
        let group = kept(task);
        let first = (group as *mut Group).add(1).cast::<*mut u8>();
        slice::from_raw_parts_mut(first, group.count)
    }
}

/// Starts a group that waits for the `count` tasks at `tasks`, which it
/// owns from here. `waits` is 0 for every task, 1 for every task or the
/// first failure, and 2 for the first task that is done. The value it
/// gives takes `value_size` bytes.
///
/// # Safety
///
/// `tasks` must hold `count` tasks that have not been freed and that
/// nothing else owns or waits for. `finish` must write a value of
/// `value_size` bytes at most, and `failed` and `let_go` must fit the
/// values of the tasks and of the group.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_tasks_group(
    waits: usize,
    tasks: *const *mut u8,
    count: usize,
    value_size: usize,
    failed: Option<Failed>,
    finish: Finish,
    let_go: Option<LetGo>,
) -> *mut u8 {
    let waits = match waits {
        0 => Waits::Every,
        1 => Waits::EveryOk,
        _ => Waits::First,
    };
    let kept_at = (CODE + size_of::<Header>() + value_size).next_multiple_of(16);
    let size = kept_at + size_of::<Group>() + count * size_of::<*mut u8>();
    let group = jolt_task_room(size);
    // SAFETY: the room holds the code's two addresses, a header, the
    // value, what the group keeps and the addresses of its tasks.
    unsafe {
        group.cast::<[usize; 2]>().write([0, 0]);
        group.add(CODE).cast::<Header>().write(Header {
            state: State::Going,
            waiter: ptr::null_mut(),
            kind: Kind::Group,
            due: kept_at as u64,
        });
        group.add(kept_at).cast::<Group>().write(Group {
            waits,
            count,
            in_line: 0,
            failed,
            finish,
            let_go,
        });
        let members = members(group);
        members.copy_from_slice(slice::from_raw_parts(tasks, count));
        let mut is_ready = count == 0;
        for &member in members.iter() {
            let member = header(member);
            member.waiter = group;
            is_ready |= member.state != State::Going;
        }
        if is_ready {
            member_done(group);
        }
    }
    group
}

/// Puts the group at `task` in the line of tasks that can go on, once:
/// one of its tasks is done.
///
/// # Safety
///
/// `task` must be a group that has not been freed.
pub(super) unsafe fn member_done(task: *mut u8) {
    // SAFETY: the caller promises a live group.
    let group = unsafe { kept(task) };
    if group.in_line == 0 {
        group.in_line = 1;
        TASKS.with_borrow_mut(|tasks| tasks.ready.push_back(task));
    }
}

/// Gives the group at `task` its turn: where its tasks have given what
/// it waits for, its value is written, its tasks are let go of, and the
/// task that waits for it can go on.
///
/// # Safety
///
/// `task` must be a group that has not been freed, and no task of the
/// program may be running.
pub(super) unsafe fn run(task: *mut u8) {
    // SAFETY: the caller promises a live group. A task in the line is
    // not freed, and the tasks of a group are freed by the group alone.
    unsafe {
        let group = kept(task);
        group.in_line = 0;
        if header(task).state != State::Going {
            return;
        }
        let members = members(task);
        let is_done = |member: *mut u8| header(member).state != State::Going;
        let every = || members.iter().all(|&member| is_done(member));
        let decided_by = match group.waits {
            Waits::Every => every().then_some(-1),
            Waits::EveryOk => {
                let failed = group
                    .failed
                    .expect("a group that stops at a failure can tell one");
                let first = members
                    .iter()
                    .position(|&member| is_done(member) && failed(value(member)) != 0);
                first.map(|first| first as isize).or(every().then_some(-1))
            }
            Waits::First => {
                let first = members.iter().position(|&member| is_done(member));
                first.map(|first| first as isize)
            }
        };
        let Some(decided_by) = decided_by else {
            return;
        };
        (group.finish)(members.as_ptr(), group.count, value(task), decided_by);
        // What went into the value of the group is no longer its task's
        // to let go of.
        for (at, &member) in members.iter().enumerate() {
            if decided_by < 0 || decided_by as usize == at {
                header(member).state = State::Taken;
            }
        }
        let_go_of_members(task);
        jolt_task_finished(task);
    }
}

/// Lets go of every task the group at `task` still owns: one that is
/// going is ended where it waits.
///
/// # Safety
///
/// `task` must be a group that has not been freed.
unsafe fn let_go_of_members(task: *mut u8) {
    // SAFETY: the caller promises a live group, and each task is let go
    // of once: its address is taken out first.
    unsafe {
        for at in 0..kept(task).count {
            let member = std::mem::replace(&mut members(task)[at], ptr::null_mut());
            jolt_task_release(member);
        }
    }
}

/// Lets go of the group at `task`: its tasks are ended, or the value
/// nobody took is let go of, and its block is freed.
///
/// # Safety
///
/// `task` must be a group that has not been freed, and its owner must
/// not use it again.
pub(super) unsafe fn release(task: *mut u8) {
    // SAFETY: the caller promises a live group.
    unsafe {
        match header(task).state {
            State::Going => let_go_of_members(task),
            State::Done => {
                if let Some(let_go) = kept(task).let_go {
                    let_go(value(task));
                }
            }
            State::Taken => {}
        }
        TASKS.with_borrow_mut(|tasks| tasks.ready.retain(|&ready| ready != task));
        jolt_task_free(task);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{jolt_task_done, jolt_task_take, jolt_tasks_run, jolt_time_sleep};
    use super::{jolt_task_release, jolt_tasks_group, value};

    unsafe extern "C" fn note(_: *const *mut u8, count: usize, out: *mut u8, decided_by: isize) {
        // SAFETY: the tests give each group room for two numbers.
        unsafe { out.cast::<[isize; 2]>().write([count as isize, decided_by]) };
    }

    fn noted(group: *mut u8) -> [isize; 2] {
        // SAFETY: `note` wrote two numbers there.
        unsafe { value(group).cast::<[isize; 2]>().read() }
    }

    #[test]
    fn a_group_that_waits_for_every_task_is_done_after_the_last() {
        let timers = [jolt_time_sleep(2.0), jolt_time_sleep(1.0)];
        // SAFETY: the group owns the timers, and is let go of once.
        unsafe {
            let group = jolt_tasks_group(0, timers.as_ptr(), 2, 16, None, note, None);
            assert_eq!(jolt_task_done(group), 0);
            jolt_tasks_run(group);
            assert_eq!(noted(group), [2, -1]);
            jolt_task_take(group);
            jolt_task_release(group);
        }
    }

    #[test]
    fn a_group_that_waits_for_the_first_task_ends_the_others() {
        let timers = [jolt_time_sleep(60_000.0), jolt_time_sleep(1.0)];
        // SAFETY: as above.
        unsafe {
            let group = jolt_tasks_group(2, timers.as_ptr(), 2, 16, None, note, None);
            jolt_tasks_run(group);
            assert_eq!(noted(group), [2, 1]);
            jolt_task_take(group);
            jolt_task_release(group);
        }
    }

    #[test]
    fn a_group_that_is_let_go_of_ends_its_tasks() {
        let timers = [jolt_time_sleep(60_000.0), jolt_time_sleep(60_000.0)];
        let short = jolt_time_sleep(1.0);
        // SAFETY: as above.
        unsafe {
            let group = jolt_tasks_group(0, timers.as_ptr(), 2, 16, None, note, None);
            jolt_task_release(group);
            jolt_tasks_run(short);
            jolt_task_release(short);
        }
    }
}
