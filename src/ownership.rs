//! Whether every object is used only where it still has its owner, and
//! which names borrow the object they are declared with.

mod bits;
mod borrows;
mod calls;
mod cleanup;
mod interfaces;
mod modes;
mod moves;

use std::collections::HashSet;

use crate::diagnostic::Diagnostic;
use crate::flow::Flows;
use crate::names::{Names, VariableId};
use crate::syntax::{ExprId, FunctionId, Tree};
use crate::types::Types;

use modes::Modes;

/// What the ownership rules say about one file.
#[derive(Debug, Default)]
pub struct Ownership {
    /// Every use of an object that the rules forbid.
    pub diagnostics: Vec<Diagnostic>,
    borrowing: HashSet<VariableId>,
    /// The expressions that name a variable and hand its object with a
    /// cleanup on for good.
    // objects #classes
    handed_on: HashSet<ExprId>,
    /// The parameters that their functions keep.
    kept: HashSet<(FunctionId, usize)>,
}

impl Ownership {
    /// Whether `name` is a second name that borrows the object it is
    /// declared with, where that object is kept.
    // ownership #1
    pub fn borrows(&self, name: VariableId) -> bool {
        self.borrowing.contains(&name)
    }

    /// Whether `expr` names a variable whose object, which has a
    /// cleanup, moves on for good there: the variable is done with it and
    /// does not clean it up.
    // objects #classes
    pub fn hands_on(&self, expr: ExprId) -> bool {
        self.handed_on.contains(&expr)
    }

    /// Whether `function` keeps what it is passed for its parameter
    /// number `param`.
    pub fn keeps(&self, function: FunctionId, param: usize) -> bool {
        self.kept.contains(&(function, param))
    }
}

/// Checks a file that has passed the type checker against the ownership
/// rules.
pub fn check(tree: &Tree, names: &Names, types: &Types, flows: &Flows) -> Ownership {
    let modes = Modes::of(tree, types, flows);
    let mut diagnostics = modes.kept_though_lent(tree, names);
    diagnostics.extend(modes.kept_by_passed(names));
    diagnostics.extend(modes.kept_closures_not_built(names));
    // objects #classes
    diagnostics.extend(cleanup::given_away_by_cleanup(tree, names, &modes));
    // objects #interfaces-with-methods
    diagnostics.extend(interfaces::does_more_than_asked(tree, names, &modes));
    let borrowing = modes.borrowing();
    let mut in_copies = Vec::new();
    let mut handed_on = HashSet::new();
    let mut kept = HashSet::new();
    for (function, _) in &flows.functions {
        let params = tree.function(*function).params.len() + 1;
        let params = params + names.captures(*function).len();
        kept.extend(
            (0..params)
                .filter(|&param| modes.kept(*function, param).is_some())
                .map(|param| (*function, param)),
        );
    }
    for (function, flow) in &flows.functions {
        let of = (*function, flow);
        let found = if tree.is_copy(*function) {
            &mut in_copies
        } else {
            &mut diagnostics
        };
        // objects #classes
        let moved = cleanup::moved_with_cleanup(tree, names, &modes, &borrowing, of);
        found.extend(moved.diagnostics);
        handed_on.extend(moved.handed_on);
        found.extend(moves::wrong_moves(tree, names, &modes, (*function, flow)));
        found.extend(calls::passed_twice(tree, names, &modes, (*function, flow)));
        found.extend(borrows::protected(tree, names, &modes, flow));
    }
    // objects #interfaces-with-methods
    // What is wrong in a function is wrong in each copy of it, and is
    // reported for the function as it is written.
    for diagnostic in in_copies {
        if !diagnostics
            .iter()
            .any(|known| known.is_at_place_of(&diagnostic))
        {
            diagnostics.push(diagnostic);
        }
    }
    diagnostics.sort_by_key(|diagnostic| diagnostic.primary.span.start);
    Ownership {
        diagnostics,
        borrowing,
        handed_on,
        kept,
    }
}
