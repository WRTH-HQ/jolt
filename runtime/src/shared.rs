//! Shared objects: one object with many handles, which `new Shared(value)`
//! makes, and the handles that do not keep it, which `weak()` gives.
//!
//! A shared object is one block: what the runtime keeps of it, then the
//! object itself. A handle is the address of the block. The object is
//! let go of with the last handle, and the block is freed once the last
//! weak handle is gone as well. `read` and `update` reach the object
//! while they hold its lock, which says whether it is being read, and by
//! how many, or changed.
//!
//! A task holds a lock only while a function that cannot wait runs, so
//! a thread that finds the lock held by another thread waits for it to
//! be given back. One that finds it held by itself never would: that is
//! a bug in the program.
// concurrency #two-ways-for-tasks-to-exchange-data

use std::alloc::{self, Layout};
use std::cell::RefCell;
use std::ptr;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering, fence};
use std::thread;

use crate::memory;

const INSIDE: usize = 48;
const ALIGN: usize = 16;

type LetGo = unsafe extern "C" fn(*mut u8);

#[repr(C)]
struct Header {
    /// How many handles keep the object.
    handles: AtomicUsize,
    /// How many weak handles keep the block, and one more for all the
    /// handles together, until the last of them is gone.
    weak: AtomicUsize,
    /// How the object is in use: by this many readers, or by one that
    /// changes it, which is -1.
    lock: AtomicIsize,
    /// How many bytes the object takes.
    size: usize,
    let_go: Option<LetGo>,
}

const _: () = assert!(size_of::<Header>() <= INSIDE);

const DAMAGED: isize = -2;

thread_local! {
    /// The blocks whose lock this thread holds, paired with whether the
    /// lock is a write lock (`update`).
    static HELD: RefCell<Vec<(usize, bool)>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn held_count() -> usize {
    HELD.with_borrow(Vec::len)
}

/// Unlocks locks taken since `depth`, marking write-locked `Shared`
/// blocks damaged so half-finished updates are never observed.
// errors #containing-a-bug-to-one-task
pub(crate) fn poison_and_unlock_since(depth: usize) {
    let taken: Vec<(usize, bool)> = HELD.with_borrow_mut(|held| {
        if held.len() <= depth {
            Vec::new()
        } else {
            held.drain(depth..).collect()
        }
    });
    for (addr, is_write) in taken.into_iter().rev() {
        // SAFETY: every entry in `HELD` was locked by this thread and stays
        // live while the caller holds its handle.
        let lock = &unsafe { header(addr as *mut u8) }.lock;
        if is_write {
            lock.store(DAMAGED, Ordering::Release);
        } else {
            lock.fetch_sub(1, Ordering::Release);
        }
    }
}

/// # Safety
///
/// `block` must be a block made here that has not been freed.
unsafe fn header<'a>(block: *mut u8) -> &'a Header {
    // SAFETY: the caller promises a live block, which starts with this.
    unsafe { &*block.cast::<Header>() }
}

fn layout(size: usize) -> Layout {
    Layout::from_size_align(INSIDE + size, ALIGN).expect("a shared object is small")
}

/// Room for a shared object of `size` bytes, with one handle. The
/// caller writes the object where [`jolt_shared_inside`] says. `let_go`
/// lets go of what the object holds, where it holds something.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_shared_new(size: usize, let_go: Option<LetGo>) -> *mut u8 {
    let layout = layout(size);
    // SAFETY: the layout has a size above zero.
    let block = unsafe { alloc::alloc(layout) };
    if block.is_null() {
        alloc::handle_alloc_error(layout);
    }
    memory::made();
    // SAFETY: the block has room for the header.
    unsafe {
        block.cast::<Header>().write(Header {
            handles: AtomicUsize::new(1),
            weak: AtomicUsize::new(1),
            lock: AtomicIsize::new(0),
            size,
            let_go,
        });
    }
    block
}

/// Where the object of the block is kept.
///
/// # Safety
///
/// `block` must be a block made here that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shared_inside(block: *mut u8) -> *mut u8 {
    // SAFETY: the object follows the header.
    unsafe { block.add(INSIDE) }
}

/// Records one more handle to the object. Nothing is done for none.
///
/// # Safety
///
/// `block` must be null or a block whose object has a handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shared_retain(block: *mut u8) {
    if !block.is_null() {
        // SAFETY: the caller promises a live block.
        unsafe { header(block) }
            .handles
            .fetch_add(1, Ordering::Relaxed);
    }
}

/// Records that a handle is done with the object. With the last one,
/// the object is let go of, and the block is freed unless a weak handle
/// still keeps it.
///
/// # Safety
///
/// `block` must be null or a block whose object has a handle, which the
/// holder must not use again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shared_release(block: *mut u8) {
    if block.is_null() {
        return;
    }
    // SAFETY: the caller promises a live block with a handle.
    unsafe {
        if header(block).handles.fetch_sub(1, Ordering::Release) != 1 {
            return;
        }
        fence(Ordering::Acquire);
        if let Some(let_go) = header(block).let_go {
            let_go(jolt_shared_inside(block));
        }
        jolt_weak_release(block);
    }
}

/// A weak handle to the object: it keeps the block, and not the object.
///
/// # Safety
///
/// `block` must be a block whose object has a handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shared_weak(block: *mut u8) -> *mut u8 {
    // SAFETY: the caller promises a live block.
    unsafe { header(block) }
        .weak
        .fetch_add(1, Ordering::Relaxed);
    block
}

