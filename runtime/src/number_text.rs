//! A number read from a string that is that number and nothing else, and
//! a number written with a fixed count of digits after the point.
// types #numbers

use crate::number;
use crate::string::{self, JoltString, text};

/// Whether all of `text` is a number written with digits: an optional
/// sign, digits, then optionally a point with digits after it, then
/// optionally an exponent.
fn is_decimal(text: &str) -> bool {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (mantissa, exponent) = match unsigned.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (unsigned, None),
    };
    let all_digits =
        |digits: &str| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    let mantissa_fits = match mantissa.split_once('.') {
        Some((whole, fraction)) => all_digits(whole) && all_digits(fraction),
        None => all_digits(mantissa),
    };
    let exponent_fits = exponent
        .is_none_or(|exponent| all_digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent)));
    mantissa_fits && exponent_fits
}

/// The number that all of `text` writes, when it writes one that a
/// `number` can hold.
fn parsed(text: &str) -> Option<f64> {
    let number: f64 = text.parse().ok().filter(|_| is_decimal(text))?;
    number.is_finite().then_some(number)
}

/// The `f32` that all of `text` writes, when it writes one that an `f32`
/// can hold.
fn parsed_f32(text: &str) -> Option<f32> {
    let number: f32 = text.parse().ok().filter(|_| is_decimal(text))?;
    number.is_finite().then_some(number)
}

/// The whole number that all of `text` writes in `base`: an optional
/// sign and digits. `None` where it writes none, or one outside `fits`.
fn parsed_whole(text: &str, base: u32, fits: (i128, i128)) -> Option<i128> {
    let (is_negative, digits) = match text.as_bytes().first()? {
        b'-' => (true, &text[1..]),
        b'+' => (false, &text[1..]),
        _ => (false, text),
    };
    if digits.is_empty() {
        return None;
    }
    let mut number: i128 = 0;
    for digit in digits.chars() {
        let digit = i128::from(digit.to_digit(base)?);
        number = number.checked_mul(i128::from(base))?.checked_add(digit)?;
    }
    let number = if is_negative { -number } else { number };
    (fits.0..=fits.1).contains(&number).then_some(number)
}

/// How many digits the number has after the point when it is written
/// out in full.
fn digits_after_point(value: f64) -> usize {
    let exponent = ((value.to_bits() >> 52) & 0x7ff) as usize;
    // The lowest bit of a number stands for two to the power of its
    // exponent less 1075, and each halving adds one digit.
    1075_usize.saturating_sub(exponent.max(1))
}

/// What `value.toFixed(digits)` gives, for `digits` from 0 to 100.
fn fixed(value: f64, digits: usize) -> String {
    if !value.is_finite() {
        return number::text(value);
    }
    let exact = digits_after_point(value).max(digits + 1);
    let written = format!("{:.exact$}", value.abs());
    let (whole, fraction) = written.split_once('.').unwrap_or((&written, ""));
    let mut kept: Vec<u8> = [whole.as_bytes(), &fraction.as_bytes()[..digits]].concat();
    // A number halfway between two results goes to the one further from
    // zero, as in JavaScript.
    if fraction.as_bytes()[digits] >= b'5' {
        let mut at = kept.len();
        loop {
            if at == 0 {
                kept.insert(0, b'1');
                break;
            }
            at -= 1;
            if kept[at] == b'9' {
                kept[at] = b'0';
            } else {
                kept[at] += 1;
                break;
            }
        }
    }
    let point = kept.len() - digits;
    let mut text = String::new();
    if value.is_sign_negative() {
        text.push('-');
    }
    text.extend(kept[..point].iter().map(|&digit| char::from(digit)));
    if digits > 0 {
        text.push('.');
        text.extend(kept[point..].iter().map(|&digit| char::from(digit)));
    }
    text
}

/// Writes the number that all of a string writes to `result` and returns
/// 1, or returns 0 where the string is no number.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes, and `result` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_number_parse(
    start: *const u8,
    length: usize,
    result: *mut f64,
) -> u8 {
    // SAFETY: the caller promises a live string of that length.
    let Some(number) = parsed(unsafe { text(start, length) }) else {
        return 0;
    };
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(number) };
    1
}

/// As [`jolt_number_parse`], for an `f32`.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes, and `result` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_f32_parse(start: *const u8, length: usize, result: *mut f32) -> u8 {
    // SAFETY: the caller promises a live string of that length.
    let Some(number) = parsed_f32(unsafe { text(start, length) }) else {
        return 0;
    };
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(number) };
    1
}

