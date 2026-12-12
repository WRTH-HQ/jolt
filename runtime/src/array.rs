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
use std::slice;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::memory;
use crate::string::JoltString;

type Each = unsafe extern "C" fn(*mut u8, usize);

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

const FREED: usize = usize::MAX;

const ALIGNMENT: usize = 16;

const ELEMENTS: usize = 48;

const _: () = assert!(std::mem::size_of::<Header>() <= ELEMENTS);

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

/// Allocates a `Bytes` (`u8[]`) block copied from `bytes`.
pub(crate) fn from_bytes(bytes: &[u8]) -> *mut u8 {
    if bytes.is_empty() {
        return ptr::null_mut();
    }
    let block = allocate(1, bytes.len(), None);
    // SAFETY: `allocate` reserved `ELEMENTS + bytes.len()` bytes.
    unsafe {
        (*block.cast::<Header>()).length = bytes.len();
        ptr::copy_nonoverlapping(bytes.as_ptr(), block.add(ELEMENTS), bytes.len());
    }
    block
}

/// Borrows the raw byte slice of a `Bytes` (`u8[]`) block.
///
/// # Safety
/// `block` must be null or a live `Bytes` array block.
pub(crate) unsafe fn as_bytes<'a>(block: *mut u8) -> &'a [u8] {
    // SAFETY: caller promises `block` is null or live.
    let Some(header) = (unsafe { header(block) }) else {
        return &[];
    };
    if header.length == 0 {
        return &[];
    }
    // SAFETY: `header` confirmed `block` has `header.length` initialized bytes at `ELEMENTS`.
    unsafe { slice::from_raw_parts(block.add(ELEMENTS), header.length) }
}

/// Allocates an empty array block with room for `capacity` elements, or
/// returns null when `capacity` is zero.
///
/// # Safety
///
/// `drop`, when present, must match elements of size `element`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_with_capacity(
    capacity: usize,
    element: usize,
    drop: Option<Each>,
) -> *mut u8 {
    if capacity == 0 {
        return ptr::null_mut();
    }
    allocate(element, capacity, drop)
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

/// Notes that every element of the array has moved out of it: the array
/// has none from here, and lets go of nothing they held.
///
/// # Safety
///
/// `block` must be null or a block made here that has not been freed,
/// and one place alone must hold it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_emptied(block: *mut u8) {
    // SAFETY: the caller's promise is the one `header` asks for.
    if let Some(header) = unsafe { header(block) } {
        header.length = 0;
    }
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
        if !shared && !block.is_null() && !memory::is_checked() {
            let old_layout = layout(element, capacity);
            let new_layout = layout(element, room);
            // SAFETY: `block` was allocated with `old_layout`, no other place holds it,
            // and `new_layout` has the same alignment and room for `room` elements.
            let resized = unsafe { alloc::realloc(block, old_layout, new_layout.size()) };
            if resized.is_null() {
                alloc::handle_alloc_error(new_layout);
            }
            // SAFETY: `resized` begins with the existing `Header`.
            unsafe { (*resized.cast::<Header>()).capacity = room };
            grown = resized;
        } else {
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

/// Where the part from `start` up to `end` of `length` elements begins,
/// and how many elements it has, as `slice` reads the two numbers: each
/// is counted back from the end when it is below zero, and kept inside
/// the elements. With `has_end` 0 the part runs to the last of them.
/// Writes the number of the first element to `first` and returns the
/// count.
///
/// # Safety
///
/// `first` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_range(
    length: usize,
    start: f64,
    end: f64,
    has_end: u8,
    first: *mut usize,
) -> usize {
    let inside = |index: f64| {
        let index = if index.is_nan() { 0.0 } else { index.trunc() };
        let index = if index < 0.0 {
            length as f64 + index
        } else {
            index
        };
        index.clamp(0.0, length as f64) as usize
    };
    let from = inside(start);
    let to = if has_end == 0 { length } else { inside(end) };
    // SAFETY: the caller promises `first` is writable.
    unsafe { first.write(from) };
    to.saturating_sub(from)
}

/// Turns the order of the `count` elements of `element` bytes each that
/// start at `first` around.
///
/// # Safety
///
/// `first` must be where `count` elements of that size start.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_reverse(first: *mut u8, count: usize, element: usize) {
    for index in 0..count / 2 {
        // SAFETY: the caller promises that many elements, and these are
        // two of them, so they do not overlap.
        unsafe {
            let front = first.add(index * element);
            let back = first.add((count - 1 - index) * element);
            ptr::swap_nonoverlapping(front, back, element);
        }
    }
}

/// Takes the first element off the array, writes it to `first` and moves
/// the others one place down. Returns 0, and writes nothing, for an array
/// with no elements.
///
/// # Safety
///
/// `block` must be null or a block made here that has not been freed,
/// and `first` must have room for one of its elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_shift(block: *mut u8, first: *mut u8) -> u8 {
    // SAFETY: the caller's promise is the one `header` asks for.
    let Some(header) = (unsafe { header(block) }) else {
        return 0;
    };
    if header.length == 0 {
        return 0;
    }
    header.length -= 1;
    // SAFETY: the block held one element more than it does now, and
    // `first` has room for one.
    unsafe {
        let elements = block.add(ELEMENTS);
        ptr::copy_nonoverlapping(elements, first, header.element);
        let rest = header.length * header.element;
        ptr::copy(elements.add(header.element), elements, rest);
    }
    1
}

