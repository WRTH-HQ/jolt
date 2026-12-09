//! Closures that are kept: the variables one uses, shared by counting who
//! holds the closure.
//!
//! A kept closure takes its variables with it. They live in a block that
//! starts with a [`Header`]; the compiler lays the variables out after it
//! and gives the code that lets go of what they hold.

use std::alloc::{self, Layout};
use std::mem;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::memory;

/// Lets go of what the variables in a block hold.
type Drop = unsafe extern "C" fn(*mut u8);

/// What a block starts with.
#[repr(C)]
struct Header {
    /// How many places hold the closure.
    count: AtomicUsize,
    /// How many bytes the block has, the header included.
    size: usize,
    drop: Option<Drop>,
}

/// The count of a block that the memory check has freed.
const FREED: usize = usize::MAX;

/// What every variable the compiler lays out in a block fits.
const ALIGNMENT: usize = 16;

fn layout(size: usize) -> Layout {
    let size = size.max(mem::size_of::<Header>());
    Layout::from_size_align(size, ALIGNMENT).expect("a closure fits in memory")
}

/// Makes a block of `size` bytes that one place holds. The bytes after
/// the header are for the caller to fill.
///
/// # Safety
///
/// `drop`, when given, must be safe to call once with the block, after
/// the caller has filled it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_closure_new(size: usize, drop: Option<Drop>) -> *mut u8 {
    let layout = layout(size);
    // SAFETY: the layout is as large as a `Header`, so it is not empty.
    let block = unsafe { alloc::alloc(layout) };
    if block.is_null() {
        alloc::handle_alloc_error(layout);
    }
    // SAFETY: the block is large enough for the header, aligned for it,
    // and nothing else has its address yet.
    unsafe {
        block.cast::<Header>().write(Header {
            count: AtomicUsize::new(1),
            size: layout.size(),
            drop,
        });
    }
    memory::made();
    block
}

/// Records one more place that holds the closure. A closure that uses no
/// variable has no block, and `block` is then null.
///
/// # Safety
///
/// `block` must be null or a block made by [`jolt_closure_new`] that has
/// not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_closure_retain(block: *const u8) {
    // SAFETY: the caller promises a block that is not null has a header.
    let Some(header) = (unsafe { block.cast::<Header>().as_ref() }) else {
        return;
    };
    if header.count.load(Ordering::Relaxed) == FREED {
        memory::used_after_free("closure");
    }
    header.count.fetch_add(1, Ordering::Relaxed);
}

/// Records one place fewer that holds the closure. When that was the
/// last, lets go of what its variables hold and frees the block.
///
/// # Safety
///
/// `block` must be null or a block made by [`jolt_closure_new`] that has
/// not been freed, and the caller must not use it again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_closure_release(block: *mut u8) {
    // SAFETY: the caller promises a block that is not null has a header.
    let Some(header) = (unsafe { block.cast::<Header>().as_ref() }) else {
        return;
    };
    if header.count.load(Ordering::Relaxed) == FREED {
        memory::used_after_free("closure");
    }
    if header.count.fetch_sub(1, Ordering::Release) != 1 {
        return;
    }
    // Another thread that let go just before must be done with the block
    // before it is freed.
    header.count.load(Ordering::Acquire);
    if let Some(drop) = header.drop {
        // SAFETY: no place holds the closure any more, and the compiler
        // gave this code for the variables it laid out in the block.
        unsafe { drop(block) };
    }
    memory::freed();
    if memory::is_checked() {
        header.count.store(FREED, Ordering::Relaxed);
        return;
    }
    let layout = layout(header.size);
    // SAFETY: the block was made by `jolt_closure_new` with this layout,
    // and no place holds it any more.
    unsafe { alloc::dealloc(block, layout) };
}

#[cfg(test)]
mod tests {
    use std::mem;
    use std::ptr;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{Header, jolt_closure_new, jolt_closure_release, jolt_closure_retain};

    static DROPPED: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn count_drop(_block: *mut u8) {
        DROPPED.fetch_add(1, Ordering::Relaxed);
    }

    // ownership #6
    #[test]
    fn a_closure_lets_go_of_its_variables_with_its_last_holder() {
        let size = mem::size_of::<Header>() + mem::size_of::<f64>();
        // SAFETY: the block is live until the second release, and
        // `count_drop` reads nothing from it.
        unsafe {
            let block = jolt_closure_new(size, Some(count_drop));
            jolt_closure_retain(block);
            jolt_closure_release(block);
            assert_eq!(DROPPED.load(Ordering::Relaxed), 0);
            jolt_closure_release(block);
            assert_eq!(DROPPED.load(Ordering::Relaxed), 1);
        }
    }

    // ownership #6
    #[test]
    fn a_closure_with_no_variables_has_nothing_to_count() {
        // SAFETY: a null block is one of a closure that uses no variable.
        unsafe {
            jolt_closure_retain(ptr::null());
            jolt_closure_release(ptr::null_mut());
        }
    }
}
