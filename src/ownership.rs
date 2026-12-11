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
use crate::flow::{Flows, Step};
use crate::names::{Names, VariableId};
use crate::syntax::{ExprId, FunctionId, Tree};
use crate::types::Types;

use modes::Modes;

/// The second names, among `borrowing`, that are declared with what a
/// call lends where that may be `null`, or with another such name.
// ownership #3
fn lent_or_null(
    types: &Types,
    flows: &Flows,
    borrowing: &HashSet<VariableId>,
) -> HashSet<VariableId> {
    let may_be_null =
        |name: &VariableId| matches!(types.variable(*name), crate::types::Type::Optional(_));
    let mut found = HashSet::new();
    for (_, flow) in &flows.functions {
        for step in flow.blocks.iter().flat_map(|block| &block.steps) {
            let Step::NamedResult { name, call, .. } = step else {
                continue;
            };
            let lends = flow.calls[*call]
                .function
                .is_some_and(|function| types.lends_or_null(function));
            if lends && borrowing.contains(name) && may_be_null(name) {
                found.insert(*name);
            }
        }
    }
    loop {
        let before = found.len();
        for (_, step) in flows.steps_by_function() {
            let Step::Named { name, path, .. } = step else {
                continue;
            };
            let of_lent = path.fields.is_empty() && found.contains(&path.root);
            if of_lent && borrowing.contains(name) && may_be_null(name) {
                found.insert(*name);
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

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
    emptied: HashSet<ExprId>,
    given_up: HashSet<(ExprId, VariableId)>,
    /// The parameters that their functions keep.
    kept: HashSet<(FunctionId, usize)>,
    /// The second names declared with what a call lends where that may
    /// be `null`.
    // ownership #3
    lent_or_null: HashSet<VariableId>,
}

impl Ownership {
    /// Whether `name` is a second name that borrows the object it is
    /// declared with, where that object is kept.
    // ownership #1
    pub fn borrows(&self, name: VariableId) -> bool {
        self.borrowing.contains(&name)
    }

    /// Whether `name` is a second name for what a call lends, where that
    /// may be `null`: it holds the address of the object, or no address,
    /// and not a place that an optional value is kept in.
    // ownership #3
    pub fn borrows_or_null(&self, name: VariableId) -> bool {
        self.lent_or_null.contains(&name)
    }

    /// Whether `expr` names a variable whose object, which has a
    /// cleanup, moves on for good there: the variable is done with it and
    /// does not clean it up.
    // objects #classes
    pub fn hands_on(&self, expr: ExprId) -> bool {
        self.handed_on.contains(&expr)
    }

    /// Whether `expr` names a variable whose object or array moves on
    /// for good there: the variable holds nothing afterwards, so the
    /// object has one holder all along and nothing is counted twice.
    // ownership #1
    pub fn empties(&self, expr: ExprId) -> bool {
        self.emptied.contains(&expr)
    }

    /// Whether the task that `expr` starts takes `variable` along with
    /// the function it runs: the variable holds nothing afterwards.
    // concurrency #A
    pub fn gives_up(&self, expr: ExprId, variable: VariableId) -> bool {
        self.given_up.contains(&(expr, variable))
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
    // types #a-part-of-an-array-is-a-view
    diagnostics.extend(modes.views_kept(names));
    // concurrency #two-ways-for-tasks-to-exchange-data
    diagnostics.extend(modes.changed_through_read());
    // types #arrays-map-and-set
    diagnostics.extend(modes.keys_changed());
    // objects #classes
    diagnostics.extend(cleanup::given_away_by_cleanup(tree, names, &modes));
    // objects #interfaces-with-methods
    diagnostics.extend(interfaces::does_more_than_asked(tree, names, &modes));
    let borrowing = modes.borrowing();
    let mut in_copies = Vec::new();
    let mut handed_on = HashSet::new();
    let mut emptied = HashSet::new();
    let mut given_up = HashSet::new();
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
        emptied.extend(moved.emptied);
        given_up.extend(moved.given_up);
        found.extend(moves::wrong_moves(tree, names, &modes, (*function, flow)));
        found.extend(calls::passed_twice(tree, names, &modes, (*function, flow)));
        // concurrency #B
        found.extend(calls::changed_together(tree, names, &modes, flow));
        found.extend(calls::changed_by_tasks_of_map(tree, names, &modes, of));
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
    let lent_or_null = lent_or_null(types, flows, &borrowing);
    Ownership {
        diagnostics,
        borrowing,
        handed_on,
        emptied,
        given_up,
        kept,
        lent_or_null,
    }
}
