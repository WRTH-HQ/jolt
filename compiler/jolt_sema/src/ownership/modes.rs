//! What each function does with its parameters and with the constants it
//! declares as second names: which it keeps, and which it changes through.

use std::collections::{HashMap, HashSet};

use crate::flow::{self, By, Done, Flows, Parameter, Source, Step, Taker, To};
use crate::names::{Names, VariableId};
use crate::path::Path;
use crate::types::{Type, Types};
use jolt_syntax::diagnostic::{Diagnostic, Edit, ErrorName};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{Expr, ExprId, FunctionId, Mode, Tree};

#[derive(Debug)]
pub(super) struct Modes<'a> {
    tree: &'a Tree,
    pub types: &'a Types,
    pub flows: &'a Flows,
    kept: HashMap<Parameter, Done>,
    owners: HashMap<VariableId, Span>,
    changing: HashSet<VariableId>,
    // ownership #3
    of_made: HashSet<VariableId>,
    given_again: HashSet<VariableId>,
    // types #arrays-map-and-set
    key_changes: Vec<(Span, Option<Span>)>,
    // projects #modules
    constant_changes: Vec<(Span, VariableId, Option<Span>)>,
}

/// What a `const` declared with a path or with the result of a call is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SecondName {
    Copy,
    Apart,
    Owner,
    Borrow { changes: bool },
}

impl<'a> Modes<'a> {
    // ownership #2
    pub(super) fn of(tree: &'a Tree, types: &'a Types, flows: &'a Flows) -> Self {
        let mut modes = Self {
            tree,
            types,
            flows,
            kept: flows.marked(Mode::Own),
            owners: HashMap::new(),
            changing: HashSet::new(),
            given_again: HashSet::new(),
            of_made: HashSet::new(),
            key_changes: Vec::new(),
            constant_changes: Vec::new(),
        };
        let key_views: HashSet<VariableId> = flows
            .steps()
            .filter_map(|step| match step {
                Step::NamedResult { name, at, .. } if types.gives_keys(*at) => Some(*name),
                _ => None,
            })
            .collect();
        let is_key = |name: &VariableId| types.names_key(*name) || key_views.contains(name);
        let key_takers = types.key_takers().iter();
        let changed_by_taker = key_takers.filter_map(|&(passed, taker, key)| {
            let changed = flows.changes((taker, key))?;
            Some((tree.expr_span(passed), Some(changed.at)))
        });
        modes.key_changes.extend(changed_by_taker);
        let flows_of = flows.functions.iter();
        let next_round: HashSet<ExprId> = flows_of
            .flat_map(|(_, flow)| flow.next_round.iter().copied())
            .collect();
        for (inside, step) in flows.steps_by_function() {
            match step {
                Step::Take {
                    path,
                    into: Taker::Return,
                    ..
                } if modes.returns_borrow_of(inside, path) => {}
                Step::NamedResult { name, at, .. } if types.borrows_made_object(*at) => {
                    modes.of_made.insert(*name);
                }
                // ownership #1
                Step::Named {
                    name, at: Some(at), ..
                } if types.taken_as_wider(*at) => {
                    modes.owns(*name, tree.expr_span(*at));
                }
                Step::Take { path, at, .. } if modes.passes_object(path, *at) => {
                    for variable in modes.names_moved_with(path.root) {
                        if let Some(parameter) = flows.parameter_in(inside, variable) {
                            flow::first_done(&mut modes.kept, parameter, tree, *at);
                        }
                        modes.owns(variable, tree.expr_span(*at));
                    }
                }
                Step::Change { path, at } => {
                    let names = modes.names_before(path.root);
                    if names.iter().any(is_key) {
                        modes.key_changes.push((tree.expr_span(*at), None));
                    }
                    if let Some(&constant) = names.iter().find(|n| types.constant(**n).is_some()) {
                        modes
                            .constant_changes
                            .push((tree.expr_span(*at), constant, None));
                    }
                    modes.changing.extend(names);
                }
                // ownership #6
                Step::Set {
                    variable,
                    at: Some(at),
                } if !next_round.contains(at) => {
                    modes.given_again.insert(*variable);
                }
                _ => {}
            }
        }
        for &(function, _) in &flows.functions {
            for (index, param) in tree.function(function).params.iter().enumerate() {
                if types.pattern_moves_parameter(function, index) {
                    let span = tree.pattern_span(param.pattern);
                    modes.kept.entry((function, index)).or_insert(Done {
                        at: span,
                        by: By::Mode,
                    });
                }
            }
        }
        // A string passed on to a function that keeps objects is copied.
        let mut kept = std::mem::take(&mut modes.kept);
        flows.passed_on(&mut kept, |path, argument| {
            modes.passes_object(path, argument)
        });
        modes.kept = kept;
        for step in flows.steps() {
            let Step::Pass { path, at, to } = step else {
                continue;
            };
            if !modes.passes_object(path, *at) {
                continue;
            }
            let keeps = match *to {
                To::Parameter(function, param) => modes.kept.contains_key(&(function, param)),
                To::Callback(..) => false,
            };
            if keeps {
                for name in modes.names_moved_with(path.root) {
                    modes.owns(name, tree.expr_span(*at));
                }
            } else if let Some(changed) = modes.changed_by(*at, *to) {
                let names = modes.names_before(path.root);
                // What a function does with a key it is handed is found
                // where the function is passed.
                if matches!(to, To::Parameter(..)) && names.iter().any(is_key) {
                    modes.key_changes.push((tree.expr_span(*at), None));
                }
                if let Some(&constant) = names.iter().find(|n| types.constant(**n).is_some()) {
                    modes
                        .constant_changes
                        .push((tree.expr_span(*at), constant, Some(changed.at)));
                }
                modes.changing.extend(names);
            }
        }
        modes
    }

