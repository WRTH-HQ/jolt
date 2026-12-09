//! A set of small numbers.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Bits(pub Vec<u64>);

impl Bits {
    pub(super) fn new(length: usize) -> Self {
        Self(vec![0; length.div_ceil(64)])
    }

    pub(super) fn has(&self, index: usize) -> bool {
        self.0[index / 64] & (1 << (index % 64)) != 0
    }

    pub(super) fn set(&mut self, index: usize, to: bool) {
        let bit = 1 << (index % 64);
        if to {
            self.0[index / 64] |= bit;
        } else {
            self.0[index / 64] &= !bit;
        }
    }
}

impl Bits {
    /// The numbers in the set, lowest first.
    pub(super) fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        let words = self.0.iter().enumerate();
        words.flat_map(|(word, &bits)| {
            (0..64)
                .filter(move |bit| bits & (1 << bit) != 0)
                .map(move |bit| word * 64 + bit)
        })
    }

    /// The lowest number of the set that is in `range`.
    pub(super) fn first_in(&self, range: Range<usize>) -> Option<usize> {
        let mut from = range.start;
        while from < range.end {
            let rest = self.0[from / 64] >> (from % 64);
            if rest != 0 {
                let found = from + rest.trailing_zeros() as usize;
                return (found < range.end).then_some(found);
            }
            from = (from / 64 + 1) * 64;
        }
        None
    }

    /// Takes every number in `range` out of the set.
    pub(super) fn clear(&mut self, range: Range<usize>) {
        let mut from = range.start;
        while from < range.end {
            let to = range.end.min((from / 64 + 1) * 64);
            let width = to - from;
            let ones = if width == 64 {
                u64::MAX
            } else {
                (1 << width) - 1
            };
            self.0[from / 64] &= !(ones << (from % 64));
            from = to;
        }
    }

    /// Adds every number of `other`. Returns whether that changed the set.
    pub(super) fn add_all(&mut self, other: &Bits) -> bool {
        let mut changed = false;
        for (known, &new) in self.0.iter_mut().zip(&other.0) {
            changed |= *known | new != *known;
            *known |= new;
        }
        changed
    }
}
