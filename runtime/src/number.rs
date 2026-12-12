//! What `number` does that the processor does not do in one instruction.

use std::fmt::{self, Write as _};

struct StackBuf {
    data: [u8; 64],
    len: usize,
}

impl StackBuf {
    fn new() -> Self {
        Self {
            data: [0; 64],
            len: 0,
        }
    }

    fn as_str(&self) -> &str {
        // SAFETY: only `&str` slices are written via `fmt::Write`.
        unsafe { std::str::from_utf8_unchecked(&self.data[..self.len]) }
    }
}

impl fmt::Write for StackBuf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        let n = bytes.len().min(self.data.len() - self.len);
        self.data[self.len..self.len + n].copy_from_slice(&bytes[..n]);
        self.len += n;
        Ok(())
    }
}

/// Appends decimal digits of `value` to `buf` without heap allocation.
pub(crate) fn push_u64(buf: &mut Vec<u8>, mut value: u64) {
    let mut digits = [0u8; 20];
    let mut i = digits.len();
    loop {
        i -= 1;
        digits[i] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    buf.extend_from_slice(&digits[i..]);
}

/// Appends decimal digits of `value` to `buf` without heap allocation.
pub(crate) fn push_i64(buf: &mut Vec<u8>, value: i64) {
    if value < 0 {
        buf.push(b'-');
    }
    push_u64(buf, value.unsigned_abs());
}

/// Appends Jolt's canonical text for `value` (`f64`) to `buf` without heap allocation.
pub(crate) fn push_f64(buf: &mut Vec<u8>, value: f64) {
    if value.is_nan() {
        buf.extend_from_slice(b"NaN");
        return;
    }
    if value == 0.0 {
        if value.is_sign_negative() {
            buf.extend_from_slice(b"-0");
        } else {
            buf.push(b'0');
        }
        return;
    }
    if value.is_infinite() {
        if value.is_sign_negative() {
            buf.extend_from_slice(b"-Infinity");
        } else {
            buf.extend_from_slice(b"Infinity");
        }
        return;
    }
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        push_i64(buf, value as i64);
        return;
    }
    let mut sci = StackBuf::new();
    let _ = write!(&mut sci, "{:e}", value.abs());
    push_scientific(buf, value.is_sign_negative(), sci.as_str());
}

/// Appends Jolt's canonical text for `value` (`f32`) to `buf` without heap allocation.
pub(crate) fn push_f32(buf: &mut Vec<u8>, value: f32) {
    if value.is_nan() {
        buf.extend_from_slice(b"NaN");
        return;
    }
    if value == 0.0 {
        if value.is_sign_negative() {
            buf.extend_from_slice(b"-0");
        } else {
            buf.push(b'0');
        }
        return;
    }
    if value.is_infinite() {
        if value.is_sign_negative() {
            buf.extend_from_slice(b"-Infinity");
        } else {
            buf.extend_from_slice(b"Infinity");
        }
        return;
    }
    let mut sci = StackBuf::new();
    let _ = write!(&mut sci, "{:e}", value.abs());
    push_scientific(buf, value.is_sign_negative(), sci.as_str());
}

fn push_scientific(buf: &mut Vec<u8>, negative: bool, scientific: &str) {
    if negative {
        buf.push(b'-');
    }
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("`{:e}` writes an exponent");
    let mut digits = [0u8; 32];
    let mut len = 0usize;
    for &b in mantissa.as_bytes() {
        if b != b'.' {
            digits[len] = b;
            len += 1;
        }
    }
    let digits = &digits[..len];
    let exponent: i32 = exponent.parse().expect("`{:e}` writes a whole exponent");
    let count = len as i32;
    let point = exponent + 1;

    if count <= point && point <= 21 {
        buf.extend_from_slice(digits);
        let zeros = (point - count) as usize;
        buf.resize(buf.len() + zeros, b'0');
    } else if 0 < point && point <= 21 {
        let split = point as usize;
        buf.extend_from_slice(&digits[..split]);
        buf.push(b'.');
        buf.extend_from_slice(&digits[split..]);
    } else if -6 < point && point <= 0 {
        buf.extend_from_slice(b"0.");
        let zeros = (-point) as usize;
        buf.resize(buf.len() + zeros, b'0');
        buf.extend_from_slice(digits);
    } else {
        buf.push(digits[0]);
        if digits.len() > 1 {
            buf.push(b'.');
            buf.extend_from_slice(&digits[1..]);
        }
        buf.push(b'e');
        buf.push(if exponent < 0 { b'-' } else { b'+' });
        push_u64(buf, exponent.unsigned_abs() as u64);
    }
}

