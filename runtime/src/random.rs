//! `std/random`: numbers that differ from one call to the next, and from
//! one run of a program to the next.
// types #numbers

use std::cell::Cell;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

thread_local! {
    /// What the next number is worked out from. Zero before the first is
    /// asked for.
    static STATE: Cell<[u64; 2]> = const { Cell::new([0, 0]) };
}

/// A state that differs each time a program runs.
fn seed() -> [u64; 2] {
    let fresh = || RandomState::new().build_hasher().finish();
    // The steps below never leave a state of all zeros.
    [fresh() | 1, fresh()]
}

/// `random()`: a number from 0 up to 1, and never 1.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_random_next() -> f64 {
    STATE.with(|state| {
        let [mut first, second] = match state.get() {
            [0, 0] => seed(),
            kept => kept,
        };
        // The xorshift128+ steps.
        first ^= first << 23;
        first ^= first >> 17;
        first ^= second ^ (second >> 26);
        state.set([second, first]);
        // The top 53 bits fill what a number holds after the point.
        ((first.wrapping_add(second)) >> 11) as f64 / (1_u64 << 53) as f64
    })
}

#[cfg(test)]
mod tests {
    use super::jolt_random_next;

    // types #numbers
    #[test]
    fn a_random_number_stays_below_one_and_changes() {
        let numbers: Vec<f64> = (0..1000).map(|_| jolt_random_next()).collect();
        assert!(numbers.iter().all(|number| (0.0..1.0).contains(number)));
        assert!(numbers.windows(2).any(|pair| pair[0] != pair[1]));
    }
}