/// Writes the whole number that all of a string writes in `base` to
/// `result` and returns 1, or returns 0 where the string is no whole
/// number of the type: one of `bits` bits, with a sign when `is_signed` is
/// not 0. Returns 2, and reads nothing, for a `base` that is no whole
/// number from 2 to 36.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes, and `result` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_integer_parse(
    start: *const u8,
    length: usize,
    base: f64,
    bits: u32,
    is_signed: u8,
    result: *mut i64,
) -> u8 {
    if !(2.0..=36.0).contains(&base) || base.fract() != 0.0 {
        return 2;
    }
    let fits = if is_signed == 0 {
        (0, (1_i128 << bits) - 1)
    } else {
        (-(1_i128 << (bits - 1)), (1_i128 << (bits - 1)) - 1)
    };
    // SAFETY: the caller promises a live string of that length.
    let text = unsafe { text(start, length) };
    let Some(number) = parsed_whole(text, base as u32, fits) else {
        return 0;
    };
    // SAFETY: the caller promises `result` is writable. An unsigned
    // number of 64 bits is written as its bits.
    unsafe { result.write(number as i64) };
    1
}

/// Writes `value` with `digits` digits after the point to `result`.
/// `digits` is from 0 to 100.
///
/// # Safety
///
/// `result` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_number_fixed(value: f64, digits: f64, result: *mut JoltString) {
    let written = fixed(value, digits as usize);
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(string::new(written.as_bytes())) };
}

/// Whether `value` is a whole number.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_number_is_integer(value: f64) -> u8 {
    u8::from(value.is_finite() && value.trunc() == value)
}

#[cfg(test)]
mod tests {
    use super::{fixed, parsed, parsed_f32, parsed_whole};

    // types #numbers
    #[test]
    fn a_number_is_read_from_a_whole_string() {
        assert_eq!(parsed("12.5"), Some(12.5));
        assert_eq!(parsed("-0.5"), Some(-0.5));
        assert_eq!(parsed("+7"), Some(7.0));
        assert_eq!(parsed("1e3"), Some(1000.0));
        assert_eq!(parsed("2.5E-1"), Some(0.25));
        assert_eq!(parsed_f32("0.1"), Some(0.1_f32));
        let wrong = [
            "", " 12", "12 ", "12px", "1_000", ".", ".5", "5.", "e5", "1e", "0x10", "Infinity",
            "inf", "NaN", "nan", "1e999", "--1", "1 2",
        ];
        for text in wrong {
            assert_eq!(parsed(text), None, "{text}");
        }
    }

    // types #numbers
    #[test]
    fn a_whole_number_is_read_in_a_base_and_has_to_fit() {
        let byte = (0, 255);
        let signed_byte = (-128, 127);
        assert_eq!(parsed_whole("255", 10, byte), Some(255));
        assert_eq!(parsed_whole("ff", 16, byte), Some(255));
        assert_eq!(parsed_whole("FF", 16, byte), Some(255));
        assert_eq!(parsed_whole("-128", 10, signed_byte), Some(-128));
        assert_eq!(parsed_whole("+7", 10, signed_byte), Some(7));
        assert_eq!(parsed_whole("101", 2, byte), Some(5));
        assert_eq!(parsed_whole("-0", 10, byte), Some(0));
        for text in [
            "256", "-1", "", "+", "-", "12.0", "1e2", "42px", " 4", "0x1f", "2",
        ] {
            let base = if text == "2" { 2 } else { 10 };
            assert_eq!(parsed_whole(text, base, byte), None, "{text}");
        }
        let widest = (i128::from(i64::MIN), i128::from(i64::MAX));
        assert_eq!(parsed_whole("9223372036854775808", 10, widest), None);
        assert_eq!(
            parsed_whole("999999999999999999999999999999999999999999", 10, widest),
            None
        );
    }

    // types #numbers
    #[test]
    fn a_number_is_written_with_a_fixed_count_of_digits() {
        assert_eq!(fixed(1.005, 2), "1.00");
        assert_eq!(fixed(2.5, 0), "3");
        assert_eq!(fixed(-2.5, 0), "-3");
        assert_eq!(fixed(0.5, 0), "1");
        assert_eq!(fixed(1.45, 1), "1.4");
        assert_eq!(fixed(8.345, 2), "8.35");
        assert_eq!(fixed(9.995, 2), "9.99");
        assert_eq!(fixed(99.999, 2), "100.00");
        assert_eq!(fixed(0.0, 2), "0.00");
        assert_eq!(fixed(-0.0, 2), "-0.00");
        assert_eq!(fixed(-0.001, 2), "-0.00");
        assert_eq!(fixed(1234.5678, 1), "1234.6");
        assert_eq!(fixed(1e21, 2), "1000000000000000000000.00");
        assert_eq!(fixed(-1.5e22, 0), "-15000000000000000000000");
        assert_eq!(fixed(f64::MAX, 1).len(), 311);
        assert_eq!(fixed(f64::NEG_INFINITY, 2), "-Infinity");
        assert_eq!(fixed(f64::NAN, 2), "NaN");
        assert_eq!(fixed(5e-324, 3), "0.000");
        assert_eq!(fixed(0.1, 20), "0.10000000000000000555");
    }
}
