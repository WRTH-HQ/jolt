//! Channels: a queue between tasks, which `new Channel<T>(capacity)`
//! makes.
//!
//! A channel is one block that every handle to it counts. It holds the
//! values that were sent and not yet received, up to its capacity, as
//! bytes: the compiled code knows their type, and gives the channel the
//! code that makes a received value of one and lets go of one.
//!
//! `send` and `receive` give a task of the runtime. One that can be done
//! at once is: a send with room in the queue, a receive with a value
//! there. Any other waits in the channel's line, and is done by the task
//! that makes room or sends a value. A task that is let go of while it
//! waits leaves the line, and a received value that nobody took goes
//! back to the front of the queue, so a value is never lost.
// concurrency #two-ways-for-tasks-to-exchange-data

use std::collections::VecDeque;
use std::io::{self, Write};
use std::process;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering, fence};

use super::{
    BUG, CODE, Header, Kind, State, Tasks, finished_in, header, jolt_task_free, jolt_task_room,
    lock, runtime_task,
};
use crate::memory;

/// Writes the value at the first address, received, to the second.
type Received = unsafe extern "C" fn(*const u8, *mut u8);
/// Writes what a receive gives once the channel is closed and empty.
type Ended = unsafe extern "C" fn(*mut u8);
/// Moves the value a receive gave out of it, to the second address: 1
/// when it gave one.
type Unreceived = unsafe extern "C" fn(*const u8, *mut u8) -> u8;
/// Lets go of the value at the address.
type LetGo = unsafe extern "C" fn(*mut u8);

/// A channel. What it holds is changed under the scheduler's lock, and
/// how many hold it is counted without: a handle is let go of anywhere.
struct Channel {
    /// How many handles and tasks hold the channel.
    count: AtomicUsize,
    capacity: usize,
    /// How many bytes one value takes.
    element: usize,
    is_closed: bool,
    /// The values that were sent and not yet received, the oldest first.
    queue: VecDeque<Box<[u8]>>,
    /// The tasks that wait to send, each with its value in its block.
    senders: VecDeque<*mut u8>,
    /// The tasks that wait to receive.
    receivers: VecDeque<*mut u8>,
    received: Received,
    ended: Ended,
    unreceived: Unreceived,
    let_go: Option<LetGo>,
}

/// What a task that sends or receives keeps after its value: its
/// channel, which it holds until it is let go of.
#[repr(C)]
struct Waits {
    channel: *mut Channel,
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
/// `task` must be a task of a channel that has not been freed.
unsafe fn waits<'a>(task: *mut u8) -> &'a mut Waits {
    // SAFETY: the header of such a task says where what it keeps starts.
    unsafe { &mut *task.add(header(task).due as usize).cast::<Waits>() }
}

/// A task of the kind `kind` for `channel`, which it holds from here,
/// with room for a value of `value_size` bytes.
///
/// # Safety
///
/// `channel` must be a channel that has not been freed.
unsafe fn task_of(kind: Kind, channel: *mut Channel, value_size: usize) -> *mut u8 {
    let kept_at = (CODE + size_of::<Header>() + value_size).next_multiple_of(16);
    let task = jolt_task_room(kept_at + size_of::<Waits>());
    // SAFETY: the room holds the code's two addresses, a header, the
    // value and what the task keeps.
    unsafe {
        runtime_task(task, kind, kept_at as u64);
        task.add(kept_at).cast::<Waits>().write(Waits { channel });
        (*channel).count.fetch_add(1, Ordering::Relaxed);
    }
    task
}

/// Makes a channel that holds `capacity` values of `element` bytes each.
/// `received` makes what a receive gives of a value, `ended` what it
/// gives once the channel is closed and empty, `unreceived` moves a
/// value back out of what a receive gave, and `let_go` lets go of a
/// value, where a value holds something.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_channel_new(
    capacity: usize,
    element: usize,
    received: Received,
    ended: Ended,
    unreceived: Unreceived,
    let_go: Option<LetGo>,
) -> *mut u8 {
    memory::made();
    let channel = Channel {
        count: AtomicUsize::new(1),
        capacity: capacity.max(1),
        element,
        is_closed: false,
        queue: VecDeque::new(),
        senders: VecDeque::new(),
        receivers: VecDeque::new(),
        received,
        ended,
        unreceived,
        let_go,
    };
    Box::into_raw(Box::new(channel)).cast()
}

