//! Which second names are still in use at each step of a function, and
//! the steps their object is protected from while they are.

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::flow::{By, Call, ClosureUse, Flow, Source, Step, To};
use crate::names::{Names, VariableId};
use crate::path::Path;
use crate::source::Span;
use crate::syntax::{Expr, ExprId, Tree};
use crate::types::{Type, ViewKind};

use super::bits::Bits;
use super::modes::{Modes, SecondName};

/// A `const` that borrows the object it is declared with.
struct Borrow {
    name: VariableId,
    /// The places it can name, each from the variable that owns the
    /// object.
    sources: Vec<Source>,
    /// Whether the code changes the object through it.
    changes: bool,
    /// The expression it is declared with.
    declared_with: ExprId,
    /// The expressions that use it, in the order they are written.
    uses: Vec<ExprId>,
}

/// What a step does to the place it names.
enum Access {
    Read,
    Change,
    GivenNew,
    Move,
    PassedToChange(To, By),
}

struct Checker<'a> {
    tree: &'a Tree,
    names: &'a Names,
    modes: &'a Modes<'a>,
    flow: &'a Flow,
    borrows: Vec<Borrow>,
    number_of: HashMap<VariableId, usize>,
}

/// Every step, in one function, that a second name still in use protects
/// its object from: a change, a move or a new value for what it borrows,
/// and any use of what it borrows to change.
// ownership #5
pub(super) fn protected(tree: &Tree, names: &Names, modes: &Modes, flow: &Flow) -> Vec<Diagnostic> {
    let mut checker = Checker {
        tree,
        names,
        modes,
        flow,
        borrows: Vec::new(),
        number_of: HashMap::new(),
    };
    checker.find_borrows();
    if checker.borrows.is_empty() {
        return Vec::new();
    }
    let in_use_after = checker.in_use_after_blocks(flow);
    let mut diagnostics = Vec::new();
    for (block, in_use) in in_use_after.into_iter().enumerate() {
        let Some(mut in_use) = in_use else {
            continue;
        };
        for step in flow.blocks[block].steps.iter().rev() {
            diagnostics.extend(checker.conflict(step, &in_use));
            checker.before(&mut in_use, step);
        }
    }
    diagnostics.sort_by_key(|diagnostic| diagnostic.primary.span.start);
    diagnostics
}

/// The variable a step reads or changes a place of, with the expression
/// that does it.
fn used_by(step: &Step) -> Option<(&Path, ExprId)> {
    match step {
        Step::Read { path, at }
        | Step::Change { path, at }
        | Step::Take { path, at, .. }
        | Step::Named { path, at, .. }
        | Step::Pass { path, at, .. }
        | Step::Called { path, at, .. } => Some((path, *at)),
        Step::Set { .. } | Step::NamedResult { .. } | Step::Runs { .. } => None,
    }
}

/// Whether one of `places` and one of `sources` are the same place, or
/// one is inside the other.
fn overlap(places: &[Source], sources: &[Source]) -> bool {
    places.iter().any(|place| {
        let shares = |source: &Source| {
            place.path.is_within(&source.path) || source.path.is_within(&place.path)
        };
        sources.iter().any(shares)
    })
}

