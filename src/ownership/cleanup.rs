//! What an object with a cleanup cannot do: be given away by its own
//! cleanup, and move out of the variable or the field that holds it,
//! which the generated code cannot do yet.
// objects #classes

use std::collections::HashSet;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::flow::{Flow, Step, Taker};
use crate::names::{Names, VariableId};
use crate::syntax::{FunctionId, Tree};

use super::modes::Modes;

/// Every cleanup that gives away the object it cleans up, or a part of
/// it: the object is cleaned up as a whole, once.
pub(super) fn given_away_by_cleanup(tree: &Tree, names: &Names, modes: &Modes) -> Vec<Diagnostic> {
    let cleanups = names.methods().filter(|&method| names.is_cleanup(method));
    let given = cleanups.filter_map(|cleanup| {
        let (this, _) = names.receiver_parameter(tree, cleanup)?;
        let kept = modes.kept(cleanup, this)?;
        let name = names.function_name(tree, cleanup);
        let diagnostic = Diagnostic::new(
            ErrorName::MovedOutOfBorrow,
            format!("{name} gives away what it cleans up, and a cleanup leaves its object whole"),
            kept.at,
            kept.label(&name, "keeps"),
        )
        .with_help(
            "the fields are cleaned up once the cleanup returns; to keep what one holds, move a \
             copy of it, with `clone`"
                .to_owned(),
        );
        Some(diagnostic)
    });
    given.collect()
}

/// Every move, in one function, of an object with a cleanup out of the
/// place that holds it. `borrowing` is the names that only borrow their
/// object.
pub(super) fn moved_with_cleanup(
    tree: &Tree,
    names: &Names,
    modes: &Modes,
    borrowing: &HashSet<VariableId>,
    (function, flow): (FunctionId, &Flow),
) -> Vec<Diagnostic> {
    let (types, flows) = (modes.types, modes.flows);
    let mut diagnostics = Vec::new();
    let moved = "moving an object with a cleanup out of a variable or a field";
    for step in flow.blocks.iter().flat_map(|block| &block.steps) {
        match step {
            // What a call gives has no place of its own to move out of.
            Step::Take { path, .. } if names.variable(path.root).is_result => {}
            // A parameter that is returned stays where the caller keeps
            // it.
            Step::Take {
                into: Taker::Return,
                ..
            } if types.returns_borrow(function) => {}
            Step::Take { path, at, into } if types.has_cleanup(types.of(*at)) => {
                // A variable of the function itself moves to the caller
                // as it is, and nothing is left behind to clean up.
                let own = path.fields.is_empty()
                    && flows.parameter_in(function, path.root).is_none()
                    && !borrowing.contains(&path.root);
                if !(own && matches!(into, Taker::Return | Taker::Result)) {
                    diagnostics.push(Diagnostic::not_built(tree.expr_span(*at), moved));
                }
            }
            Step::Named { name, at, .. }
                if types.has_cleanup(types.variable(*name)) && !borrowing.contains(name) =>
            {
                diagnostics.push(Diagnostic::not_built(tree.expr_span(*at), moved));
            }
            _ => {}
        }
    }
    diagnostics
}