    pub(super) fn constants_changed(&self, names: &Names) -> Vec<Diagnostic> {
        let report = |&(at, constant, by): &(Span, VariableId, Option<Span>)| {
            let declared = names.variable(constant);
            let text = self.tree.text(declared.name.symbol);
            let label = match by {
                Some(_) => "passed to a function that changes it",
                None => "changed here",
            };
            let diagnostic = Diagnostic::new(
                ErrorName::AssignToConst,
                format!("`{text}` is a module-level constant and cannot be changed"),
                at,
                label.to_owned(),
            )
            .with_secondary(declared.name.span, "declared with `const`".to_owned())
            .with_help(
                "copy the constant into a local `let` variable if you need to change it".to_owned(),
            );
            match by {
                Some(by) => diagnostic.with_secondary(by, "changed here".to_owned()),
                None => diagnostic,
            }
        };
        self.constant_changes.iter().map(report).collect()
    }

    // errors #containing-a-bug-to-one-task
    pub(super) fn isolated_changes(&self, names: &Names) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        for (_, flow) in &self.flows.functions {
            for &(at, closure) in &flow.isolated {
                for (param, variable) in names.captured_parameters(self.tree, closure) {
                    if self.kept(closure, param).is_some() {
                        continue;
                    }
                    let changed = self.flows.changes((closure, param)).map(|done| done.at);
                    let reassigned = self
                        .flows
                        .given_new(closure, param)
                        .then(|| {
                            self.gives_new_value(closure, variable)
                                .map(|e| self.tree.expr_span(e))
                        })
                        .flatten();
                    if let Some(changed_at) = changed.or(reassigned) {
                        let text = self.tree.text(names.variable(variable).name.symbol);
                        diagnostics.push(
                            Diagnostic::new(
                                ErrorName::NotAssignable,
                                format!(
                                    "a function given to `isolate` cannot change `{text}` while \
                                     borrowing it"
                                ),
                                changed_at,
                                format!("`{text}` is changed here"),
                            )
                            .with_secondary(
                                self.tree.expr_span(at),
                                "isolated here: a crash halfway through would leave borrowed \
                                 state half-changed"
                                    .to_owned(),
                            )
                            .with_help(
                                "put state that must change inside `isolate` in `new Shared(...)`"
                                    .to_owned(),
                            ),
                        );
                    }
                }
            }
        }
        diagnostics
    }

    pub(super) fn keys_changed(&self) -> Vec<Diagnostic> {
        let report = |&(at, by): &(Span, Option<Span>)| {
            let label = match by {
                Some(_) => "this function is handed each key where the collection keeps it",
                None => "this changes the key where the collection keeps it",
            };
            let diagnostic = Diagnostic::new(
                ErrorName::KeyChanged,
                "a key is changed while its `Map` or `Set` holds it".to_owned(),
                at,
                label.to_owned(),
            )
            .with_help(
                "a collection finds a key by what it holds, so a key that changes is lost \
                 in it: take the key out with `delete`, and put the changed one in"
                    .to_owned(),
            );
            match by {
                Some(by) => diagnostic.with_secondary(by, "the key is changed here".to_owned()),
                None => diagnostic,
            }
        };
        self.key_changes.iter().map(report).collect()
    }

    pub(super) fn passes_object(&self, path: &Path, at: ExprId) -> bool {
        if self.flows.closure_used(at).is_some() {
            self.types.can_be_object(self.types.variable(path.root))
        } else {
            self.types.can_be_object(self.types.of(at))
        }
    }

    /// Whether a function that is kept takes `variable`, which holds no
    /// object, for its own from there: `into` is a kept closure or a task
    /// that keeps the function `at`, which uses the variable, and the
    /// variable is given a new value somewhere, by the function or by
    /// the code around it. One that is never given a new value is the
    /// same in both, so it is copied, as a value that a call passes is.
    // ownership #6, concurrency #A
    pub(super) fn taken_with_function(
        &self,
        variable: VariableId,
        at: ExprId,
        into: &Taker,
    ) -> bool {
        let with_function = self.flows.closure_used(at).is_some();
        let keeps = matches!(into, Taker::Task { .. } | Taker::Closure(_));
        keeps && with_function && self.given_again.contains(&variable)
    }

    pub(super) fn is_function(&self, path: &Path) -> bool {
        let held = self.types.variable(path.root);
        path.fields.is_empty() && matches!(held, Type::Function(_))
    }

    fn owns(&mut self, name: VariableId, moved_on: Span) {
        // The object of a borrowed result stays where it is.
        if self.borrowed_result_name(name) == Some(name) {
            return;
        }
        let first = self.owners.entry(name).or_insert(moved_on);
        if moved_on.start < first.start {
            *first = moved_on;
        }
    }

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

    pub(super) fn kept_though_lent(&self, tree: &Tree, names: &Names) -> Vec<Diagnostic> {
        let lent = self.flows.marked(Mode::Mut).into_iter();
        let kept = lent.filter_map(|(parameter, marked)| {
            let kept = self.kept.get(&parameter)?;
            let (function, index) = parameter;
            // objects #classes
            // The mode of a method can be written on `this`.
            let written = tree.function(function).params.get(index);
            let name = written.and_then(|param| names.binding(param.pattern));
            let name = name.map(|name| names.variable(name).name);
            let name = name.map_or("this", |name| tree.text(name.symbol));
            let function = names.function_name(tree, function);
            let function = &function;
            let label = match kept.by {
                By::PassingOn => "passed on here, to a function that keeps it",
                By::Code(_) | By::Mode | By::Callback => "kept here",
            };
            let edit = Edit {
                span: marked.at,
                replacement: "own".to_owned(),
            };
            let diagnostic = Diagnostic::new(
                ErrorName::MovedOutOfBorrow,
                format!("`{name}` is written `mut`, so {function} borrows it, and a borrowed object cannot be kept"),
                kept.at,
                label.to_owned(),
            )
            .with_secondary(marked.at, format!("`{name}` is written `mut` here"))
            .with_fix("to take the object over, write `own`".to_owned(), vec![edit]);
            Some(diagnostic)
        });
        kept.collect()
    }

    /// Every function passed to a call or given to a caller that keeps
    /// what it is passed: what calls it only lends it that.
    pub(super) fn kept_by_passed(&self, names: &Names) -> Vec<Diagnostic> {
        let tree = self.tree;
        let mut diagnostics = Vec::new();
        for (_, flow) in &self.flows.functions {
            for call in &flow.calls {
                let callee = match call.function {
                    Some(callee) => names.function_name(tree, callee),
                    None => "a function".to_owned(),
                };
                for &(at, passed, _) in &call.functions {
                    let function = names.function_name(tree, passed);
                    let lends = format!("{function} is passed to {callee}, which lends it");
                    let handed = (at, format!("passed to {callee} here"));
                    diagnostics.extend(self.keeps_lent(names, passed, &lends, handed));
                }
            }
            for &(at, kept) in &flow.kept {
                let function = names.function_name(tree, kept);
                let lends = format!("{function} is returned, and what calls it then lends it");
                let handed = (at, "returned here".to_owned());
                diagnostics.extend(self.keeps_lent(names, kept, &lends, handed));
            }
        }
        diagnostics
    }

    fn keeps_lent(
        &self,
        names: &Names,
        function: FunctionId,
        lends: &str,
        handed: (ExprId, String),
    ) -> Vec<Diagnostic> {
        let tree = self.tree;
        let params = tree.function(function).params.iter().enumerate();
        let kept = params.filter_map(|(index, param)| Some((param, self.kept(function, index)?)));
        let has_name = names.has_name(tree, function);
        let kept = kept.map(|(param, kept)| {
            let name = names.binding(param.pattern);
            let name = name.map(|name| names.variable(name).name);
            let name = name.map_or("what it is passed", |name| tree.text(name.symbol));
            let message = if has_name {
                format!("{lends} `{name}`, and a borrowed object cannot be kept")
            } else {
                let function = names.function_name(tree, function);
                format!("{function} is lent `{name}`, and a borrowed object cannot be kept")
            };
            let label = match kept.by {
                By::PassingOn => "passed on here, to a function that keeps it",
                By::Mode => "`own` says here that it is kept",
                By::Code(_) | By::Callback => "kept here",
            };
            let mut diagnostic = Diagnostic::new(
                ErrorName::MovedOutOfBorrow,
                message,
                kept.at,
                label.to_owned(),
            );
            if has_name {
                let (at, label) = &handed;
                diagnostic = diagnostic.with_secondary(tree.expr_span(*at), label.clone());
            }
            if let By::Code(value) = kept.by
                && let Some(edits) = self.copied(value)
            {
                diagnostic = diagnostic.with_fix("keep a copy of it".to_owned(), edits);
            }
            diagnostic
        });
        kept.collect()
    }

    /// Every closure that is kept, by a caller, a variable or a task that
    /// no `await` waits for, that the compiler cannot keep yet.
    ///
    /// One given to a caller or a variable gives away a variable it uses:
    /// it can run once, and what holds it would have to say so. A task
    /// runs its function once. Another uses a number or a string that is
    /// given new values and belongs to a function around the one that
    /// keeps it: the closure takes the variable with it, and the code
    /// that still runs there would have to stop using it.
    pub(super) fn kept_closures_not_built(&self, names: &Names) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        for (function, flow) in &self.flows.functions {
            for &(_, closure) in &flow.kept {
                let mut captured = names.captured_parameters(self.tree, closure);
                if let Some(done) = captured.find_map(|(param, _)| self.kept(closure, param)) {
                    let what = "keeping a function that gives away a variable it uses";
                    diagnostics.push(Diagnostic::not_built(done.at, what));
                }
            }
            for &(_, closure) in flow.kept.iter().chain(&flow.started) {
                let from_around = names.captures(*function);
                let used = names.captures(closure).iter();
                let taken = used.filter(|&variable| {
                    let is_object = self.types.can_be_object(self.types.variable(*variable));
                    let shared = self.given_again.contains(variable);
                    from_around.contains(variable) && !is_object && shared
                });
                for &variable in taken {
                    let Some(at) = names.captured_at(closure, variable) else {
                        continue;
                    };
                    let what = "keeping a function that shares a variable that is no object with the code around it";
                    diagnostics.push(Diagnostic::not_built(self.tree.expr_span(at), what));
                }
            }
        }
        diagnostics
    }

    // concurrency #B
    pub(super) fn gives_new_value(
        &self,
        function: FunctionId,
        variable: VariableId,
    ) -> Option<ExprId> {
        let flows = self.flows.functions.iter();
        let mut steps = flows
            .filter(|(of, _)| *of == function)
            .flat_map(|(_, flow)| flow.blocks.iter().flat_map(|block| &block.steps));
        steps.find_map(|step| match step {
            Step::Set {
                variable: set,
                at: Some(at),
            } if *set == variable => Some(*at),
            _ => None,
        })
    }

    // concurrency #two-ways-for-tasks-to-exchange-data
    pub(super) fn changed_through_read(&self) -> Vec<Diagnostic> {
        let reads = self
            .types
            .shared_calls()
            .iter()
            .filter(|call| !call.changes);
        let changed = reads.filter_map(|call| self.flows.changes((call.function, 0)));
        let reported = changed.map(|done| {
            Diagnostic::new(
                ErrorName::NotAssignable,
                "a shared object that is reached with `read` cannot be changed".to_owned(),
                done.at,
                "this changes the object".to_owned(),
            )
            .with_help("`update` reaches the object to change it".to_owned())
        });
        reported.collect()
    }

    pub(super) fn is_channel(&self, name: VariableId) -> bool {
        matches!(self.types.variable(name), Type::Channel(_))
    }

    pub(super) fn is_view(&self, name: VariableId) -> bool {
        matches!(self.types.variable(name), Type::View(..))
    }

    pub(super) fn passes_view(&self, at: ExprId) -> bool {
        matches!(self.types.of(at), Type::View(..))
    }

    /// Reports each view that a function uses from around it, where the
    /// function is kept or goes with a task that no `await` waits for:
    /// the function would outlast the array the view is a part of, and a
    /// view holds no count of that array.
    // types #a-part-of-an-array-is-a-view
    pub(super) fn views_kept(&self, names: &Names) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        for flow in self.flows.functions.iter().map(|(_, flow)| flow) {
            let kept = flow.kept.iter().map(|kept| (kept, false));
            let started = flow.started.iter().map(|started| (started, true));
            for (&(at, closure), is_task) in kept.chain(started) {
                for &variable in names.captures(closure) {
                    if !self.is_view(variable) {
                        continue;
                    }
                    let Some(used) = names.captured_at(closure, variable) else {
                        continue;
                    };
                    let declared = flow.blocks.iter().flat_map(|block| &block.steps);
                    let declared = declared.clone().find_map(|step| match step {
                        Step::Named { name, at, .. } if *name == variable => *at,
                        Step::NamedResult { name, at, .. } if *name == variable => Some(*at),
                        _ => None,
                    });
                    diagnostics.push(self.view_kept(names, variable, used, at, is_task, declared));
                }
            }
        }
        diagnostics
    }

    fn view_kept(
        &self,
        names: &Names,
        variable: VariableId,
        used: ExprId,
        at: ExprId,
        is_task: bool,
        declared: Option<ExprId>,
    ) -> Diagnostic {
        let name = self.tree.text(names.variable(variable).name.symbol);
        let (message, label, keeps) = match is_task {
            true => (
                "a view borrows the array it is a part of, and cannot move into a task",
                format!("`{name}` is a view, and the task would keep it"),
                "no `await` stands before this call, so its task keeps what the function uses",
            ),
            false => (
                "a view borrows the array it is a part of, and cannot be kept by a function",
                format!("`{name}` is a view, and the function would keep it"),
                "the function is kept here, past the array",
            ),
        };
        let diagnostic = Diagnostic::new(
            ErrorName::MovedOutOfBorrow,
            message.to_owned(),
            self.tree.expr_span(used),
            label,
        )
        .with_secondary(self.tree.expr_span(at), keeps.to_owned());
        let help = "`.clone()` gives an array of the same elements, which the function keeps";
        match declared {
            Some(declared) => {
                let end = self.tree.expr_span(declared).end;
                let copy = Edit {
                    span: Span::new(end, end),
                    replacement: ".clone()".to_owned(),
                };
                diagnostic.with_fix(format!("{help}: declare `{name}` with it"), vec![copy])
            }
            None => diagnostic.with_help(format!("{help}: use `{name}.clone()` in a `const`")),
        }
    }

    pub(super) fn copied(&self, value: ExprId) -> Option<Vec<Edit>> {
        // A value that may be `null` has no `clone` to call, and nor has
        // a function or a promise.
        let ty = self.types.of(value);
        if matches!(ty, Type::Optional(_) | Type::Function(_) | Type::Promise(_)) {
            return None;
        }
        let span = self.tree.expr_span(value);
        let insert = |at: u32, text: &str| Edit {
            span: Span::new(at, at),
            replacement: text.to_owned(),
        };
        // `u = next.clone()` would copy `next`, not what `u` holds.
        let edits = if matches!(self.tree.expr(value), Expr::Assign { .. }) {
            vec![insert(span.start, "("), insert(span.end, ").clone()")]
        } else {
            vec![insert(span.end, ".clone()")]
        };
        Some(edits)
    }

    pub(super) fn kept_by(&self, to: To) -> Option<Done> {
        match to {
            To::Parameter(function, param) => self.kept(function, param),
            To::Callback(..) => None,
        }
    }

    /// Where the object the argument `at` passes to `to` is changed.
    /// `None` when it is not.
    pub(super) fn changed_by(&self, at: ExprId, to: To) -> Option<Done> {
        self.flows.changed_by(self.tree, at, to)
    }

    pub(super) fn taker(&self, names: &Names, to: To) -> String {
        match to {
            To::Parameter(function, _) => names.function_name(self.tree, function),
            To::Callback(callback, _) => {
                let name = names.variable(callback).name;
                format!("`{}`", self.tree.text(name.symbol))
            }
        }
    }

    pub(super) fn borrowing(&self) -> HashSet<VariableId> {
        let names = self.flows.steps().filter_map(|step| match step {
            Step::Named { name, .. } | Step::NamedResult { name, .. } => Some(*name),
            _ => None,
        });
        names
            .filter(|&name| matches!(self.second_name(name), SecondName::Borrow { .. }))
            .collect()
    }

    pub(super) fn owned_places(&self, path: &Path) -> Vec<Source> {
        let borrows = |name| matches!(self.second_name(name), SecondName::Borrow { .. });
        self.flows.sources(path, borrows)
    }

    pub(super) fn first_places(&self, path: &Path) -> Vec<Source> {
        let is_second_name = |name| !self.named_from(name).is_empty();
        self.flows.sources(path, is_second_name)
    }

    /// Whether `path` names a parameter or a part of one, under any name,
    /// and nothing that `function` owns. Returning it from `function`
    /// returns a borrow.
    /// Whether a `return` of `path` in `function` gives the caller a
    /// borrow: the path names a parameter or a part of one, and the
    /// function is not `async`, whose result outlasts its call.
    // ownership #3, concurrency #A
    pub(super) fn returns_borrow_of(&self, function: FunctionId, path: &Path) -> bool {
        !self.tree.function(function).is_async && self.is_of_parameter(function, path)
    }

    fn is_of_parameter(&self, function: FunctionId, path: &Path) -> bool {
        if self.flows.lent_parameter_in(function, path.root).is_some() {
            return true;
        }
        // An object made for a call is the function's own.
        let mut names = self.names_before(path.root).into_iter();
        if names.any(|name| self.of_made.contains(&name)) {
            return false;
        }
        let sources = self.first_places(path);
        let mut roots = sources.iter().map(|source| source.path.root);
        roots.all(|root| self.flows.lent_parameter_in(function, root).is_some())
    }

    pub(super) fn is_of_made_object(&self, name: VariableId) -> bool {
        self.of_made.contains(&name)
    }

    /// Where `function` keeps the parameter that `path` names, or names
    /// a part of, under any name. `None` when it keeps none of them.
    pub(super) fn kept_parameter_of(&self, function: FunctionId, path: &Path) -> Option<Done> {
        let sources = self.first_places(path);
        let roots = sources.iter().map(|source| source.path.root);
        let mut parameters = roots
            .chain([path.root])
            .filter_map(|root| self.flows.parameter_in(function, root));
        parameters.find_map(|parameter| self.kept.get(&parameter).copied())
    }

    pub(super) fn second_name(&self, name: VariableId) -> SecondName {
        let holds_object = self.types.can_be_object(self.types.variable(name));
        if !holds_object && !self.types.names_entry(name) {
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

    fn named_from(&self, name: VariableId) -> Vec<VariableId> {
        let result_of = self.flows.named_result_of(name);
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

    pub(super) fn borrowed_result_name(&self, variable: VariableId) -> Option<VariableId> {
        let &last = self.names_moved_with(variable).last()?;
        self.flows.named_result_of(last)?;
        // A result that was passed no object to borrow from holds none.
        (!self.named_from(last).is_empty()).then_some(last)
    }
}