/// Records one more holder of the channel. Nothing is done for none.
///
/// # Safety
///
/// `channel` must be null or a channel that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_channel_retain(channel: *mut u8) {
    // SAFETY: the caller promises a live channel or none.
    if let Some(channel) = unsafe { channel.cast::<Channel>().as_ref() } {
        channel.count.fetch_add(1, Ordering::Relaxed);
    }
}

/// Records that a holder of the channel is done with it, and frees the
/// channel with the last one: the values still in it are let go of.
///
/// # Safety
///
/// `channel` must be null or a channel that has not been freed, and the
/// holder must not use it again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_channel_release(channel: *mut u8) {
    let channel = channel.cast::<Channel>();
    // SAFETY: the caller promises a live channel or none.
    let Some(held) = (unsafe { channel.as_ref() }) else {
        return;
    };
    if held.count.fetch_sub(1, Ordering::Release) != 1 {
        return;
    }
    fence(Ordering::Acquire);
    // SAFETY: nothing holds the channel any more, and it came from a box.
    let mut freed = unsafe { Box::from_raw(channel) };
    if let Some(let_go) = freed.let_go {
        for mut value in freed.queue.drain(..) {
            // SAFETY: the bytes are a value that was sent.
            unsafe { let_go(value.as_mut_ptr()) };
        }
    }
    memory::freed();
}

/// Whether the channel is closed: 1 when it is.
///
/// # Safety
///
/// `channel` must be a channel that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_channel_closed(channel: *mut u8) -> u8 {
    let _tasks = lock();
    // SAFETY: the caller promises a live channel.
    u8::from(unsafe { &*channel.cast::<Channel>() }.is_closed)
}

/// Sends the value at `sent`, which moves into the channel: a task that
/// is done once the value is in the queue or with a task that waited to
/// receive.
///
/// # Safety
///
/// `channel` must be a channel that has not been freed and is not
/// closed, and `sent` a value of the size its values have.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_channel_send(channel: *mut u8, sent: *const u8) -> *mut u8 {
    let channel = channel.cast::<Channel>();
    // SAFETY: the caller promises a live channel and a value for it.
    unsafe {
        let mut tasks = lock();
        let held = &mut *channel;
        let task = task_of(Kind::Send, channel, held.element);
        if let Some(receiver) = held.receivers.pop_front() {
            (held.received)(sent, value(receiver));
            finished_in(&mut tasks, receiver);
            header(task).state = State::Done;
        } else if held.queue.len() < held.capacity {
            let bytes = std::slice::from_raw_parts(sent, held.element);
            held.queue.push_back(bytes.into());
            header(task).state = State::Done;
        } else {
            ptr::copy_nonoverlapping(sent, value(task), held.element);
            held.senders.push_back(task);
        }
        task
    }
}

/// Receives a value: a task that gives the oldest value in the channel,
/// once there is one, or what `ended` writes once the channel is closed
/// and empty. What it gives takes `value_size` bytes.
///
/// # Safety
///
/// `channel` must be a channel that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_channel_receive(channel: *mut u8, value_size: usize) -> *mut u8 {
    let channel = channel.cast::<Channel>();
    // SAFETY: the caller promises a live channel.
    unsafe {
        let mut tasks = lock();
        let held = &mut *channel;
        let task = task_of(Kind::Receive, channel, value_size);
        if let Some(sent) = held.queue.pop_front() {
            (held.received)(sent.as_ptr(), value(task));
            header(task).state = State::Done;
            room_made(&mut tasks, held);
        } else if held.is_closed {
            (held.ended)(value(task));
            header(task).state = State::Done;
        } else {
            held.receivers.push_back(task);
        }
        task
    }
}

