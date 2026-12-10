//! A number read from text as JavaScript reads it, and a number written
//! with a fixed count of digits after the point.
// types #numbers

use crate::number;
use crate::string::{self, JoltString, is_space, text};

/// How many bytes at the start of `text` are a number written with
/// digits, as in `12`, `-1.5`, `.5`, `5.` and `1e3`, or `Infinity` with
/// or without a sign. Zero when `text` starts with no number.
fn decimal_start(text: &str) -> usize {
    let bytes = text.as_bytes();
    let digits_from = |from: usize| {
        let rest = bytes.get(from..).unwrap_or_default();
        rest.iter().take_while(|byte| byte.is_ascii_digit()).count()
    };
    let sign = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    if text[sign..].starts_with("Infinity") {
        return sign + "Infinity".len();
    }
    let whole = digits_from(sign);
    let mut end = sign + whole;
    let fraction = match bytes.get(end) {
        Some(b'.') => digits_from(end + 1),
        _ => 0,
    };
    if whole + fraction == 0 {
        return 0;
    }
    if bytes.get(end) == Some(&b'.') {
        end += 1 + fraction;
    }
    if let Some(b'e' | b'E') = bytes.get(end) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits_from(end + 1 + sign);
        if exponent > 0 {
            end += 1 + sign + exponent;
        }
    }
    end
}

/// The whole number that the digits at the start of `text` write in
/// `radix`, and how many bytes they are.
fn whole_number(text: &str, radix: u32) -> (f64, usize) {
    let digits = text.chars().map_while(|digit| digit.to_digit(radix));
    let mut count = 0;
    let mut value = 0.0;
    for digit in digits {
        value = value * f64::from(radix) + f64::from(digit);
        count += 1;
    }
    if radix == 10 {
        // The digits as a whole give the nearest number, which adding
        // them up one by one does not for a long row of them.
        value = text[..count].parse().unwrap_or(value);
    }
    (value, count)
}

/// What `Number(text)` gives.
fn from_text(text: &str) -> f64 {
    let text = text.trim_matches(is_space);
    if text.is_empty() {
        return 0.0;
    }
    let radix = match text.get(..2) {
        Some("0x" | "0X") => Some(16),
        Some("0o" | "0O") => Some(8),
        Some("0b" | "0B") => Some(2),
        _ => None,
    };
    if let Some(radix) = radix {
        let digits = &text[2..];
        return match whole_number(digits, radix) {
            (value, count) if count == digits.len() && count > 0 => value,
            _ => f64::NAN,
        };
    }
    if decimal_start(text) != text.len() {
        return f64::NAN;
    }
    text.parse().unwrap_or(f64::NAN)
}

/// What `parseFloat(text)` gives.
fn parse_float(text: &str) -> f64 {
    let text = text.trim_start_matches(is_space);
    match decimal_start(text) {
        0 => f64::NAN,
        end => text[..end].parse().unwrap_or(f64::NAN),
    }
}

/// What `parseInt(text, radix)` gives. A `radix` of zero stands for none
/// given.
fn parse_int(text: &str, radix: f64) -> f64 {
    let text = text.trim_start_matches(is_space);
    let (is_negative, mut digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    // JavaScript reads the radix as a whole number of 32 bits.
    let radix = if radix.is_finite() {
        (radix.trunc() % 4_294_967_296.0) as i64 as i32
    } else {
        0
    };
    let mut radix = match radix {
        0 => None,
        2..=36 => Some(radix as u32),
        _ => return f64::NAN,
    };
    if let (None | Some(16), Some("0x" | "0X")) = (radix, digits.get(..2)) {
        digits = &digits[2..];
        radix = Some(16);
    }
    match whole_number(digits, radix.unwrap_or(10)) {
        (_, 0) => f64::NAN,
        (value, _) if is_negative => -value,
        (value, _) => value,
    }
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
    if !value.is_finite() || value.abs() >= 1e21 {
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
    if value < 0.0 {
        text.push('-');
    }
    text.extend(kept[..point].iter().map(|&digit| char::from(digit)));
    if digits > 0 {
        text.push('.');
        text.extend(kept[point..].iter().map(|&digit| char::from(digit)));
    }
    text
}

/// The number that `Number` reads from a string: `NaN` when the string is
/// not one number and nothing else.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_number_from_text(start: *const u8, length: usize) -> f64 {
    // SAFETY: the caller promises a live string of that length.
    from_text(unsafe { text(start, length) })
}

/// The number that `parseFloat` reads from the start of a string.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_number_parse_float(start: *const u8, length: usize) -> f64 {
    // SAFETY: the caller promises a live string of that length.
    parse_float(unsafe { text(start, length) })
}

/// The whole number that `parseInt` reads from the start of a string in
/// `radix`, where a radix of zero stands for none given.
///
/// # Safety
///
/// `start` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_number_parse_int(start: *const u8, length: usize, radix: f64) -> f64 {
    // SAFETY: the caller promises a live string of that length.
    parse_int(unsafe { text(start, length) }, radix)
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
    use super::{fixed, from_text, parse_float, parse_int};

    // types #numbers
    #[test]
    fn a_number_is_read_from_a_whole_string() {
        assert_eq!(from_text(" 12.5 "), 12.5);
        assert_eq!(from_text(""), 0.0);
        assert_eq!(from_text("-.5e1"), -5.0);
        assert_eq!(from_text("5."), 5.0);
        assert_eq!(from_text("0x1F"), 31.0);
        assert_eq!(from_text("0b101"), 5.0);
        assert_eq!(from_text("-Infinity"), f64::NEG_INFINITY);
        for wrong in [
            "12px", "1_000", ".", "e5", "-0x10", "infinity", "nan", "0x", "1 2",
        ] {
            assert!(from_text(wrong).is_nan(), "{wrong}");
        }
    }

    // types #numbers
    #[test]
    fn a_number_is_read_from_the_start_of_a_string() {
        assert_eq!(parse_float("  2.75abc"), 2.75);
        assert_eq!(parse_float("1e"), 1.0);
        assert_eq!(parse_float("-.5"), -0.5);
        assert_eq!(parse_float("Infinityx"), f64::INFINITY);
        assert!(parse_float("abc").is_nan());
        assert!(parse_float("").is_nan());
        assert_eq!(parse_int(" 42px", 0.0), 42.0);
        assert_eq!(parse_int("0x1f", 0.0), 31.0);
        assert_eq!(parse_int("-ff", 16.0), -255.0);
        assert_eq!(parse_int("101", 2.0), 5.0);
        assert_eq!(parse_int("12.9", 10.0), 12.0);
        assert_eq!(parse_int("0x1f", 10.0), 0.0);
        assert!(parse_int("z", 10.0).is_nan());
        assert!(parse_int("10", 1.0).is_nan());
        assert!(parse_int("", 0.0).is_nan());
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
        assert_eq!(fixed(-0.0, 2), "0.00");
        assert_eq!(fixed(-0.001, 2), "-0.00");
        assert_eq!(fixed(1234.5678, 1), "1234.6");
        assert_eq!(fixed(1e21, 2), "1e+21");
        assert_eq!(fixed(f64::NAN, 2), "NaN");
        assert_eq!(fixed(5e-324, 3), "0.000");
        assert_eq!(fixed(0.1, 20), "0.10000000000000000555");
    }
}
