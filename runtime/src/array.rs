//! Arrays: a block that holds the elements one after another, shared by
//! counting who holds the array.
//!
//! The block starts with a [`Header`]. The compiler knows the size of an
//! element and gives the code that lets go of what the elements hold,
//! and the code that records one more holder of each.
//!
//! An array that was moved is still held by the variable it moved out
//! of, which never reads it again and lets go of it when its block ends.
//! So an array that grows while two places hold it grows into a block of
//! its own, and the old block stays as it is for the other place.

use std::alloc::{self, Layout};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::memory;

/// Does something to the `length` elements that start at `elements`:
/// lets go of what each holds, or records one more holder of it.
type Each = unsafe extern "C" fn(*mut u8, usize);

/// What a block starts with. The elements follow at [`ELEMENTS`].
#[repr(C)]
struct Header {
    /// How many places hold the array.
    count: AtomicUsize,
    /// How many elements the array has.
    length: usize,
    /// How many elements the block has room for.
    capacity: usize,
    /// How many bytes one element takes.
    element: usize,
    drop: Option<Each>,
}

/// The count of a block that the memory check has freed.
const FREED: usize = usize::MAX;

/// What every element the compiler lays out fits.
const ALIGNMENT: usize = 16;

/// Where the elements start in a block.
const ELEMENTS: usize = 48;

fn layout(element: usize, capacity: usize) -> Layout {
    let size = element
        .checked_mul(capacity)
        .and_then(|size| size.checked_add(ELEMENTS))
        .expect("an array fits in memory");
    Layout::from_size_align(size, ALIGNMENT).expect("an array fits in memory")
}

fn allocate(element: usize, capacity: usize, drop: Option<Each>) -> *mut u8 {
    let layout = layout(element, capacity);
    // SAFETY: the layout has room for the header, so it is not empty.
    let block = unsafe { alloc::alloc(layout) };
    if block.is_null() {
        alloc::handle_alloc_error(layout);
    }
    // SAFETY: the block is large enough for the header, aligned for it,
    // and nothing else has its address yet.
    unsafe {
        block.cast::<Header>().write(Header {
            count: AtomicUsize::new(1),
            length: 0,
            capacity,
            element,
            drop,
        });
    }
    memory::made();
    block
}

/// The header of `block`, when there is a block: an array with no
/// elements and no room has none.
///
/// # Safety
///
/// `block` must be null or a block made here that has not been freed.
unsafe fn header<'a>(block: *mut u8) -> Option<&'a mut Header> {
    // SAFETY: the caller promises a block that is not null has a header.
    let header = unsafe { block.cast::<Header>().as_mut() }?;
    if header.count.load(Ordering::Relaxed) == FREED {
        memory::used_after_free("array");
    }
    Some(header)
}

/// How many elements the array has.
///
/// # Safety
///
/// `block` must be null or a block made here that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_length(block: *mut u8) -> usize {
    // SAFETY: the caller's promise is the one `header` asks for.
    unsafe { header(block) }.map_or(0, |header| header.length)
}

/// Where the elements of the array start. Null for an array with no
/// block.
///
/// # Safety
///
/// `block` must be null or a block made here that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_elements(block: *mut u8) -> *mut u8 {
    // SAFETY: the caller's promise is the one `header` asks for.
    if unsafe { header(block) }.is_none() {
        return ptr::null_mut();
    }
    // SAFETY: the elements start inside the block.
    unsafe { block.add(ELEMENTS) }
}

/// Makes room for one more element at the end of the array that the
/// variable at `place` holds, counts it as an element, and gives the
/// place to write it to. `element` is the size of one, `drop` lets go of
/// what elements hold, and `retain` records one more holder of each.
///
/// # Safety
///
/// `place` must hold null or a block made here that has not been freed,
/// whose elements have the size `element`. The caller must write an
/// element to the place it is given before anything reads the array.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_grow(
    place: *mut *mut u8,
    element: usize,
    drop: Option<Each>,
    retain: Option<Each>,
) -> *mut u8 {
    // SAFETY: the caller promises that `place` holds an array.
    let block = unsafe { *place };
    // SAFETY: the caller's promise is the one `header` asks for.
    let (length, capacity, shared) = match unsafe { header(block) } {
        Some(header) => (
            header.length,
            header.capacity,
            header.count.load(Ordering::Relaxed) > 1,
        ),
        None => (0, 0, false),
    };
    let mut grown = block;
    if shared || length == capacity {
        let room = if length == capacity {
            (capacity * 2).max(4)
        } else {
            capacity
        };
        grown = allocate(element, room, drop);
        if length > 0 {
            // SAFETY: both blocks have room for `length` elements, and
            // the new one is not the old one.
            unsafe {
                ptr::copy_nonoverlapping(
                    block.add(ELEMENTS),
                    grown.add(ELEMENTS),
                    length * element,
                );
            }
        }
        if shared {
            // The other place still holds the old block and what is in
            // it, so the new block holds each element once more.
            if let Some(retain) = retain {
                // SAFETY: the new block holds `length` whole elements.
                unsafe { retain(grown.add(ELEMENTS), length) };
            }
            // SAFETY: this place held the old block and lets go of it.
            unsafe { jolt_array_release(block) };
        } else if !block.is_null() {
            // The elements have moved to the new block.
            // SAFETY: no other place holds the old block.
            unsafe { free(block) };
        }
        // SAFETY: the caller promises that `place` can be written.
        unsafe { *place = grown };
    }
    // SAFETY: `grown` is a block made here with room past `length`.
    unsafe {
        let header = &mut *grown.cast::<Header>();
        header.length = length + 1;
        grown.add(ELEMENTS + length * element)
    }
}