/// Lets the task that has waited longest to send put its value in the
/// queue, where there is room for one.
///
/// # Safety
///
/// Every task in the line of `channel` must be live, and `tasks` the
/// locked scheduler.
unsafe fn room_made(tasks: &mut Tasks, channel: &mut Channel) {
    if channel.queue.len() >= channel.capacity {
        return;
    }
    let Some(sender) = channel.senders.pop_front() else {
        return;
    };
    // SAFETY: a task in the line has not been freed, and holds a value.
    unsafe {
        let bytes = std::slice::from_raw_parts(value(sender), channel.element);
        channel.queue.push_back(bytes.into());
        finished_in(tasks, sender);
    }
}

/// Gives the oldest value in the queue to the task that has waited
/// longest to receive, where there is one of each.
///
/// # Safety
///
/// Every task in the line of `channel` must be live, and `tasks` the
/// locked scheduler.
unsafe fn value_ready(tasks: &mut Tasks, channel: &mut Channel) {
    if channel.queue.is_empty() {
        return;
    }
    let Some(receiver) = channel.receivers.pop_front() else {
        return;
    };
    let sent = channel.queue.pop_front().expect("the queue holds a value");
    // SAFETY: a task in the line has not been freed.
    unsafe {
        (channel.received)(sent.as_ptr(), value(receiver));
        finished_in(tasks, receiver);
        room_made(tasks, channel);
    }
}

/// Closes the channel: nothing more is sent on it. The tasks that wait
/// to receive are given what a closed and empty channel gives. A task
/// that waits to send is a bug, as sending on a closed channel is.
///
/// # Safety
///
/// `channel` must be a channel that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_channel_close(channel: *mut u8) {
    // SAFETY: the caller promises a live channel.
    unsafe {
        let mut tasks = lock();
        let held = &mut *channel.cast::<Channel>();
        held.is_closed = true;
        if !held.senders.is_empty() {
            crate::console::stopping();
            let message = "bug[closed-channel]: a task was waiting to send on a channel that \
                           was closed\n";
            let _ = io::stderr().write_all(message.as_bytes());
            process::exit(BUG);
        }
        while let Some(receiver) = held.receivers.pop_front() {
            (held.ended)(value(receiver));
            finished_in(&mut tasks, receiver);
        }
    }
}

