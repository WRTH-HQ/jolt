//! What an object with a cleanup cannot do: be given away by its own
//! cleanup, and move out of the variable or the field that holds it,
//! which the generated code cannot do yet.
// objects #classes

use std::collections::HashSet;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::flow::{Flow, Step, Taker, To};
use crate::names::{Definition, Names, VariableId};
use crate::syntax::{ExprId, FunctionId, Tree};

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

/// What one function does with the objects with a cleanup that it holds.
#[derive(Default)]
pub(super) struct Moved {
    /// The moves that the generated code cannot make yet.
    pub diagnostics: Vec<Diagnostic>,
    /// Each expression that names a variable of the function and hands
    /// its object on for good: the variable does not clean it up.
    pub handed_on: Vec<ExprId>,
    /// Each expression that names a variable of the function whose
    /// object or array, one with no cleanup, moves on for good: the
    /// variable holds nothing from there.
    // ownership #1
    pub emptied: Vec<ExprId>,
    /// Each variable of the function that a task takes along with the
    /// function it runs, and the expression that starts that task: the
    /// variable holds nothing from there.
    // concurrency #A
    pub given_up: Vec<(ExprId, VariableId)>,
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
) -> Moved {
    let (types, flows) = (modes.types, modes.flows);
    let mut moved = Moved::default();
    let out_of_field = "moving an object with a cleanup out of a field";
    let into_closure = "an object with a cleanup that a kept function or a task takes";
    // Where the object is, for the code that moves it: a variable the
    // function declares, one of its parameters, or anything else.
    enum Held {
        Variable,
        Parameter,
        Other,
    }
    let held = |path: &crate::path::Path| {
        if !path.fields.is_empty() || borrowing.contains(&path.root) {
            return Held::Other;
        }
        let written = flows.written_parameter(path.root);
        match flows.parameter_in(function, path.root) {
            None => Held::Variable,
            Some(_) if written.is_some_and(|(of, _)| of == function) => Held::Parameter,
            Some(_) => Held::Other,
        }
    };
    for step in flow.blocks.iter().flat_map(|block| &block.steps) {
        match step {
            // What a call gives has no place of its own to move out of.
            Step::Take { path, .. } | Step::Pass { path, .. }
                if names.variable(path.root).is_result => {}
            // A variable that a kept function or a task uses goes with
            // it, and is no value of the expression that takes it.
            Step::Take {
                path,
                at,
                into: Taker::Closure(_) | Taker::Task { .. },
            } if names.definition(*at) != Some(Definition::Variable(path.root))
                && path.fields.is_empty()
                && types.has_cleanup(types.variable(path.root)) =>
            {
                moved
                    .diagnostics
                    .push(Diagnostic::not_built(tree.expr_span(*at), into_closure));
            }
            // concurrency #A
            // An object that goes with a task is the task's from there.
            Step::Take {
                path,
                at,
                into: Taker::Task { .. },
            } if names.definition(*at) != Some(Definition::Variable(path.root))
                && path.fields.is_empty()
                && types.can_be_object(types.variable(path.root)) =>
            {
                if let Held::Variable = held(path) {
                    moved.given_up.push((*at, path.root));
                }
            }
            // A parameter that is returned stays where the caller keeps
            // it.
            Step::Take {
                into: Taker::Return,
                ..
            } if types.returns_borrow(function) => {}
            // ownership #1
            // A variable whose object moves into a place, a new object
            // or a new array is done with it there. What goes to the
            // caller is handed over where the function returns.
            Step::Take { path, at, into }
                if !types.has_cleanup(types.of(*at))
                    && types.can_be_object(types.of(*at))
                    && matches!(
                        into,
                        Taker::Place(_) | Taker::Object | Taker::Array | Taker::Task { .. }
                    )
                    && names.definition(*at) == Some(Definition::Variable(path.root)) =>
            {
                if let Held::Variable = held(path) {
                    moved.emptied.push(*at);
                }
            }
            Step::Take { path, at, into } if types.has_cleanup(types.of(*at)) => {
                let span = tree.expr_span(*at);
                match (held(path), into) {
                    (_, Taker::Closure(_) | Taker::Task { .. } | Taker::Await) => {
                        moved
                            .diagnostics
                            .push(Diagnostic::not_built(span, into_closure));
                    }
                    // A variable of the function itself moves to the
                    // caller as it is.
                    (Held::Variable, Taker::Return | Taker::Result) => {}
                    (Held::Variable, _) => moved.handed_on.push(*at),
                    // The caller is told that the function keeps it.
                    (Held::Parameter, _) => {}
                    (Held::Other, _) => {
                        moved
                            .diagnostics
                            .push(Diagnostic::not_built(span, out_of_field));
                    }
                }
            }
            Step::Named { name, path, at }
                if types.has_cleanup(types.variable(*name)) && !borrowing.contains(name) =>
            {
                match held(path) {
                    Held::Variable => moved.handed_on.push(*at),
                    Held::Parameter => {}
                    Held::Other => {
                        let span = tree.expr_span(*at);
                        moved
                            .diagnostics
                            .push(Diagnostic::not_built(span, out_of_field));
                    }
                }
            }
            // ownership #1
            // So is a variable whose object is passed to a function
            // that keeps it.
            Step::Pass {
                path,
                at,
                to: To::Parameter(taker, param),
            } if !types.has_cleanup(types.of(*at))
                && types.can_be_object(types.of(*at))
                && modes.kept(*taker, *param).is_some()
                && names.definition(*at) == Some(Definition::Variable(path.root)) =>
            {
                if let Held::Variable = held(path) {
                    moved.emptied.push(*at);
                }
            }
            Step::Pass {
                path,
                at,
                to: To::Parameter(taker, param),
            } if types.has_cleanup(types.of(*at)) => {
                if modes.kept(*taker, *param).is_none() {
                    continue;
                }
                let names_it = names.definition(*at) == Some(Definition::Variable(path.root));
                match held(path) {
                    Held::Variable if names_it => moved.handed_on.push(*at),
                    Held::Parameter => {}
                    _ => {
                        let span = tree.expr_span(*at);
                        moved
                            .diagnostics
                            .push(Diagnostic::not_built(span, out_of_field));
                    }
                }
            }
            _ => {}
        }
    }
    moved
}
