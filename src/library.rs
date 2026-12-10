//! The numbers the language has under names of its own: `NaN`,
//! `Infinity`, and the ones `Math` and `Number` hold.
// types #numbers

use std::f64::consts;

/// The number that the name `name` stands for on its own.
pub fn value(name: &str) -> Option<f64> {
    match name {
        "NaN" => Some(f64::NAN),
        "Infinity" => Some(f64::INFINITY),
        _ => None,
    }
}

/// The number that `object.member` stands for, where `object` is `Math`
/// or `Number`.
pub fn member(object: &str, member: &str) -> Option<f64> {
    let number = match (object, member) {
        ("Math", "E") => consts::E,
        ("Math", "LN10") => consts::LN_10,
        ("Math", "LN2") => consts::LN_2,
        ("Math", "LOG10E") => consts::LOG10_E,
        ("Math", "LOG2E") => consts::LOG2_E,
        ("Math", "PI") => consts::PI,
        ("Math", "SQRT1_2") => consts::FRAC_1_SQRT_2,
        ("Math", "SQRT2") => consts::SQRT_2,
        ("Number", "EPSILON") => f64::EPSILON,
        ("Number", "MAX_SAFE_INTEGER") => 9_007_199_254_740_991.0,
        ("Number", "MIN_SAFE_INTEGER") => -9_007_199_254_740_991.0,
        ("Number", "MAX_VALUE") => f64::MAX,
        ("Number", "MIN_VALUE") => 5e-324,
        ("Number", "POSITIVE_INFINITY") => f64::INFINITY,
        ("Number", "NEGATIVE_INFINITY") => f64::NEG_INFINITY,
        ("Number", "NaN") => f64::NAN,
        _ => return None,
    };
    Some(number)
}
