//! What each function does with its parameters: which it changes and
//! which it keeps.

use std::collections::HashMap;

use crate::names::{Names, VariableId};
use crate::source::Span;
use crate::syntax::{FunctionId, Tree};

use super::flow::{Flow, Step};
use super::lower;

/// Where a function changes or keeps what it is passed for a parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Done {
    pub at: Span,
    /// Whether it is done by a function the parameter is passed on to
    /// there.
    pub passed_on: bool,
}

type Parameter = (FunctionId, usize);

#[derive(Debug, Default)]
pub(super) struct Modes {
    changed: HashMap<Parameter, Done>,
    kept: HashMap<Parameter, Done>,
}

impl Modes {
    /// Reads the modes from what the functions do with their parameters.
    /// A function that passes a parameter on does to it what the function
    /// it goes to does.
    // ownership #2
    pub(super) fn of(tree: &Tree, names: &Names, flows: &[(FunctionId, Flow)]) -> Self {
        let mut parameter_of: HashMap<VariableId, Parameter> = HashMap::new();
        for &(function, _) in flows {
            let variables = lower::parameters(tree, names, function);
            for (index, variable) in variables.into_iter().enumerate() {
                if let Some(variable) = variable {
                    parameter_of.insert(variable, (function, index));
                }
            }
        }

        let mut modes = Self::default();
        let mut passed_from: HashMap<Parameter, Vec<(Parameter, Span)>> = HashMap::new();
        let steps = flows
            .iter()
            .flat_map(|(_, flow)| &flow.blocks)
            .flat_map(|block| &block.steps);
        for step in steps {
            let (done, path, at) = match step {
                Step::Change { path, at } => (&mut modes.changed, path, at),
                Step::Move { path, at, .. } => (&mut modes.kept, path, at),
                Step::Pass {
                    path,
                    at,
                    function,
                    param,
                } => {
                    if let Some(&parameter) = parameter_of.get(&path.root) {
                        let passed = passed_from.entry((*function, *param)).or_default();
                        passed.push((parameter, tree.expr_span(*at)));
                    }
                    continue;
                }
                Step::Set(_) | Step::Read { .. } => continue,
            };
            let Some(&parameter) = parameter_of.get(&path.root) else {
                continue;
            };
            let here = Done {
                at: tree.expr_span(*at),
                passed_on: false,
            };
            let first = done.entry(parameter).or_insert(here);
            if here.at.start < first.at.start {
                *first = here;
            }
        }
        passed_on(&mut modes.changed, &passed_from);
        passed_on(&mut modes.kept, &passed_from);
        modes
    }

    /// Where `function` changes the object it is passed for its parameter
    /// number `param`. `None` when it does not.
    pub(super) fn changed(&self, function: FunctionId, param: usize) -> Option<Done> {
        self.changed.get(&(function, param)).copied()
    }

    /// Where `function` keeps what it is passed for its parameter number
    /// `param`. `None` when it only borrows it.
    pub(super) fn kept(&self, function: FunctionId, param: usize) -> Option<Done> {
        self.kept.get(&(function, param)).copied()
    }
}

/// Adds to `done` each parameter that is passed on to a parameter in it.
fn passed_on(
    done: &mut HashMap<Parameter, Done>,
    passed_from: &HashMap<Parameter, Vec<(Parameter, Span)>>,
) {
    let mut unfollowed: Vec<Parameter> = done.keys().copied().collect();
    unfollowed.sort_by_key(|parameter| done[parameter].at.start);
    while let Some(parameter) = unfollowed.pop() {
        for &(from, at) in passed_from.get(&parameter).into_iter().flatten() {
            done.entry(from).or_insert_with(|| {
                unfollowed.push(from);
                Done {
                    at,
                    passed_on: true,
                }
            });
        }
    }
}