/// Makes room for one more element at the start of the array that the
/// variable at `place` holds, as [`jolt_array_grow`] does at its end,
/// and gives the place to write it to.
///
/// # Safety
///
/// As for [`jolt_array_grow`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_grow_front(
    place: *mut *mut u8,
    element: usize,
    drop: Option<Each>,
    retain: Option<Each>,
) -> *mut u8 {
    // SAFETY: the caller's promise is the one `jolt_array_grow` asks for,
    // and the block it leaves in `place` holds one element more.
    unsafe {
        jolt_array_grow(place, element, drop, retain);
        let block = *place;
        let length = jolt_array_length(block);
        let elements = block.add(ELEMENTS);
        ptr::copy(elements, elements.add(element), (length - 1) * element);
        elements
    }
}

/// The buffer a sort of `length` elements works in: an array of twice
/// as many numbers. The first half holds the numbers of the elements,
/// from 0 up, and the second is room to merge them into.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_array_order(length: f64) -> *mut u8 {
    let length = length as usize;
    if length == 0 {
        return ptr::null_mut();
    }
    let block = allocate(size_of::<f64>(), 2 * length, None);
    // SAFETY: the block was made with room for twice `length` numbers,
    // and nothing else has its address yet.
    unsafe {
        (*block.cast::<Header>()).length = 2 * length;
        let numbers = slice::from_raw_parts_mut(block.add(ELEMENTS).cast::<f64>(), 2 * length);
        for (index, number) in numbers.iter_mut().enumerate() {
            *number = if index < length { index as f64 } else { 0.0 };
        }
    }
    block
}

/// Puts the `length` elements of `element` bytes each that start at
/// `elements` in a new order: element `i` becomes the one that had the
/// number `order[i]`. `order` is an array of numbers whose first ones
/// name each of the elements once. The elements change places where
/// they are, and those numbers are used up to keep track of which have.
///
/// # Safety
///
/// `elements` must be where `length` elements of that size start, and
/// `order` a block made here that has not been freed, or null where
/// `length` is 0. The elements of `order` must be numbers, at least
/// `length` of them, and each of those the number of an element.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_reorder(
    elements: *mut u8,
    length: usize,
    element: usize,
    order: *mut u8,
) {
    if length == 0 {
        return;
    }
    // SAFETY: the caller promises `order` holds `length` numbers.
    let order = unsafe { slice::from_raw_parts_mut(order.add(ELEMENTS).cast::<f64>(), length) };
    for first in 0..length {
        // The elements whose places form one ring are passed around it.
        // The element that started at `first` travels with the swaps and
        // ends where the ring closes.
        let mut to = first;
        loop {
            let from = order[to] as usize;
            order[to] = to as f64;
            if from == first {
                break;
            }
            // SAFETY: the caller promises each number names an element,
            // and `from` differs from `to` inside a ring.
            unsafe {
                let (to, from) = (elements.add(to * element), elements.add(from * element));
                ptr::swap_nonoverlapping(to, from, element);
            }
            to = from;
        }
    }
}

/// Puts the `count` strings that start at `first` in order, the lower
/// code point first. Strings that are equal keep the order they had.
///
/// # Safety
///
/// `first` must be where `count` strings start.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_array_sort_strings(first: *mut u8, count: usize) {
    if count == 0 {
        return;
    }
    // SAFETY: the caller promises that many strings.
    let strings = unsafe { slice::from_raw_parts_mut(first.cast::<JoltString>(), count) };
    strings.sort_by(JoltString::compare);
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
    if header.count.load(Ordering::Relaxed) == 1 {
        std::sync::atomic::fence(Ordering::Acquire);
    } else if header.count.fetch_sub(1, Ordering::Release) != 1 {
        return;
    } else {
        std::sync::atomic::fence(Ordering::Acquire);
    }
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
    use std::slice;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{
        jolt_array_elements, jolt_array_grow, jolt_array_length, jolt_array_order,
        jolt_array_release, jolt_array_reorder, jolt_array_retain, jolt_array_shrink,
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

    #[test]
    fn elements_change_places_inside_the_array() {
        // SAFETY: each block is made by `jolt_array_order` with six
        // numbers, and the order names each of the six once.
        unsafe {
            let array = jolt_array_order(3.0);
            let order = jolt_array_order(3.0);
            assert_eq!(jolt_array_length(array), 6);
            let elements = slice::from_raw_parts_mut(jolt_array_elements(array).cast::<f64>(), 6);
            assert_eq!(elements, [0.0, 1.0, 2.0, 0.0, 0.0, 0.0]);
            elements.copy_from_slice(&[10.0, 20.0, 30.0, 40.0, 50.0, 60.0]);
            let numbers = slice::from_raw_parts_mut(jolt_array_elements(order).cast::<f64>(), 6);
            numbers.copy_from_slice(&[2.0, 0.0, 1.0, 5.0, 4.0, 3.0]);
            jolt_array_reorder(jolt_array_elements(array), 6, 8, order);
            assert_eq!(elements, [30.0, 10.0, 20.0, 60.0, 50.0, 40.0]);
            jolt_array_release(array);
            jolt_array_release(order);
            assert!(jolt_array_order(0.0).is_null());
        }
    }
}
