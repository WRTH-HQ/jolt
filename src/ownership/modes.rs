//! What each function does with its parameters and with the constants it
//! declares as second names: which it keeps, and which it changes through.

use std::collections::{HashMap, HashSet};

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::flow::{self, By, Done, Flows, Parameter, Source, Step, Taker};
use crate::names::{Names, VariableId};
use crate::path::Path;
use crate::source::Span;
use crate::syntax::{ExprId, FunctionId, Mode, Tree};
use crate::types::Types;

#[derive(Debug)]
pub(super) struct Modes<'a> {
    pub types: &'a Types,
    pub flows: &'a Flows,
    kept: HashMap<Parameter, Done>,
    /// The constants declared with a path that take its object over, each
    /// with the first place that moves the object on.
    owners: HashMap<VariableId, Span>,
    /// The constants declared with a path that the code changes the
    /// object through.
    changing: HashSet<VariableId>,
}

/// What a `const` declared with a path or with the result of a call is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SecondName {
    /// It holds a copy of a value that is no object.
    Copy,
    /// It holds an object of its own, which a function made and returned.
    Apart,
    /// It is the new owner of the object, which moves to it.
    Owner,
    /// It borrows the object where it is. `changes` is whether the code
    /// changes the object through it.
    Borrow { changes: bool },
}

impl<'a> Modes<'a> {
    /// Reads the modes from what the functions do.
    // ownership #2
    pub(super) fn of(tree: &Tree, types: &'a Types, flows: &'a Flows) -> Self {
        let mut modes = Self {
            types,
            flows,
            kept: flows.marked(Mode::Own),
            owners: HashMap::new(),
            changing: HashSet::new(),
        };
        for (inside, step) in flows.steps_by_function() {
            match step {
                // ownership #3
                Step::Take {
                    path,
                    into: Taker::Return,
                    ..
                } if modes.is_of_parameter(inside, path) => {}
                Step::Take { path, at, .. } if modes.moves(*at) => {
                    for variable in modes.names_moved_with(path.root) {
                        if let Some(parameter) = flows.parameter_in(inside, variable) {
                            flow::first_done(&mut modes.kept, parameter, tree, *at);
                        }
                        modes.owns(variable, tree.expr_span(*at));
                    }
                }
                Step::Change { path, .. } => {
                    let names = modes.names_before(path.root);
                    modes.changing.extend(names);
                }
                _ => {}
            }
        }
        // A string passed on to a function that keeps objects is copied.
        let mut kept = std::mem::take(&mut modes.kept);
        flows.passed_on(&mut kept, |path, argument| {
            modes.passes_object(path, argument)
        });
        modes.kept = kept;
        for step in flows.steps() {
            let Step::Pass {
                path,
                at,
                function,
                param,
            } = step
            else {
                continue;
            };
            if !modes.passes_object(path, *at) {
                continue;
            }
            if modes.kept.contains_key(&(*function, *param)) {
                for name in modes.names_moved_with(path.root) {
                    modes.owns(name, tree.expr_span(*at));
                }
            } else if flows.changed(*function, *param).is_some() {
                modes.changing.extend(modes.names_before(path.root));
            }
        }
        modes
    }

    /// Whether the value of the expression `at`, taken for good, is an
    /// object that moves.
    pub(super) fn moves(&self, at: ExprId) -> bool {
        self.types.can_be_object(self.types.of(at))
    }

    /// Whether what a call is passed from `path` by its argument `at` is
    /// an object. A call of a closure is passed each variable the closure
    /// uses, and `at` is then the closure where it is called.
    // ownership #6
    pub(super) fn passes_object(&self, path: &Path, at: ExprId) -> bool {
        if self.flows.is_closure_called(at) {
            self.types.can_be_object(self.types.variable(path.root))
        } else {
            self.moves(at)
        }
    }

    fn owns(&mut self, name: VariableId, moved_on: Span) {
        // ownership #3
        // The object of a borrowed result stays where it is.
        if self.borrowed_result_name(name) == Some(name) {
            return;
        }
        let first = self.owners.entry(name).or_insert(moved_on);
        if moved_on.start < first.start {
            *first = moved_on;
        }
    }

    /// Where the object of `name`, a `const` that takes over the object
    /// it is declared with, first moves on.
    pub(super) fn moved_on(&self, name: VariableId) -> Option<Span> {
        self.owners.get(&name).copied()
    }

    /// Where `function` keeps what it is passed for its parameter number
    /// `param`: where it moves it, or passes it on to a function that
    /// keeps it. `None` when it only borrows it, as one written `mut`
    /// does.
    pub(super) fn kept(&self, function: FunctionId, param: usize) -> Option<Done> {
        let lent = self.flows.mode((function, param)) == Some(Mode::Mut);
        self.kept.get(&(function, param)).copied().filter(|_| !lent)
    }

