//! Shared objects: one object with many handles, which `new Shared(value)`
//! makes, and the handles that do not keep it, which `weak()` gives.
//!
//! A shared object is one block: what the runtime keeps of it, then the
//! object itself. A handle is the address of the block. The object is
//! let go of with the last handle, and the block is freed once the last
//! weak handle is gone as well. `read` and `update` reach the object
//! while they hold its lock, which says whether it is being read, and by
//! how many, or changed.
// concurrency #two-ways-for-tasks-to-exchange-data

use std::alloc::{self, Layout};
use std::ptr;

use crate::memory;

/// How far into a block the object starts.
const INSIDE: usize = 48;
const ALIGN: usize = 16;

/// Lets go of what the object at the address holds.
type LetGo = unsafe extern "C" fn(*mut u8);

#[repr(C)]
struct Header {
    /// How many handles keep the object.
    handles: usize,
    /// How many weak handles keep the block.
    weak: usize,
    /// How the object is in use: by this many readers, or by one that
    /// changes it, which is -1.
    lock: isize,
    /// How many bytes the object takes.
    size: usize,
    let_go: Option<LetGo>,
}

/// # Safety
///
/// `block` must be a block made here that has not been freed.
unsafe fn header<'a>(block: *mut u8) -> &'a mut Header {
    // SAFETY: the caller promises a live block, which starts with this.
    unsafe { &mut *block.cast::<Header>() }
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
            handles: 1,
            weak: 0,
            lock: 0,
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
        unsafe { header(block) }.handles += 1;
    }
}

/// Frees the block where nothing holds it any more.
///
/// # Safety
///
/// `block` must be a block made here that has not been freed.
unsafe fn freed_if_unheld(block: *mut u8) {
    // SAFETY: the caller promises a live block.
    unsafe {
        let held = header(block);
        if held.handles == 0 && held.weak == 0 {
            let layout = layout(held.size);
            memory::freed();
            alloc::dealloc(block, layout);
        }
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
        let held = header(block);
        held.handles -= 1;
        if held.handles > 0 {
            return;
        }
        // The object is let go of while a weak handle count keeps the
        // block: what the object holds may hold one to this block.
        held.weak += 1;
        if let Some(let_go) = held.let_go {
            let_go(jolt_shared_inside(block));
        }
        header(block).weak -= 1;
        freed_if_unheld(block);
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
    unsafe { header(block) }.weak += 1;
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
        unsafe { header(block) }.weak += 1;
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
        header(block).weak -= 1;
        freed_if_unheld(block);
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
    let held = unsafe { header(block) };
    if held.handles == 0 {
        return ptr::null_mut();
    }
    held.handles += 1;
    block
}

/// Takes the lock of the object, to change it where `changes` is not 0
/// and to read it otherwise: 1 when it is taken. It is not where the
/// object is being changed, or is being read and is to be changed.
///
/// # Safety
///
/// `block` must be a block whose object has a handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shared_lock(block: *mut u8, changes: u8) -> u8 {
    // SAFETY: the caller promises a live block.
    let held = unsafe { header(block) };
    match (changes != 0, held.lock) {
        (true, 0) => held.lock = -1,
        (false, readers) if readers >= 0 => held.lock = readers + 1,
        _ => return 0,
    }
    1
}

/// Gives back the lock that [`jolt_shared_lock`] took with the same
/// `changes`.
///
/// # Safety
///
/// `block` must be a block whose object has a handle and whose lock was
/// taken that way.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_shared_unlock(block: *mut u8, changes: u8) {
    // SAFETY: the caller promises a live block.
    let held = unsafe { header(block) };
    held.lock = if changes != 0 { 0 } else { held.lock - 1 };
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
