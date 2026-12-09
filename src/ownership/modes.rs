//! Which of its parameters each function keeps.

use std::collections::HashMap;

use crate::names::{Names, VariableId};
use crate::source::Span;
use crate::syntax::{FunctionId, Tree};

use super::flow::{Flow, Step};
use super::lower;

/// Where a function keeps what it is passed for a parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Kept {
    pub at: Span,
    /// Whether it is kept by a function it is passed on to there.
    pub passed_on: bool,
}

type Parameter = (FunctionId, usize);

#[derive(Debug, Default)]
pub(super) struct Modes {
    kept: HashMap<Parameter, Kept>,
}

impl Modes {
    /// Reads the modes from what the functions do with their parameters.
    /// A function that passes a parameter on keeps it when the function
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

        let mut kept: HashMap<Parameter, Kept> = HashMap::new();
        let mut passed_from: HashMap<Parameter, Vec<(Parameter, Span)>> = HashMap::new();
        let steps = flows
            .iter()
            .flat_map(|(_, flow)| &flow.blocks)
            .flat_map(|block| &block.steps);
        for step in steps {
            match step {
                Step::Move { path, at, .. } => {
                    let Some(&parameter) = parameter_of.get(&path.root) else {
                        continue;
                    };
                    let at = tree.expr_span(*at);
                    let here = Kept {
                        at,
                        passed_on: false,
                    };
                    let first = kept.entry(parameter).or_insert(here);
                    if at.start < first.at.start {
                        *first = here;
                    }
                }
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
                }
                Step::Set(_) | Step::Use { .. } => {}
            }
        }

        let mut unfollowed: Vec<Parameter> = kept.keys().copied().collect();
        unfollowed.sort_by_key(|parameter| kept[parameter].at.start);
        while let Some(parameter) = unfollowed.pop() {
            for &(from, at) in passed_from.get(&parameter).into_iter().flatten() {
                kept.entry(from).or_insert_with(|| {
                    unfollowed.push(from);
                    Kept {
                        at,
                        passed_on: true,
                    }
                });
            }
        }
        Self { kept }
    }

    /// Where `function` keeps what it is passed for its parameter number
    /// `param`. `None` when it only borrows it.
    pub(super) fn kept(&self, function: FunctionId, param: usize) -> Option<Kept> {
        self.kept.get(&(function, param)).copied()
    }
}
