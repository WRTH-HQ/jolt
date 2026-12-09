//! What `number` does that the processor does not do in one instruction.

/// A number as text, by the rules of JavaScript's `Number.prototype.toString`:
/// the fewest digits that read back as the same number, and an exponent only
/// for very large and very small values.
pub(crate) fn text(value: f64) -> String {
    written(value, format!("{:e}", value.abs()))
}

/// An `f32` as text, by the same rules: the fewest digits that read back
/// as the same `f32`.
pub(crate) fn f32_text(value: f32) -> String {
    written(value.into(), format!("{:e}", value.abs()))
}

/// A number as `console.log` writes it, which is the one place that shows
/// the sign of a zero.
pub(crate) fn printed(value: f64) -> String {
    if value == 0.0 && value.is_sign_negative() {
        "-0".to_owned()
    } else {
        text(value)
    }
}

/// An `f32` as `console.log` writes it.
pub(crate) fn f32_printed(value: f32) -> String {
    if value == 0.0 && value.is_sign_negative() {
        "-0".to_owned()
    } else {
        f32_text(value)
    }
}

/// The text of `value`. `scientific` is its size written by `{:e}`.
fn written(value: f64, scientific: String) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let sign = if value < 0.0 { "-" } else { "" };
    if value.is_infinite() {
        return format!("{sign}Infinity");
    }

    // `{:e}` gives the shortest digits that read back as the value:
    // `1.2345e2`.
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("`{:e}` writes an exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let exponent: i32 = exponent.parse().expect("`{:e}` writes a whole exponent");
    let count = digits.len() as i32;
    // The digits are read as `0.d1d2...` times ten to the power `point`.
    let point = exponent + 1;

    let body = if count <= point && point <= 21 {
        format!("{digits}{}", "0".repeat((point - count) as usize))
    } else if 0 < point && point <= 21 {
        let (whole, fraction) = digits.split_at(point as usize);
        format!("{whole}.{fraction}")
    } else if -6 < point && point <= 0 {
        format!("0.{}{digits}", "0".repeat(-point as usize))
    } else {
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        let (first, rest) = digits.split_at(1);
        let fraction = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        format!("{first}{fraction}e{exponent_sign}{}", exponent.abs())
    };
    format!("{sign}{body}")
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
    fn text_follows_javascript() {
        let cases = [
            (0.0, "0"),
            (-0.0, "0"),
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

    // types #numbers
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
            (-0.0, "0"),
            (f32::MAX, "3.4028235e+38"),
            (f32::NAN, "NaN"),
            (f32::NEG_INFINITY, "-Infinity"),
        ];
        for (value, expected) in cases {
            assert_eq!(f32_text(value), expected);
        }
    }

    // types #numbers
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