/// Lets go of a task that sends or receives. One that still waits
/// leaves the line of its channel, and the value it was to send is let
/// go of. A value that was received and that nobody took goes back to
/// the front of the channel.
///
/// # Safety
///
/// `task` must be a live task of a channel, and its owner must not use
/// it again.
pub(super) unsafe fn release(task: *mut u8) {
    // SAFETY: the caller promises a live task, which holds its channel.
    // A task of a channel is never run, so it is not waited for.
    unsafe {
        let mut tasks = lock();
        let channel = waits(task).channel;
        let held = &mut *channel;
        let mut unsent = None;
        match (header(task).state, header(task).kind) {
            (State::Going, kind) => {
                held.senders.retain(|&waiting| waiting != task);
                held.receivers.retain(|&waiting| waiting != task);
                if kind == Kind::Send {
                    unsent = held.let_go;
                }
            }
            (State::Done, Kind::Receive) => {
                let mut back = vec![0_u8; held.element].into_boxed_slice();
                if (held.unreceived)(value(task), back.as_mut_ptr()) != 0 {
                    held.queue.push_front(back);
                    value_ready(&mut tasks, held);
                }
            }
            _ => {}
        }
        drop(tasks);
        if let Some(let_go) = unsent {
            let_go(value(task));
        }
        jolt_channel_release(channel.cast());
        jolt_task_free(task);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{jolt_task_done, jolt_task_release, jolt_task_take, jolt_tasks_run};
    use super::{
        jolt_channel_close, jolt_channel_new, jolt_channel_receive, jolt_channel_release,
        jolt_channel_send, value,
    };

    unsafe extern "C" fn received(sent: *const u8, out: *mut u8) {
        // SAFETY: the tests send one number, and a receive gives two.
        unsafe { out.cast::<[u64; 2]>().write([1, sent.cast::<u64>().read()]) };
    }

    unsafe extern "C" fn ended(out: *mut u8) {
        // SAFETY: a receive gives two numbers.
        unsafe { out.cast::<[u64; 2]>().write([0, 0]) };
    }

    unsafe extern "C" fn unreceived(given: *const u8, out: *mut u8) -> u8 {
        // SAFETY: as above.
        unsafe {
            let [has, sent] = given.cast::<[u64; 2]>().read();
            out.cast::<u64>().write(sent);
            has as u8
        }
    }

    fn given(task: *mut u8) -> [u64; 2] {
        // SAFETY: a receive that is done holds two numbers.
        unsafe { value(task).cast::<[u64; 2]>().read() }
    }

    #[test]
    fn a_value_is_received_in_the_order_it_was_sent() {
        let channel = jolt_channel_new(2, 8, received, ended, unreceived, None);
        // SAFETY: the channel and each task are live until let go of.
        unsafe {
            for sent in [7_u64, 8] {
                let send = jolt_channel_send(channel, (&raw const sent).cast());
                assert_eq!(jolt_task_done(send), 1);
                jolt_task_take(send);
                jolt_task_release(send);
            }
            for sent in [7, 8] {
                let receive = jolt_channel_receive(channel, 16);
                assert_eq!(given(receive), [1, sent]);
                jolt_task_take(receive);
                jolt_task_release(receive);
            }
            jolt_channel_release(channel);
        }
    }

    #[test]
    fn a_send_waits_for_room_and_a_receive_for_a_value() {
        let channel = jolt_channel_new(1, 8, received, ended, unreceived, None);
        // SAFETY: as above.
        unsafe {
            let waiting = jolt_channel_receive(channel, 16);
            assert_eq!(jolt_task_done(waiting), 0);
            let (first, second, third) = (1_u64, 2_u64, 3_u64);
            let send = jolt_channel_send(channel, (&raw const first).cast());
            assert_eq!((jolt_task_done(send), given(waiting)), (1, [1, 1]));
            let fills = jolt_channel_send(channel, (&raw const second).cast());
            let waits = jolt_channel_send(channel, (&raw const third).cast());
            assert_eq!((jolt_task_done(fills), jolt_task_done(waits)), (1, 0));
            let receive = jolt_channel_receive(channel, 16);
            assert_eq!((given(receive), jolt_task_done(waits)), ([1, 2], 1));
            for task in [waiting, send, fills, waits, receive] {
                jolt_task_take(task);
                jolt_task_release(task);
            }
            let last = jolt_channel_receive(channel, 16);
            jolt_channel_close(channel);
            let after = jolt_channel_receive(channel, 16);
            assert_eq!((given(last), given(after)), ([1, 3], [0, 0]));
            for task in [last, after] {
                jolt_task_take(task);
                jolt_task_release(task);
            }
            jolt_channel_release(channel);
        }
    }

    #[test]
    fn a_receive_that_is_let_go_of_takes_no_value() {
        let channel = jolt_channel_new(1, 8, received, ended, unreceived, None);
        // SAFETY: as above.
        unsafe {
            let dropped = jolt_channel_receive(channel, 16);
            jolt_task_release(dropped);
            let sent = 5_u64;
            let send = jolt_channel_send(channel, (&raw const sent).cast());
            let unread = jolt_channel_receive(channel, 16);
            assert_eq!(given(unread), [1, 5]);
            jolt_task_release(unread);
            let receive = jolt_channel_receive(channel, 16);
            assert_eq!(given(receive), [1, 5]);
            for task in [send, receive] {
                jolt_task_take(task);
                jolt_task_release(task);
            }
            jolt_channel_release(channel);
            let _ = jolt_tasks_run;
        }
    }
}
