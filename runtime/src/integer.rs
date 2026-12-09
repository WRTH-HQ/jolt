//! What the integer types do that the processor does not do in one
//! instruction.

/// `base ** exponent` for an integer type of `bits` bits. `signed` is 1 for
/// a signed type, and both numbers are then read as `i64`; for 0 they are
/// read as `u64`. Returns 1 with the power in `result`, or 0 when the type
/// cannot hold it. A power below zero is no whole number, so it is not held
/// either.
///
/// # Safety
///
/// `result` must point to a writable `i64`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_integer_power(
    base: i64,
    exponent: i64,
    bits: u32,
    signed: u8,
    result: *mut i64,
) -> u8 {
    let power = if signed == 1 {
        power(base.into(), exponent.into(), bits, true)
    } else {
        let (base, exponent) = (base as u64, exponent as u64);
        power(base.into(), exponent.into(), bits, false)
    };
    let Some(power) = power else {
        return 0;
    };
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(power as i64) };
    1
}

fn power(base: i128, exponent: i128, bits: u32, signed: bool) -> Option<i128> {
    let (min, max) = if signed {
        (-(1 << (bits - 1)), (1 << (bits - 1)) - 1)
    } else {
        (0, (1 << bits) - 1)
    };
    if exponent < 0 {
        return None;
    }
    let mut power: i128 = 1;
    for _ in 0..exponent {
        // Past this point the power stays what it is.
        if power == 0 || base == 1 {
            break;
        }
        if base == -1 {
            return Some(if exponent % 2 == 0 { 1 } else { -1 });
        }
        power = power.checked_mul(base)?;
        if !(min..=max).contains(&power) {
            return None;
        }
    }
    Some(power)
}

#[cfg(test)]
mod tests {
    use super::power;

    // types #numbers
    #[test]
    fn power_stays_inside_the_type() {
        assert_eq!(power(2, 10, 32, true), Some(1024));
        assert_eq!(power(2, 7, 8, false), Some(128));
        assert_eq!(power(2, 7, 8, true), None);
        assert_eq!(power(-2, 7, 8, true), Some(-128));
        assert_eq!(power(2, 63, 64, false), Some(1 << 63));
        assert_eq!(power(2, 64, 64, false), None);
        assert_eq!(power(7, 0, 8, true), Some(1));
        assert_eq!(power(0, 0, 8, true), Some(1));
        assert_eq!(power(0, 1 << 40, 8, true), Some(0));
        assert_eq!(power(1, 1 << 40, 8, true), Some(1));
        assert_eq!(power(-1, (1 << 40) + 1, 8, true), Some(-1));
        assert_eq!(power(2, -1, 32, true), None);
    }
}
