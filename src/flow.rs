//! What the code of each function does with the places it names, in the
//! order it can run: which of its parameters a function changes, and
//! which of its constants are declared with a place that has a name.

mod graph;
mod lower;

use std::collections::HashMap;

use crate::names::{Names, VariableId};
use crate::path::Path;
use crate::source::Span;
use crate::syntax::{FunctionId, ItemKind, Stmt, Tree};

pub(crate) use graph::{Call, Flow, Step, Taker};

/// Where a function does something to what it is passed for a parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Done {
    pub at: Span,
    /// Whether it is done by a function the parameter is passed on to
    /// there.
    pub passed_on: bool,
}

/// A function and the number of one of its parameters.
pub(crate) type Parameter = (FunctionId, usize);

/// The flow of every function of one file.
#[derive(Debug, Default)]
pub struct Flows {
    pub(crate) functions: Vec<(FunctionId, Flow)>,
    parameter_of: HashMap<VariableId, Parameter>,
    /// The path each `const` declared with one is declared with.
    named: HashMap<VariableId, Path>,
    /// For each parameter, the parameters passed on to it and where.
    passed_from: HashMap<Parameter, Vec<(Parameter, Span)>>,
    changed: HashMap<Parameter, Done>,
}

/// Reads the flow of every function in `tree`.
pub fn read(tree: &Tree, names: &Names) -> Flows {
    let functions = tree.root().iter().filter_map(|&stmt| {
        let Stmt::Item(item) = tree.stmt(stmt) else {
            return None;
        };
        match item.kind {
            ItemKind::Function {
                declared: false,
                function,
            } => Some(function),
            _ => None,
        }
    });
    let mut flows = Flows::default();
    for function in functions {
        let variables = lower::parameters(tree, names, function);
        for (index, variable) in variables.into_iter().enumerate() {
            if let Some(variable) = variable {
                flows.parameter_of.insert(variable, (function, index));
            }
        }
        let flow = lower::flow_of(tree, names, function);
        flows.functions.push((function, flow));
    }

    let mut named = HashMap::new();
    for step in flows.steps() {
        if let Step::Named { name, path, .. } = step {
            named.insert(*name, path.clone());
        }
    }
    flows.named = named;

    let mut changed = HashMap::new();
    let mut passed_from: HashMap<Parameter, Vec<(Parameter, Span)>> = HashMap::new();
    for step in flows.steps() {
        match step {
            Step::Change { path, at } => {
                if let Some(parameter) = flows.parameter(flows.first_name(path).root) {
                    first_done(&mut changed, parameter, tree.expr_span(*at));
                }
            }
            Step::Pass {
                path,
                at,
                function,
                param,
            } => {
                if let Some(parameter) = flows.parameter(flows.first_name(path).root) {
                    let passed = passed_from.entry((*function, *param)).or_default();
                    passed.push((parameter, tree.expr_span(*at)));
                }
            }
            Step::Set { .. } | Step::Read { .. } | Step::Take { .. } | Step::Named { .. } => {}
        }
    }
    flows.passed_from = passed_from;
    flows.passed_on(&mut changed);
    flows.changed = changed;
    flows
}

/// Records that `parameter` has something done to it at `at`, unless an
/// earlier place in the file is recorded already.
pub(crate) fn first_done(done: &mut HashMap<Parameter, Done>, parameter: Parameter, at: Span) {
    let here = Done {
        at,
        passed_on: false,
    };
    let first = done.entry(parameter).or_insert(here);
    if at.start < first.at.start {
        *first = here;
    }
}

impl Flows {
    /// Every step of every function.
    pub(crate) fn steps(&self) -> impl Iterator<Item = &Step> + Clone {
        let blocks = self.functions.iter().flat_map(|(_, flow)| &flow.blocks);
        blocks.flat_map(|block| &block.steps)
    }

    /// The path as it is written from the variable that is not itself a
    /// `const` declared with a path: with `const home = user.home`,
    /// `home.city` is `user.home.city`.
    // ownership #1
    pub(crate) fn first_name(&self, path: &Path) -> Path {
        self.first_name_through(path, |_| true)
    }

    /// The path as [`Flows::first_name`] gives it, written from the first
    /// variable that `is_second_name` is false for: a `const` that holds
    /// a copy is no second name for what it was copied from.
    // ownership #1
    pub(crate) fn first_name_through(
        &self,
        path: &Path,
        is_second_name: impl Fn(VariableId) -> bool,
    ) -> Path {
        let mut path = path.clone();
        // A declaration is written above its uses, so this ends.
        while let Some(declared_with) = self.named.get(&path.root)
            && is_second_name(path.root)
        {
            let mut fields = declared_with.fields.clone();
            fields.append(&mut path.fields);
            path = Path {
                root: declared_with.root,
                fields,
            };
        }
        path
    }

    /// The path a `const` is declared with, when it is declared with one.
    pub(crate) fn declared_with(&self, name: VariableId) -> Option<&Path> {
        self.named.get(&name)
    }

    /// The parameter that `variable` is, when it is one.
    pub(crate) fn parameter(&self, variable: VariableId) -> Option<Parameter> {
        self.parameter_of.get(&variable).copied()
    }

    /// Where `function` changes the object it is passed for its parameter
    /// number `param`: where it gives a field of it a new value, or passes
    /// it on to a function that does. `None` when it does neither.
    // ownership #2
    pub(crate) fn changed(&self, function: FunctionId, param: usize) -> Option<Done> {
        self.changed.get(&(function, param)).copied()
    }

    /// Adds to `done` each parameter that is passed on to a parameter in
    /// it: a function does to a parameter what the function it passes it
    /// on to does.
    // ownership #2
    pub(crate) fn passed_on(&self, done: &mut HashMap<Parameter, Done>) {
        let mut unfollowed: Vec<Parameter> = done.keys().copied().collect();
        unfollowed.sort_by_key(|parameter| done[parameter].at.start);
        while let Some(parameter) = unfollowed.pop() {
            for &(from, at) in self.passed_from.get(&parameter).into_iter().flatten() {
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
}