    /// Every parameter written `mut` that its function keeps: `mut` says
    /// the function borrows it.
    // ownership #2
    pub(super) fn kept_though_lent(&self, tree: &Tree, names: &Names) -> Vec<Diagnostic> {
        let lent = self.flows.marked(Mode::Mut).into_iter();
        let kept = lent.filter_map(|(parameter, marked)| {
            let kept = self.kept.get(&parameter)?;
            let (function, index) = parameter;
            let pattern = tree.function(function).params[index].pattern;
            let name = names.binding(pattern).map(|name| names.variable(name).name);
            let name = name.map_or("the parameter", |name| tree.text(name.symbol));
            let function = names.function_name(tree, function);
            let label = match kept.by {
                By::PassingOn => "passed on here, to a function that keeps it",
                By::Code(_) | By::Mode => "kept here",
            };
            let edit = Edit {
                span: marked.at,
                replacement: "own".to_owned(),
            };
            let diagnostic = Diagnostic::new(
                ErrorName::MovedOutOfBorrow,
                format!("`{name}` is written `mut`, so `{function}` borrows it, and a borrowed object cannot be kept"),
                kept.at,
                label.to_owned(),
            )
            .with_secondary(marked.at, format!("`{name}` is written `mut` here"))
            .with_fix("to take the object over, write `own`".to_owned(), vec![edit]);
            Some(diagnostic)
        });
        kept.collect()
    }

    /// Where `function` changes the object it is passed for its parameter
    /// number `param`. `None` when it does not.
    pub(super) fn changed(&self, function: FunctionId, param: usize) -> Option<Done> {
        self.flows.changed(function, param)
    }

    /// The constants that borrow the object they are declared with.
    pub(super) fn borrowing(&self) -> HashSet<VariableId> {
        let names = self.flows.steps().filter_map(|step| match step {
            Step::Named { name, .. } | Step::NamedResult { name, .. } => Some(*name),
            _ => None,
        });
        names
            .filter(|&name| matches!(self.second_name(name), SecondName::Borrow { .. }))
            .collect()
    }

    /// The places `path` can name, each written from the variable that
    /// owns the object: through every second name that borrows, and no
    /// further.
    // ownership #1
    pub(super) fn owned_places(&self, path: &Path) -> Vec<Source> {
        let borrows = |name| matches!(self.second_name(name), SecondName::Borrow { .. });
        self.flows.sources(path, borrows)
    }

    /// The places `path` can name, each written from a variable that is
    /// no second name: through every second name, the ones that take
    /// their object over included.
    pub(super) fn first_places(&self, path: &Path) -> Vec<Source> {
        let is_second_name = |name| !self.named_from(name).is_empty();
        self.flows.sources(path, is_second_name)
    }

    /// Whether `path` names a parameter or a part of one, under any name,
    /// and nothing that `function` owns. Returning it from `function`
    /// returns a borrow.
    // ownership #3
    pub(super) fn is_of_parameter(&self, function: FunctionId, path: &Path) -> bool {
        // ownership #6
        if self.flows.lent_parameter_in(function, path.root).is_some() {
            return true;
        }
        let sources = self.first_places(path);
        let mut roots = sources.iter().map(|source| source.path.root);
        roots.all(|root| self.flows.lent_parameter_in(function, root).is_some())
    }

    /// Whether `path` names a parameter that `function` keeps, or a part
    /// of one, under any name.
    pub(super) fn is_of_kept_parameter(&self, function: FunctionId, path: &Path) -> bool {
        let sources = self.first_places(path);
        let roots = sources.iter().map(|source| source.path.root);
        let mut parameters = roots
            .chain([path.root])
            .filter_map(|root| self.flows.parameter_in(function, root));
        parameters.any(|parameter| self.kept.contains_key(&parameter))
    }

    /// What `name`, a `const` declared with a path, is.
    // ownership #2
    pub(super) fn second_name(&self, name: VariableId) -> SecondName {
        if !self.types.can_be_object(self.types.variable(name)) {
            SecondName::Copy
        } else if self.named_from(name).is_empty() {
            SecondName::Apart
        } else if self.owners.contains_key(&name) {
            SecondName::Owner
        } else {
            let changes = self.changing.contains(&name);
            SecondName::Borrow { changes }
        }
    }

    /// The variables the places of `name` are written from where it is
    /// declared, when it is a `const` declared with a path or with a
    /// borrowed result.
    fn named_from(&self, name: VariableId) -> Vec<VariableId> {
        let result_of = self.flows.named_result_of(name);
        // ownership #3
        if result_of.is_some_and(|function| !self.types.returns_borrow(function)) {
            return Vec::new();
        }
        self.flows.named_from(name)
    }

    /// `variable`, then the variables it is declared from when it is a
    /// `const` declared with a path or with a borrowed result, and so on
    /// to the variables that are not: what is done through a second name
    /// is done to each of them.
    pub(super) fn names_before(&self, variable: VariableId) -> Vec<VariableId> {
        let mut names = vec![variable];
        let mut followed = 0;
        while let Some(&name) = names.get(followed) {
            for from in self.named_from(name) {
                if !names.contains(&from) {
                    names.push(from);
                }
            }
            followed += 1;
        }
        names
    }

    /// `variable`, then the variables it is declared from, as far as a
    /// move of its object goes: to a name declared with a borrowed result,
    /// whose object stays where it is.
    // ownership #3
    fn names_moved_with(&self, variable: VariableId) -> Vec<VariableId> {
        let mut names = vec![variable];
        let mut last = variable;
        while self.flows.named_result_of(last).is_none()
            && let [from] = self.named_from(last)[..]
        {
            names.push(from);
            last = from;
        }
        names
    }

    /// The name declared with a borrowed result that `variable` is, or is
    /// a second name of.
    // ownership #3
    pub(super) fn borrowed_result_name(&self, variable: VariableId) -> Option<VariableId> {
        let &last = self.names_moved_with(variable).last()?;
        self.flows.named_result_of(last)?;
        // A result that was passed no object to borrow from holds none.
        (!self.named_from(last).is_empty()).then_some(last)
    }
}