/// A number as text, wherever one is written: the fewest digits that read
/// back as the same number, an exponent only for very large and very
/// small values, and the sign of a zero that has one.
pub(crate) fn text(value: f64) -> String {
    let mut buf = Vec::with_capacity(32);
    push_f64(&mut buf, value);
    // SAFETY: `push_f64` writes only ASCII bytes.
    unsafe { String::from_utf8_unchecked(buf) }
}

/// An `f32` as text, by the same rules: the fewest digits that read back
/// as the same `f32`.
pub(crate) fn f32_text(value: f32) -> String {
    let mut buf = Vec::with_capacity(32);
    push_f32(&mut buf, value);
    // SAFETY: `push_f32` writes only ASCII bytes.
    unsafe { String::from_utf8_unchecked(buf) }
}

/// `base ** exponent`. It differs from C's `pow` in two cases: a `NaN`
/// exponent always gives `NaN`, and so does 1 or -1 to an infinite power.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_number_power(base: f64, exponent: f64) -> f64 {
    if exponent.is_nan() || (base.abs() == 1.0 && exponent.is_infinite()) {
        return f64::NAN;
    }
    base.powf(exponent)
}

#[cfg(test)]
mod tests {
    use super::{f32_text, jolt_number_power, text};

    // types #numbers
    #[test]
    fn a_number_has_one_text() {
        let cases = [
            (0.0, "0"),
            (-0.0, "-0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (123.456, "123.456"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e21, "1e+21"),
            (1e20, "100000000000000000000"),
            (123456789012345680000.0, "123456789012345680000"),
            (1.5e300, "1.5e+300"),
            (0.000001, "0.000001"),
            (0.0000001, "1e-7"),
            (1.25e-7, "1.25e-7"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (f64::NAN, "NaN"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
            (100.0, "100"),
            (0.5, "0.5"),
        ];
        for (value, expected) in cases {
            assert_eq!(text(value), expected);
        }
    }

    #[test]
    fn an_f32_is_written_as_itself() {
        let cases = [
            (0.1, "0.1"),
            (0.1 + 0.2, "0.3"),
            (1.0 / 3.0, "0.33333334"),
            (16_777_216.0, "16777216"),
            (9.007_199e15, "9007199000000000"),
            (1e21, "1e+21"),
            (1e-7, "1e-7"),
            (-0.0, "-0"),
            (f32::MAX, "3.4028235e+38"),
            (f32::NAN, "NaN"),
            (f32::NEG_INFINITY, "-Infinity"),
        ];
        for (value, expected) in cases {
            assert_eq!(f32_text(value), expected);
        }
    }

    #[test]
    fn power_follows_javascript() {
        assert_eq!(jolt_number_power(2.0, 10.0), 1024.0);
        assert_eq!(jolt_number_power(2.0, 0.5), 2.0_f64.sqrt());
        assert_eq!(jolt_number_power(f64::NAN, 0.0), 1.0);
        assert!(jolt_number_power(1.0, f64::NAN).is_nan());
        assert!(jolt_number_power(1.0, f64::INFINITY).is_nan());
        assert!(jolt_number_power(-1.0, f64::NEG_INFINITY).is_nan());
    }
}
