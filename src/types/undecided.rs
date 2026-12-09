//! The types of whole-number literals, which the code around them decides.
//!
//! `let i = 0` does not say whether `i` is a `number` or an integer. The
//! literal gets an [`Undecided`], the variable shares it, and the first use
//! that needs one type decides it for all of them.

use super::ty::{Integer, Type};

/// A type that is still to be decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Undecided(u32);

#[derive(Debug, Clone, Copy)]
enum State {
    /// `integer` is whether the type has to be an integer.
    Open { integer: bool },
    /// Decided, possibly as another undecided type that it now shares.
    Decided(Type),
}

#[derive(Debug, Default)]
pub(super) struct Decisions {
    states: Vec<State>,
}

impl Decisions {
    pub fn open(&mut self) -> Undecided {
        self.states.push(State::Open { integer: false });
        Undecided(self.states.len() as u32 - 1)
    }

    /// How many undecided types have been made.
    pub fn count(&self) -> usize {
        self.states.len()
    }

    /// The type as far as it is decided. An [`Type::Undecided`] that comes
    /// back is still open.
    pub fn resolve(&self, mut ty: Type) -> Type {
        while let Type::Undecided(undecided) = ty {
            match self.states[undecided.0 as usize] {
                State::Open { .. } => break,
                State::Decided(decided) => ty = decided,
            }
        }
        ty
    }

    /// Decides an open type. `ty` is already resolved.
    pub fn decide(&mut self, open: Undecided, ty: Type) {
        self.states[open.0 as usize] = State::Decided(ty);
    }

    /// Makes two open types one, so that deciding either decides both.
    pub fn join(&mut self, first: Undecided, second: Undecided) {
        if first == second {
            return;
        }
        if self.needs_integer(first) {
            self.need_integer(second);
        }
        self.decide(first, Type::Undecided(second));
    }

    pub fn need_integer(&mut self, open: Undecided) {
        self.states[open.0 as usize] = State::Open { integer: true };
    }

    pub fn needs_integer(&self, open: Undecided) -> bool {
        matches!(self.states[open.0 as usize], State::Open { integer: true })
    }

    /// Decides every type from `first` on that nothing has decided: an
    /// `isize` where an integer is needed, and a `number` otherwise.
    // types #numbers
    pub fn settle(&mut self, first: usize) {
        for state in &mut self.states[first..] {
            if let State::Open { integer } = *state {
                let ty = if integer {
                    Type::Integer(Integer::Isize)
                } else {
                    Type::Number
                };
                *state = State::Decided(ty);
            }
        }
    }
}
