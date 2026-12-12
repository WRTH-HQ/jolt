//! Heap-allocated values for recursive types and dynamic interface values,
//! reference-counted in the same way as closures and arrays.

use std::alloc::{self, Layout};
use std::mem;
use std::sync::atomic::{AtomicUsize, Ordering, fence};

use crate::memory;

type DropFn = unsafe extern "C" fn(*mut u8);

#[repr(C)]
struct Header {
    count: AtomicUsize,
    size: usize,
    drop: Option<DropFn>,
    _pad: usize,
}

const FREED: usize = usize::MAX;
const ALIGNMENT: usize = 16;
const HEADER_SIZE: usize = mem::size_of::<Header>();

fn layout(payload_size: usize) -> Layout {
    let total = HEADER_SIZE
        .checked_add(payload_size)
        .expect("a boxed value fits in memory");
    Layout::from_size_align(total, ALIGNMENT).expect("a boxed value fits in memory")
}

/// Allocates a heap box for a payload of `size` bytes with initial refcount 1,
/// returning a 16-byte-aligned pointer to the payload.
///
/// # Safety
///
/// `drop`, when given, must be safe to call once with the returned payload
/// pointer after the caller initializes it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_box_new(size: usize, drop: Option<DropFn>) -> *mut u8 {
    let layout = layout(size);
    // SAFETY: `layout.size() >= HEADER_SIZE > 0`.
    let block = unsafe { alloc::alloc(layout) };
    if block.is_null() {
        alloc::handle_alloc_error(layout);
    }
    // SAFETY: `block` is suitably aligned and large enough for `Header`.
    unsafe {
        block.cast::<Header>().write(Header {
            count: AtomicUsize::new(1),
            size: layout.size(),
            drop,
            _pad: 0,
        });
    }
    memory::made();
    // SAFETY: `HEADER_SIZE <= layout.size()`.
    unsafe { block.add(HEADER_SIZE) }
}

/// Increments the reference count of a heap box. No-op for null.
///
/// # Safety
///
/// `payload` must be null or a payload pointer returned by [`jolt_box_new`]
/// that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_box_retain(payload: *const u8) {
    if payload.is_null() {
        return;
    }
    // SAFETY: `payload` points `HEADER_SIZE` bytes past the `Header`.
    let header = unsafe { &*payload.sub(HEADER_SIZE).cast::<Header>() };
    if header.count.load(Ordering::Relaxed) == FREED {
        memory::used_after_free("boxed value");
    }
    header.count.fetch_add(1, Ordering::Relaxed);
}

/// Decrements the reference count of a heap box, running `drop` and freeing
/// the block when the last reference is released. No-op for null.
///
/// # Safety
///
/// `payload` must be null or a live payload pointer returned by [`jolt_box_new`],
/// and the caller must not use it again after release.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_box_release(payload: *mut u8) {
    if payload.is_null() {
        return;
    }
    // SAFETY: `payload` points `HEADER_SIZE` bytes past the `Header`.
    let block = unsafe { payload.sub(HEADER_SIZE) };
    let header = unsafe { &*block.cast::<Header>() };
    if header.count.load(Ordering::Relaxed) == FREED {
        memory::used_after_free("boxed value");
    }
    if header.count.fetch_sub(1, Ordering::Release) != 1 {
        return;
    }
    fence(Ordering::Acquire);
    let total = header.size;
    let drop = header.drop;
    if let Some(drop) = drop {
        // SAFETY: last owner, payload initialized by caller.
        unsafe { drop(payload) };
    }
    memory::freed();
    if memory::is_checked() {
        header.count.store(FREED, Ordering::Relaxed);
        return;
    }
    let layout = Layout::from_size_align(total, ALIGNMENT).expect("stored layout is valid");
    // SAFETY: `block` was allocated with `layout` in `jolt_box_new`.
    unsafe { alloc::dealloc(block, layout) };
}
