//! The hash of a value: the number a `Map` and a `Set` find a key by.
//! Two values that `===` holds equal have one hash. The function is the
//! same in every run, and no key is kept for it.

/// Spreads the bits of `bits`, so that numbers close to each other land
/// far apart.
const fn mixed(mut bits: u64) -> u64 {
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    bits ^ (bits >> 31)
}

/// The hash of a whole number, a `boolean` or any value kept as one.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_hash_integer(value: u64) -> u64 {
    mixed(value)
}

/// The hash of a `number`. `0` and `-0` are equal, so they have one,
/// and every `NaN` is the one key `NaN`.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_hash_number(value: f64) -> u64 {
    let value = if value == 0.0 {
        0.0
    } else if value.is_nan() {
        f64::NAN
    } else {
        value
    };
    mixed(value.to_bits())
}

/// The hash of the `length` bytes of a string that start at `start`.
///
/// # Safety
///
/// `start` must point to `length` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_hash_string(start: *const u8, length: usize) -> u64 {
    let bytes = if length == 0 {
        &[][..]
    } else {
        // SAFETY: the caller promises `length` readable bytes at `start`.
        unsafe { std::slice::from_raw_parts(start, length) }
    };
    let mut hash = length as u64;
    let mut words = bytes.chunks_exact(8);
    for word in &mut words {
        let word = u64::from_le_bytes(word.try_into().expect("a chunk of eight bytes"));
        hash = mixed(hash ^ word);
    }
    let mut last = 0;
    for (index, &byte) in words.remainder().iter().enumerate() {
        last |= u64::from(byte) << (8 * index);
    }
    mixed(hash ^ last)
}

/// The hash of two values in order, from the hash of each: the fields of
/// an object, one after the other.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_hash_both(first: u64, second: u64) -> u64 {
    mixed(first.rotate_left(23) ^ second ^ 0x9e37_79b9_7f4a_7c15)
}

#[cfg(test)]
mod tests {
    use super::{jolt_hash_both, jolt_hash_number, jolt_hash_string};

    fn of(text: &str) -> u64 {
        // SAFETY: the pointer and the length are those of `text`.
        unsafe { jolt_hash_string(text.as_ptr(), text.len()) }
    }

    #[test]
    fn zero_and_minus_zero_have_one_hash() {
        assert_eq!(jolt_hash_number(0.0), jolt_hash_number(-0.0));
        assert_ne!(jolt_hash_number(0.0), jolt_hash_number(1.0));
    }

    #[test]
    fn every_nan_has_one_hash() {
        let other = f64::from_bits(f64::NAN.to_bits() | 1);
        assert!(other.is_nan());
        assert_eq!(jolt_hash_number(f64::NAN), jolt_hash_number(other));
    }

    #[test]
    fn a_string_is_hashed_by_all_its_bytes() {
        assert_eq!(of("a longer key"), of("a longer key"));
        assert_ne!(of("a longer key"), of("a longer kez"));
        assert_ne!(of("ab"), of("ba"));
        assert_ne!(of(""), of("\0"));
    }

    #[test]
    fn the_order_of_two_values_counts() {
        assert_ne!(jolt_hash_both(1, 2), jolt_hash_both(2, 1));
    }
}