/// Records one more weak handle. Nothing is done for none.
///
/// # Safety
///
/// `block` must be null or a block that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_weak_retain(block: *mut u8) {
    if !block.is_null() {
        // SAFETY: the caller promises a live block.
        unsafe { header(block) }
            .weak
            .fetch_add(1, Ordering::Relaxed);
    }
}

/// Records that a weak handle is done, and frees the block where that
/// was the last thing that kept it.
///
/// # Safety
///
/// `block` must be null or a block that has not been freed, and the
/// holder must not use it again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_weak_release(block: *mut u8) {
    if block.is_null() {
        return;
    }
    // SAFETY: the caller promises a live block with a weak handle.
    unsafe {
        let held = header(block);
        if held.weak.fetch_sub(1, Ordering::Release) != 1 {
            return;
        }
        fence(Ordering::Acquire);
        let layout = layout(held.size);
        memory::freed();
        alloc::dealloc(block, layout);
    }
}

/// A handle to the object a weak handle is of, or none where the object
/// is gone.
///
/// # Safety
///
/// `block` must be a block that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_weak_deref(block: *mut u8) -> *mut u8 {
    // SAFETY: the caller promises a live block.
    let handles = &unsafe { header(block) }.handles;
    let mut known = handles.load(Ordering::Relaxed);
    loop {
        if known == 0 {
            return ptr::null_mut();
        }
        match handles.compare_exchange_weak(known, known + 1, Ordering::Acquire, Ordering::Relaxed)
        {
            Ok(_) => return block,
            Err(now) => known = now,
        }
    }
}

/// Takes the lock of the object, to change it where `changes` is not 0
/// and to read it otherwise: 1 once it is taken. A lock that another
/// thread holds is waited for. One that this thread holds in a way that
/// cannot be shared is not taken: 0.
///
/// # Safety
///
/// `block` must be a block whose object has a handle.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn jolt_shared_lock(block: *mut u8, changes: u8) -> u8 {
    // SAFETY: the caller promises a live block.
    let lock = &unsafe { header(block) }.lock;
    let mine = HELD.with_borrow(|held| held.iter().any(|&(addr, _)| addr == block as usize));
    loop {
        let known = lock.load(Ordering::Relaxed);
        if known == DAMAGED {
            let message =
                b"bug[damaged-shared]: this `Shared` was being updated when an isolated task crashed\n";
            // SAFETY: static byte string is readable for its length.
            unsafe { crate::bug::jolt_bug(message.as_ptr(), message.len()) };
        }
        let wanted = match (changes != 0, known) {
            (true, 0) => -1,
            (false, readers) if readers >= 0 => readers + 1,
            _ if mine => return 0,
            _ => {
                thread::yield_now();
                continue;
            }
        };
        if lock
            .compare_exchange_weak(known, wanted, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            HELD.with_borrow_mut(|held| held.push((block as usize, changes != 0)));
            return 1;
        }
    }
}

/// Gives back the lock that [`jolt_shared_lock`] took with the same
/// `changes`.
///
/// # Safety
///
/// `block` must be a block whose object has a handle and whose lock was
/// taken that way by this thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shared_unlock(block: *mut u8, changes: u8) {
    // SAFETY: the caller promises a live block.
    let lock = &unsafe { header(block) }.lock;
    if changes != 0 {
        lock.store(0, Ordering::Release);
    } else {
        lock.fetch_sub(1, Ordering::Release);
    }
    HELD.with_borrow_mut(|held| {
        if let Some(at) = held.iter().rposition(|&(taken, _)| taken == block as usize) {
            held.remove(at);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{
        jolt_shared_inside, jolt_shared_lock, jolt_shared_new, jolt_shared_release,
        jolt_shared_retain, jolt_shared_unlock, jolt_shared_weak, jolt_weak_deref,
        jolt_weak_release,
    };

    #[test]
    fn a_weak_handle_gives_the_object_while_a_handle_keeps_it() {
        let shared = jolt_shared_new(8, None);
        // SAFETY: each handle is used while it is held, and let go of once.
        unsafe {
            jolt_shared_inside(shared).cast::<u64>().write(7);
            let weak = jolt_shared_weak(shared);
            let again = jolt_weak_deref(weak);
            assert_eq!(jolt_shared_inside(again).cast::<u64>().read(), 7);
            jolt_shared_release(again);
            jolt_shared_release(shared);
            assert!(jolt_weak_deref(weak).is_null());
            jolt_weak_release(weak);
        }
    }

    #[test]
    fn an_object_is_read_by_many_and_changed_by_one() {
        let shared = jolt_shared_new(8, None);
        // SAFETY: as above.
        unsafe {
            jolt_shared_retain(shared);
            assert_eq!(
                (jolt_shared_lock(shared, 0), jolt_shared_lock(shared, 0)),
                (1, 1)
            );
            assert_eq!(jolt_shared_lock(shared, 1), 0);
            jolt_shared_unlock(shared, 0);
            jolt_shared_unlock(shared, 0);
            assert_eq!(
                (jolt_shared_lock(shared, 1), jolt_shared_lock(shared, 0)),
                (1, 0)
            );
            jolt_shared_unlock(shared, 1);
            jolt_shared_release(shared);
            jolt_shared_release(shared);
        }
    }
}