/// Takes the last element off the array and gives the place it is at,
/// for the caller to read it from. Null when the array has no elements.
///
/// # Safety
///
/// `block` must be null or a block made here that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_shrink(block: *mut u8) -> *mut u8 {
    // SAFETY: the caller's promise is the one `header` asks for.
    let Some(header) = (unsafe { header(block) }) else {
        return ptr::null_mut();
    };
    if header.length == 0 {
        return ptr::null_mut();
    }
    header.length -= 1;
    // SAFETY: the element is inside the block.
    unsafe { block.add(ELEMENTS + header.length * header.element) }
}

/// Records one more place that holds the array.
///
/// # Safety
///
/// `block` must be null or a block made here that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_retain(block: *mut u8) {
    // SAFETY: the caller's promise is the one `header` asks for.
    if let Some(header) = unsafe { header(block) } {
        header.count.fetch_add(1, Ordering::Relaxed);
    }
}

/// Records one place fewer that holds the array. When that was the last,
/// lets go of what its elements hold and frees the block.
///
/// # Safety
///
/// `block` must be null or a block made here that has not been freed,
/// and the caller must not use it again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_release(block: *mut u8) {
    // SAFETY: the caller's promise is the one `header` asks for.
    let Some(header) = (unsafe { header(block) }) else {
        return;
    };
    if header.count.fetch_sub(1, Ordering::Release) != 1 {
        return;
    }
    header.count.load(Ordering::Acquire);
    if let Some(drop) = header.drop {
        // SAFETY: no place holds the array any more, and the compiler
        // gave this code for the elements it laid out.
        unsafe { drop(block.add(ELEMENTS), header.length) };
    }
    // SAFETY: no place holds the block any more.
    unsafe { free(block) };
}

/// Frees a block that no place holds, without touching its elements.
///
/// # Safety
///
/// `block` must be a block made here that no place holds any more.
unsafe fn free(block: *mut u8) {
    // SAFETY: the caller promises a block made here.
    let header = unsafe { &*block.cast::<Header>() };
    memory::freed();
    if memory::is_checked() {
        header.count.store(FREED, Ordering::Relaxed);
        return;
    }
    let layout = layout(header.element, header.capacity);
    // SAFETY: the block was made by `allocate` with this layout.
    unsafe { alloc::dealloc(block, layout) };
}

#[cfg(test)]
mod tests {
    use std::ptr;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{
        jolt_array_grow, jolt_array_length, jolt_array_release, jolt_array_retain,
        jolt_array_shrink,
    };

    static DROPPED: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn count_drop(_elements: *mut u8, length: usize) {
        DROPPED.fetch_add(length, Ordering::Relaxed);
    }

    // types #arrays-map-and-set
    #[test]
    fn an_array_grows_and_gives_its_last_element_back() {
        let mut array: *mut u8 = ptr::null_mut();
        // SAFETY: `array` holds null or a block made by `jolt_array_grow`,
        // and each element is written before it is read.
        unsafe {
            for value in 0..10_u64 {
                let at = jolt_array_grow(&raw mut array, 8, None, None);
                at.cast::<u64>().write(value);
            }
            assert_eq!(jolt_array_length(array), 10);
            let last = jolt_array_shrink(array);
            assert_eq!(last.cast::<u64>().read(), 9);
            assert_eq!(jolt_array_length(array), 9);
            jolt_array_release(array);
        }
    }

    // types #arrays-map-and-set
    #[test]
    fn an_array_that_two_places_hold_grows_into_a_block_of_its_own() {
        let mut array: *mut u8 = ptr::null_mut();
        // SAFETY: as above, and the old block is released once by each
        // of the two places that hold it.
        unsafe {
            let at = jolt_array_grow(&raw mut array, 8, Some(count_drop), None);
            at.cast::<u64>().write(1);
            let other = array;
            jolt_array_retain(other);
            let at = jolt_array_grow(&raw mut array, 8, Some(count_drop), None);
            at.cast::<u64>().write(2);
            assert_ne!(array, other);
            assert_eq!(jolt_array_length(other), 1);
            assert_eq!(jolt_array_length(array), 2);
            jolt_array_release(other);
            jolt_array_release(array);
        }
        assert_eq!(DROPPED.load(Ordering::Relaxed), 3);
    }
}
