//! What `Math` does that the processor does not do in one instruction.
// types #numbers

/// `Math.round`: the nearest whole number, and the one above for a number
/// halfway between two.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_math_round(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let below = value.floor();
    let rounded = if value - below >= 0.5 {
        below + 1.0
    } else {
        below
    };
    // A number below zero that rounds to zero keeps its sign.
    if rounded == 0.0 {
        0.0_f64.copysign(value)
    } else {
        rounded
    }
}

/// `Math.sign`: 1 or -1 for the sign of a number, and the number itself
/// when it is zero or no number.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_math_sign(value: f64) -> f64 {
    if value == 0.0 || value.is_nan() {
        value
    } else {
        value.signum()
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_math_cbrt(value: f64) -> f64 {
    value.cbrt()
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_math_tan(value: f64) -> f64 {
    value.tan()
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_math_asin(value: f64) -> f64 {
    value.asin()
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_math_acos(value: f64) -> f64 {
    value.acos()
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_math_atan(value: f64) -> f64 {
    value.atan()
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_math_atan2(y: f64, x: f64) -> f64 {
    y.atan2(x)
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_math_hypot(x: f64, y: f64) -> f64 {
    x.hypot(y)
}

#[cfg(test)]
mod tests {
    use super::{jolt_math_round, jolt_math_sign};

    // types #numbers
    #[test]
    fn round_goes_up_from_halfway() {
        assert_eq!(jolt_math_round(2.5), 3.0);
        assert_eq!(jolt_math_round(-2.5), -2.0);
        assert_eq!(jolt_math_round(2.4), 2.0);
        assert_eq!(jolt_math_round(0.499_999_999_999_999_94), 0.0);
        assert!(jolt_math_round(-0.5).is_sign_negative());
        assert!(jolt_math_round(-0.2).is_sign_negative());
        assert_eq!(
            jolt_math_round(9_007_199_254_740_993.0),
            9_007_199_254_740_992.0
        );
        assert!(jolt_math_round(f64::NAN).is_nan());
    }

    // types #numbers
    #[test]
    fn sign_keeps_zero_and_nan() {
        assert_eq!(jolt_math_sign(-3.5), -1.0);
        assert_eq!(jolt_math_sign(2.0), 1.0);
        assert!(jolt_math_sign(-0.0).is_sign_negative());
        assert_eq!(jolt_math_sign(0.0), 0.0);
        assert!(jolt_math_sign(f64::NAN).is_nan());
    }
}
