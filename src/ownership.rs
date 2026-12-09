//! Whether every object is used only where it still has its owner, and
//! which names borrow the object they are declared with.

mod bits;
mod borrows;
mod calls;
mod modes;
mod moves;

use std::collections::HashSet;

use crate::diagnostic::Diagnostic;
use crate::flow::Flows;
use crate::names::{Names, VariableId};
use crate::syntax::Tree;
use crate::types::Types;

use modes::Modes;

/// What the ownership rules say about one file.
#[derive(Debug, Default)]
pub struct Ownership {
    /// Every use of an object that the rules forbid.
    pub diagnostics: Vec<Diagnostic>,
    borrowing: HashSet<VariableId>,
}

impl Ownership {
    /// Whether `name` is a second name that borrows the object it is
    /// declared with, where that object is kept.
    // ownership #1
    pub fn borrows(&self, name: VariableId) -> bool {
        self.borrowing.contains(&name)
    }
}

/// Checks a file that has passed the type checker against the ownership
/// rules.
pub fn check(tree: &Tree, names: &Names, types: &Types, flows: &Flows) -> Ownership {
    let modes = Modes::of(tree, types, flows);
    let mut diagnostics = modes.kept_though_lent(tree, names);
    diagnostics.extend(modes.kept_by_passed(names));
    diagnostics.extend(modes.kept_closures_not_built(names));
    for (function, flow) in &flows.functions {
        diagnostics.extend(moves::wrong_moves(tree, names, &modes, (*function, flow)));
        diagnostics.extend(calls::passed_twice(tree, names, &modes, flow));
        diagnostics.extend(borrows::protected(tree, names, &modes, flow));
    }
    diagnostics.sort_by_key(|diagnostic| diagnostic.primary.span.start);
    Ownership {
        diagnostics,
        borrowing: modes.borrowing(),
    }
}
