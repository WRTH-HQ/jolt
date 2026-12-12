//! Raw heap allocation backing `std/mem` (`alloc`, `realloc`, `free`, and `Arena`).

use std::alloc::{self, Layout};
use std::ptr;

use crate::memory;

#[repr(C)]
struct Header {
    size: usize,
    align: usize,
}

const MIN_ALIGN: usize = 16;

const _: () = assert!(std::mem::size_of::<Header>() <= MIN_ALIGN);

fn effective_align(align: usize) -> usize {
    let aligned = align.max(MIN_ALIGN);
    debug_assert!(aligned.is_power_of_two());
    aligned
}

fn block_layout(size: usize, align: usize) -> Layout {
    let total = align
        .checked_add(size)
        .expect("allocation size overflows address space");
    Layout::from_size_align(total, align).expect("valid allocation layout")
}

/// Allocates `size` bytes aligned to at least `align` (power of two).
/// Returns null when `size` is zero.
///
/// # Safety
///
/// `align` must be zero or a power of two.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_mem_alloc(size: usize, align: usize) -> *mut u8 {
    if size == 0 {
        return ptr::null_mut();
    }
    let align = effective_align(align);
    let layout = block_layout(size, align);
    // SAFETY: `layout.size() >= MIN_ALIGN > 0`.
    let base = unsafe { alloc::alloc(layout) };
    if base.is_null() {
        alloc::handle_alloc_error(layout);
    }
    // SAFETY: `base` has `align` bytes before user memory, enough for `Header`.
    let user = unsafe { base.add(align) };
    // SAFETY: `user` is aligned to `align >= MIN_ALIGN`, so `sub(1)` is aligned for `Header`.
    unsafe {
        user.cast::<Header>().sub(1).write(Header { size, align });
    }
    memory::made();
    user
}

/// Frees memory previously returned by [`jolt_mem_alloc`] or [`jolt_mem_realloc`].
/// A null pointer is ignored.
///
/// # Safety
///
/// `ptr` must be null or a live pointer returned by [`jolt_mem_alloc`] or
/// [`jolt_mem_realloc`], and must not be freed more than once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_mem_free(ptr: *mut u8) {
    if ptr.is_null() {
        return;
    }
    // SAFETY: caller promises `ptr` came from `jolt_mem_alloc`/`jolt_mem_realloc`.
    let header = unsafe { ptr.cast::<Header>().sub(1).read() };
    // SAFETY: `ptr == base + header.align` for the original layout.
    let base = unsafe { ptr.sub(header.align) };
    let layout = block_layout(header.size, header.align);
    // SAFETY: `base` was allocated with `layout`.
    unsafe { alloc::dealloc(base, layout) };
    memory::freed();
}

/// Resizes an allocation from [`jolt_mem_alloc`] or [`jolt_mem_realloc`] to
/// `new_size` bytes with at least `align` alignment.
///
/// # Safety
///
/// `ptr` must be null or a live pointer returned by [`jolt_mem_alloc`] or
/// [`jolt_mem_realloc`], and `align` must be zero or a power of two.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_mem_realloc(ptr: *mut u8, new_size: usize, align: usize) -> *mut u8 {
    if ptr.is_null() {
        // SAFETY: forwarded from caller's `align` precondition.
        return unsafe { jolt_mem_alloc(new_size, align) };
    }
    if new_size == 0 {
        // SAFETY: caller promises `ptr` is live.
        unsafe { jolt_mem_free(ptr) };
        return ptr::null_mut();
    }
    // SAFETY: caller promises `ptr` came from `jolt_mem_alloc`/`jolt_mem_realloc`.
    let old = unsafe { ptr.cast::<Header>().sub(1).read() };
    let want_align = effective_align(align).max(old.align);
    if want_align == old.align && !memory::is_checked() {
        // SAFETY: `ptr == base + old.align`.
        let base = unsafe { ptr.sub(old.align) };
        let old_layout = block_layout(old.size, old.align);
        let new_layout = block_layout(new_size, old.align);
        // SAFETY: `base` was allocated with `old_layout` and `new_layout` shares alignment.
        let resized = unsafe { alloc::realloc(base, old_layout, new_layout.size()) };
        if resized.is_null() {
            alloc::handle_alloc_error(new_layout);
        }
        // SAFETY: `resized` has `old.align + new_size` bytes.
        let user = unsafe { resized.add(old.align) };
        // SAFETY: header sits directly before `user`.
        unsafe {
            user.cast::<Header>().sub(1).write(Header {
                size: new_size,
                align: old.align,
            });
        }
        return user;
    }
    // SAFETY: `want_align` is a power of two.
    let fresh = unsafe { jolt_mem_alloc(new_size, want_align) };
    let copy_len = old.size.min(new_size);
    // SAFETY: `ptr` has `old.size` bytes and `fresh` has `new_size` bytes and do not overlap.
    unsafe {
        ptr::copy_nonoverlapping(ptr, fresh, copy_len);
        jolt_mem_free(ptr);
    }
    fresh
}

#[cfg(test)]
mod tests {
    use super::{jolt_mem_alloc, jolt_mem_free, jolt_mem_realloc};

    #[test]
    fn alloc_realloc_and_free_preserve_alignment_and_bytes() {
        // SAFETY: matching alloc/realloc/free lifecycle with valid alignments.
        unsafe {
            let p = jolt_mem_alloc(16, 64);
            assert!(!p.is_null());
            assert_eq!((p as usize) % 64, 0);
            for i in 0..16u8 {
                p.add(i as usize).write(i + 1);
            }
            let bigger = jolt_mem_realloc(p, 128, 64);
            assert!(!bigger.is_null());
            assert_eq!((bigger as usize) % 64, 0);
            for i in 0..16u8 {
                assert_eq!(bigger.add(i as usize).read(), i + 1);
            }
            jolt_mem_free(bigger);
            jolt_mem_free(std::ptr::null_mut());
        }
    }
}