impl Checker<'_> {
    fn find_borrows(&mut self) {
        let flow = self.flow;
        let steps = || flow.blocks.iter().flat_map(|block| &block.steps);
        for step in steps() {
            let (Step::Named { name, at, .. } | Step::NamedResult { name, at, .. }) = step else {
                continue;
            };
            let SecondName::Borrow { changes } = self.modes.second_name(*name) else {
                continue;
            };
            // types #a-part-of-an-array-is-a-view
            // A `mut` view is there to write through.
            let writes = matches!(
                self.modes.types.variable(*name),
                Type::View(_, ViewKind::Writes)
            );
            self.number_of.insert(*name, self.borrows.len());
            self.borrows.push(Borrow {
                name: *name,
                sources: Vec::new(),
                changes: changes || writes,
                declared_with: *at,
                uses: Vec::new(),
            });
        }
        for number in 0..self.borrows.len() {
            let name = Path::variable(self.borrows[number].name);
            self.borrows[number].sources = self.modes.owned_places(&name);
        }
        for step in steps() {
            if let Some((path, at)) = used_by(step)
                && let Some(&number) = self.number_of.get(&path.root)
            {
                self.borrows[number].uses.push(at);
            }
        }
        for borrow in &mut self.borrows {
            borrow.uses.sort_by_key(|&at| self.tree.expr_span(at).start);
        }
    }

    /// For each block that can run, the borrows still in use when it
    /// ends. A borrow is in use from its declaration to its last use.
    fn in_use_after_blocks(&self, flow: &Flow) -> Vec<Option<Bits>> {
        let count = flow.blocks.len();
        let mut before_blocks: Vec<Vec<usize>> = vec![Vec::new(); count];
        let mut runs = vec![false; count];
        let mut unvisited = vec![0];
        runs[0] = true;
        while let Some(block) = unvisited.pop() {
            for &next in &flow.blocks[block].next {
                before_blocks[next].push(block);
                if !runs[next] {
                    runs[next] = true;
                    unvisited.push(next);
                }
            }
        }

        let none = Bits::new(self.borrows.len());
        let mut in_use_before = vec![none.clone(); count];
        let mut in_use_after = vec![none; count];
        let mut unfinished: Vec<usize> = (0..count).filter(|&block| runs[block]).collect();
        while let Some(block) = unfinished.pop() {
            let mut in_use = in_use_after[block].clone();
            for step in flow.blocks[block].steps.iter().rev() {
                self.before(&mut in_use, step);
            }
            if in_use == in_use_before[block] {
                continue;
            }
            for &before in &before_blocks[block] {
                if in_use_after[before].add_all(&in_use) {
                    unfinished.push(before);
                }
            }
            in_use_before[block] = in_use;
        }
        let in_use_after = in_use_after.into_iter().zip(runs);
        in_use_after
            .map(|(in_use, runs)| runs.then_some(in_use))
            .collect()
    }

    /// Changes `in_use`, the borrows in use after `step`, to those in use
    /// before it.
    fn before(&self, in_use: &mut Bits, step: &Step) {
        if let Step::Set { variable, .. } = step {
            if let Some(&number) = self.number_of.get(variable) {
                in_use.set(number, false);
            }
        } else if let Some((path, _)) = used_by(step)
            && let Some(&number) = self.number_of.get(&path.root)
        {
            in_use.set(number, true);
        }
    }

    /// The place a step does something to, the expression that does it,
    /// and what it does. `None` for a step that does nothing to a place
    /// that had a name before it.
    fn access(&self, step: &Step) -> Option<(Path, ExprId, Access)> {
        let (path, at, access) = match step {
            Step::Set { variable, at } => (Path::variable(*variable), (*at)?, Access::GivenNew),
            Step::NamedResult { .. } | Step::Called { .. } | Step::Runs { .. } => return None,
            Step::Read { path, at } => (path.clone(), *at, Access::Read),
            Step::Change { path, at } => (path.clone(), *at, Access::Change),
            Step::Take { path, at, .. } => {
                let access = if self.modes.passes_object(path, *at) {
                    Access::Move
                } else {
                    Access::Read
                };
                (path.clone(), *at, access)
            }
            Step::Named { name, path, at } => {
                let access = match self.modes.second_name(*name) {
                    SecondName::Owner => Access::Move,
                    SecondName::Copy | SecondName::Apart | SecondName::Borrow { .. } => {
                        Access::Read
                    }
                };
                (path.clone(), *at, access)
            }
            Step::Pass { path, at, to } => {
                // ownership #6
                // A closure that gives a variable a new value does so
                // where it is called.
                let gives_new = match to {
                    To::Parameter(function, param) => self.modes.flows.given_new(*function, *param),
                    To::Callback(..) => false,
                };
                let access = if gives_new {
                    Access::GivenNew
                } else if !self.modes.passes_object(path, *at) {
                    Access::Read
                } else if self.modes.kept_by(*to).is_some() {
                    Access::Move
                } else if let Some(changed) = self.modes.changed_by(*at, *to) {
                    Access::PassedToChange(*to, changed.by)
                } else {
                    Access::Read
                };
                (path.clone(), *at, access)
            }
        };
        Some((path, at, access))
    }

    /// What is wrong with `step` while the borrows `in_use` are in use
    /// after it.
    fn conflict(&self, step: &Step, in_use: &Bits) -> Option<Diagnostic> {
        let (written, at, access) = self.access(step)?;
        let places = self.modes.owned_places(&written);
        // What is done through a second name is done with the leave of
        // the names it is declared from.
        let through = self.modes.names_before(written.root);
        let protected = in_use
            .iter()
            .map(|number| &self.borrows[number])
            .find(|borrow| {
                let allowed = through.contains(&borrow.name);
                // types #a-part-of-an-array-is-a-view
                // A view protects how many elements its array has, and
                // nothing else of it.
                let held = self.modes.types.variable(borrow.name);
                let is_view = matches!(held, Type::View(_, ViewKind::Reads | ViewKind::Picks));
                if is_view && self.keeps_length(&written, at, &access, borrow) {
                    return false;
                }
                // A result with no name is used once, and what is worked
                // out before that may read what it borrows from.
                let exclusive = borrow.changes && !self.names.variable(borrow.name).is_result;
                let harms = exclusive || !matches!(access, Access::Read);
                overlap(&places, &borrow.sources) && !allowed && harms
            })?;
        // Two names for one object in one call are reported as passed
        // twice.
        if matches!(access, Access::PassedToChange(..)) && self.passed_with(at, protected.name) {
            return None;
        }
        Some(self.report(&written, at, &access, protected))
    }

    /// Whether what the step at `at` does to `written` leaves every
    /// array that the view `borrow` can be a part of where it is, with
    /// the elements it has: a read, elements that change places, or a
    /// new value for a place whose old value takes no such array with it.
    // types #a-part-of-an-array-is-a-view
    fn keeps_length(&self, written: &Path, at: ExprId, access: &Access, borrow: &Borrow) -> bool {
        let types = self.modes.types;
        // How far below a place the view is known to be of `written` is:
        // 1 for its elements, more for what an element holds.
        let below = |source: &Source| {
            let known = source.exact && written.is_within(&source.path);
            known.then(|| written.fields.len() - source.path.fields.len())
        };
        let touched = || {
            borrow
                .sources
                .iter()
                .filter(|source| written.is_within(&source.path) || source.path.is_within(written))
        };
        match access {
            Access::Read => true,
            // `reverse` and `sort` move elements and let go of none. The
            // other methods that change an array change its length, which
            // a view of an array that holds it as an element does not see.
            Access::Change if types.effects().contains_key(&at) => match self.tree.expr(at) {
                Expr::Member { name, .. }
                    if matches!(self.tree.text(name.symbol), "reverse" | "sort") =>
                {
                    true
                }
                _ => touched().all(|source| below(source).is_some_and(|depth| depth > 1)),
            },
            Access::Change => {
                // The value that was there is let go of, with every array
                // in it. The elements of the array a view is of are not
                // that array, and neither is what an element holds.
                let is_element = matches!(self.tree.expr(at), Expr::Index { .. });
                let spares = |source: &Source| match below(source) {
                    Some(1) => is_element,
                    Some(depth) => depth > 1,
                    None => false,
                };
                let replaced = self.replaced_by(at);
                let frees_array = replaced == Type::Error || types.holds_array(replaced);
                !frees_array || touched().all(spares)
            }
            // What takes an array as a view cannot change how many
            // elements it has, and gives its elements new values.
            Access::PassedToChange(To::Parameter(function, param), _) => {
                let taken = match types.params(*function).get(*param) {
                    Some(&taken) => taken,
                    None => {
                        let this = self.names.receiver(*function);
                        this.map_or(Type::Error, |this| types.variable(this))
                    }
                };
                let Type::View(array, _) = taken else {
                    return false;
                };
                !types.holds_array(types.element(array))
                    || touched().all(|source| below(source) == Some(0))
            }
            Access::GivenNew | Access::Move | Access::PassedToChange(..) => false,
        }
    }

    /// The type of the value that an assignment to `target` replaces: of
    /// the element or the field it names. [`Type::Error`] where that is
    /// not known.
    fn replaced_by(&self, target: ExprId) -> Type {
        let types = self.modes.types;
        match self.tree.expr(target) {
            Expr::Index { object, .. } => match types.of(*object) {
                Type::Array(array) | Type::View(array, _) => types.element(array),
                _ => Type::Error,
            },
            Expr::Member { object, name, .. } => match types.of(*object) {
                Type::Object(object) => {
                    let mut fields = types.fields(object).iter();
                    let field = fields.find(|field| field.name == name.symbol);
                    field.map_or(Type::Error, |field| field.ty)
                }
                _ => Type::Error,
            },
            _ => Type::Error,
        }
    }

    fn report(&self, written: &Path, at: ExprId, access: &Access, borrow: &Borrow) -> Diagnostic {
        let what = self.path_text(written);
        let name = self.path_text(&Path::variable(borrow.name));
        let sources: Vec<String> = borrow
            .sources
            .iter()
            .map(|source| format!("`{}`", self.path_text(&source.path)))
            .collect();
        let source = match sources.as_slice() {
            [.., last] if sources.len() > 1 => {
                format!("{} and {last}", sources[..sources.len() - 1].join(", "))
            }
            _ => sources.concat(),
        };
        // A name for the result of a call borrows from what the call was
        // passed, and which part is not known here.
        let part_known = matches!(borrow.sources.as_slice(), [source] if source.exact);
        let borrowed = if !part_known {
            format!("from {source}")
        } else if self.modes.owned_places(written) == borrow.sources {
            "it".to_owned()
        } else {
            source.clone()
        };
        let borrows = if part_known {
            "borrows"
        } else {
            "borrows from"
        };
        let (error, message, label) = match access {
            Access::Read => (
                ErrorName::UsedWhileBorrowed,
                format!("`{what}` is used while `{name}` borrows {borrowed} to change it"),
                "used here",
            ),
            // ownership #6
            Access::Change if self.modes.is_function(written) => (
                ErrorName::BorrowedWhileChanged,
                format!(
                    "`{what}` is called, which can change what it holds, while `{name}` borrows {borrowed}"
                ),
                "called here",
            ),
            Access::Change => (
                ErrorName::BorrowedWhileChanged,
                format!("`{what}` is changed while `{name}` borrows {borrowed}"),
                "changed here",
            ),
            Access::GivenNew => (
                ErrorName::BorrowedWhileChanged,
                format!("`{what}` is given a new value while `{name}` borrows {borrowed}"),
                "given a new value here",
            ),
            Access::Move => (
                ErrorName::MovedWhileBorrowed,
                format!("`{what}` is moved while `{name}` borrows {borrowed}"),
                "moved here",
            ),
            Access::PassedToChange(to, by) => {
                let function = self.modes.taker(self.names, *to);
                // ownership #6
                let changes = match by {
                    _ if self.modes.is_function(written) => "which can call it",
                    By::Callback => "which can change it",
                    _ if self.modes.flows.changed_by_passed(at, *to) => {
                        "with a function that changes what it is passed"
                    }
                    By::Code(_) | By::PassingOn | By::Mode => "which changes it",
                };
                let comma = if changes.starts_with("which") {
                    ","
                } else {
                    ""
                };
                // objects #classes
                let is_receiver = match *to {
                    To::Parameter(method, param) => {
                        let this = self.names.receiver_parameter(self.tree, method);
                        this.is_some_and(|(index, _)| index == param)
                    }
                    To::Callback(..) => false,
                };
                if is_receiver {
                    (
                        ErrorName::BorrowedWhileChanged,
                        format!("{function} changes `{what}`, while `{name}` borrows {borrowed}"),
                        "the method is called on it here",
                    )
                } else {
                    (
                        ErrorName::BorrowedWhileChanged,
                        format!(
                            "`{what}` is passed to {function}{comma} {changes}, while `{name}` borrows {borrowed}"
                        ),
                        "passed here",
                    )
                }
            }
        };
        let span = self.tree.expr_span(at);
        let declared = self.tree.expr_span(borrow.declared_with);
        // ownership #6
        let by_closure = self.done_by_closure(written, at, access);
        let (message, label) = match &by_closure {
            Some((closure, does, _)) => {
                let to_change = match access {
                    Access::Read => " to change it",
                    _ => "",
                };
                let message = format!(
                    "`{what}` is {does} by {closure} while `{name}` borrows {borrowed}{to_change}"
                );
                let label = match self.modes.flows.closure_use(at) {
                    Some((_, ClosureUse::Passed(_))) => "passed here",
                    Some((_, ClosureUse::Kept)) => "kept here",
                    Some((_, ClosureUse::Called)) | None => "called here",
                };
                (message, label)
            }
            None => (message, label),
        };
        let mut diagnostic = Diagnostic::new(error, message, span, label.to_owned())
            .with_secondary(declared, format!("`{name}` {borrows} {source} here"));
        if let Some((_, _, (done_at, done))) = by_closure {
            diagnostic = diagnostic.with_secondary(done_at, done);
        }
        let is_result = self.names.variable(borrow.name).is_result;
        // What the same call is passed is read before the call starts.
        let call = self.call_passed(at);
        let apart = |used: &&ExprId| {
            call.is_none_or(|call| call.passed.iter().all(|(_, passed, _)| passed != *used))
        };
        let later = |&&used: &&ExprId| self.tree.expr_span(used).start > span.start;
        let mut uses = borrow.uses.iter().filter(apart);
        let used = uses.clone().find(later).or(uses.next());
        // A result with no name is used where the call stands.
        if let Some(&used) = used.filter(|_| !is_result) {
            let used = self.tree.expr_span(used);
            diagnostic = diagnostic.with_secondary(used, format!("`{name}` is used here"));
        }
        // A copy is no help to a name that is there to change the object,
        // and a value that may be `null` has no `clone` to call.
        let has_clone = !matches!(self.modes.types.of(borrow.declared_with), Type::Optional(_));
        if !borrow.changes && has_clone {
            let edit = Edit {
                span: Span::new(declared.end, declared.end),
                replacement: ".clone()".to_owned(),
            };
            let help = if is_result {
                format!("to keep `{name}` apart from {source}, use a copy of it")
            } else {
                format!("to keep `{name}` apart from {source}, declare it with a copy")
            };
            diagnostic = diagnostic.with_fix(help, vec![edit]);
        } else if matches!(access, Access::Read | Access::Change)
            && let Some(replacement) = self.through(written, at, borrow)
            // The name is a `const`, which is given no new value.
            && !(matches!(access, Access::Change) && replacement == name)
        {
            let edit = Edit { span, replacement };
            let help = format!("to reach it while `{name}` is in use, go through `{name}`");
            diagnostic = diagnostic.with_fix(help, vec![edit]);
        }
        diagnostic
    }

    /// When `at` is a closure where it is called, and `access` is what
    /// the call does to `written`, a variable the closure uses: the
    /// closure's name, what it does as in "changed", and where it does it
    /// with what to write there.
    // ownership #6
    fn done_by_closure(
        &self,
        written: &Path,
        at: ExprId,
        access: &Access,
    ) -> Option<(String, &str, (Span, String))> {
        let closure = self.modes.flows.closure_used(at)?;
        let (_, param) = self.modes.flows.parameter_in(closure, written.root)?;
        let name = self.names.function_name(self.tree, closure);
        let to = To::Parameter(closure, param);
        let done = match access {
            Access::Move => ("moved", "keeps", self.modes.kept(closure, param)?),
            Access::PassedToChange(..) => ("changed", "changes", self.modes.changed_by(at, to)?),
            Access::GivenNew => {
                let given = self.modes.flows.given_new_at(closure, param)?;
                ("given a new value", "replaces", given)
            }
            _ => {
                let used = self.names.captured_at(closure, written.root)?;
                let label = format!("{name} uses `{}` here", self.path_text(written));
                return Some((name, "used", (self.tree.expr_span(used), label)));
            }
        };
        let (does, verb, done) = done;
        let label = done.label(&name, verb);
        Some((name, does, (done.at, label)))
    }

    /// The text that names, through the second name `borrow`, the place
    /// the expression `at` names with `written`. `None` when the place is
    /// not inside what the second name borrows.
    fn through(&self, written: &Path, at: ExprId, borrow: &Borrow) -> Option<String> {
        let places = self.modes.owned_places(written);
        let ([place], [source]) = (places.as_slice(), borrow.sources.as_slice()) else {
            return None;
        };
        let calls = self.modes.types.methods_called();
        let plain = Path::named_by(self.tree, self.names, calls, at).as_ref() == Some(written);
        if !plain || !place.exact || !source.exact || !place.path.is_within(&source.path) {
            return None;
        }
        let fields = place.path.fields[source.path.fields.len()..].to_vec();
        let root = borrow.name;
        Some(self.path_text(&Path { root, fields }))
    }

    /// Whether the call that is passed the argument `at` is passed the
    /// object of the second name `name` as well, or of a name declared
    /// from it.
    fn passed_with(&self, at: ExprId, name: VariableId) -> bool {
        let Some(call) = self.call_passed(at) else {
            return false;
        };
        let mut passed = call.passed.iter();
        passed.any(|(path, passed, _)| {
            self.modes.passes_object(path, *passed)
                && self.modes.names_before(path.root).contains(&name)
        })
    }

    /// The call that is passed the argument `at`.
    fn call_passed(&self, at: ExprId) -> Option<&Call> {
        let is_argument = |call: &&Call| call.passed.iter().any(|&(_, passed, _)| passed == at);
        self.flow.calls.iter().find(is_argument)
    }

    fn path_text(&self, path: &Path) -> String {
        path.text(self.tree, self.names)
    }
}
