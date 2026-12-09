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
    /// For each type, whether a variable declared with no type has it.
    for_variable: Vec<bool>,
}

impl Decisions {
    pub fn open(&mut self) -> Undecided {
        self.states.push(State::Open { integer: false });
        self.for_variable.push(false);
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
        self.for_variable[second.0 as usize] |= self.for_variable[first.0 as usize];
        self.decide(first, Type::Undecided(second));
    }

    /// The last of the undecided types `undecided` was joined to: the one
    /// that was decided for all of them, or is still open.
    fn last(&self, mut undecided: Undecided) -> Undecided {
        while let State::Decided(Type::Undecided(next)) = self.states[undecided.0 as usize] {
            undecided = next;
        }
        undecided
    }

    /// Records that a variable declared with no type has this open type.
    pub fn mark_for_variable(&mut self, open: Undecided) {
        self.for_variable[open.0 as usize] = true;
    }

    /// Whether `ty` was left for the code to decide and is the type of a
    /// variable declared with no type, whatever it is decided as since.
    pub fn is_for_variable(&self, ty: Type) -> bool {
        match ty {
            Type::Undecided(undecided) => self.for_variable[self.last(undecided).0 as usize],
            _ => false,
        }
    }

    pub fn need_integer(&mut self, open: Undecided) {
        self.states[open.0 as usize] = State::Open { integer: true };
    }

    pub fn needs_integer(&self, open: Undecided) -> bool {
        matches!(self.states[open.0 as usize], State::Open { integer: true })
    }

    /// What `open` becomes when nothing decides it: an `isize` where an
    /// integer is needed, and a `number` otherwise.
    // types #numbers
    pub fn unforced(&self, open: Undecided) -> Type {
        unforced(self.needs_integer(open))
    }

    /// Decides every type from `first` on that nothing has decided.
    pub fn settle(&mut self, first: usize) {
        for state in &mut self.states[first..] {
            if let State::Open { integer } = *state {
                *state = State::Decided(unforced(integer));
            }
        }
    }
}

fn unforced(integer: bool) -> Type {
    if integer {
        Type::Integer(Integer::Isize)
    } else {
        Type::Number
    }
}
