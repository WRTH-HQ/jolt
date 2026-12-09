//! Which of its parameters each function keeps.

use std::collections::HashMap;

use crate::flow::{self, Done, Flows, Parameter, Step};
use crate::syntax::{ExprId, FunctionId, Tree};
use crate::types::Types;

#[derive(Debug, Default)]
pub(super) struct Kept {
    kept: HashMap<Parameter, Done>,
}

/// Whether the value of the expression `at`, taken for good, is an object
/// that moves.
pub(super) fn moves(types: &Types, at: ExprId) -> bool {
    types.can_be_object(types.of(at))
}

impl Kept {
    /// Reads what the functions keep from what they do with their
    /// parameters.
    // ownership #2
    pub(super) fn of(tree: &Tree, types: &Types, flows: &Flows) -> Self {
        let mut kept = HashMap::new();
        for step in flows.steps() {
            if let Step::Take { path, at, .. } = step
                && moves(types, *at)
                && let Some(parameter) = flows.parameter(path.root)
            {
                flow::first_done(&mut kept, parameter, tree.expr_span(*at));
            }
        }
        flows.passed_on(&mut kept);
        Self { kept }
    }

    /// Where `function` keeps what it is passed for its parameter number
    /// `param`: where it moves it, or passes it on to a function that
    /// keeps it. `None` when it only borrows it.
    pub(super) fn by(&self, function: FunctionId, param: usize) -> Option<Done> {
        self.kept.get(&(function, param)).copied()
    }
}
