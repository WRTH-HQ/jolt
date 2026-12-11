//! Which objects have moved away at each step of a function, the uses
//! that come after a move, and the moves of objects that are only borrowed.

mod promises;

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::names::{Names, VariableId};
use crate::path::Path;
use crate::source::Span;
use crate::syntax::{Expr, ExprId, FunctionId, Tree};

use super::bits::Bits;
use super::modes::{Modes, SecondName};
use crate::flow::{By, ClosureUse, Done, Flow, Step, Taker, To};

/// What to say at a call that starts a task which keeps what it is
/// passed, or what the function it is passed uses.
// concurrency #A
const NOT_AWAITED: &str = "no `await` stands before this call, so its task keeps what it is passed";
const NOT_AWAITED_SPAWN: &str =
    "no `await` stands before this call, so its task keeps what the function uses";

/// A use of an object that can have moved.
#[derive(Debug, Clone, Copy)]
struct Use {
    at: Span,
    /// Whether a move is on every way to the use.
    surely: bool,
    /// Whether the code gets from the move to the use only by a loop
    /// coming round.
    comes_round: bool,
    /// The closure that the use calls, passes to a call or keeps, when
    /// it is one: the closure uses the object itself.
    // ownership #6
    by: Option<(FunctionId, ClosureUse)>,
    /// Whether the use gives the variable a new value, which only a
    /// variable that a kept closure or a task took with its function
    /// cannot be given.
    // ownership #6, concurrency #A
    given: bool,
}

/// A step that moves what a variable holds.
#[derive(Debug)]
struct Site {
    /// The block and the number of the step in it.
    step: (usize, usize),
    path: Path,
    at: ExprId,
    into: Into,
}

/// The error for a parameter that `function` returns at `returned`, as a
/// borrow of what the caller passed, and keeps where `kept` says.
// ownership #3
fn kept_and_returned(
    tree: &Tree,
    names: &Names,
    function: FunctionId,
    kept: Done,
    returned: Span,
) -> Diagnostic {
    let function = names.function_name(tree, function);
    let message =
        format!("{function} returns a part of what it is passed, and keeps that object as well");
    let label = kept.label(&function, "keeps");
    Diagnostic::new(ErrorName::MovedOutOfBorrow, message, kept.at, label)
        .with_secondary(
            returned,
            "returned here as a borrow: the caller still owns it".to_owned(),
        )
        .with_help(
            "keep a copy with `clone`, or write `own` before the parameter and return an object \
             the caller is to own"
                .to_owned(),
        )
}

impl Site {
    /// Whether the move is a variable of a closure going into the task
    /// that a call of the closure starts: the call is where it moves.
    // concurrency #A
    fn is_call_that_starts_task(&self) -> bool {
        matches!(self.into, Into::Task(started) if started == self.at)
    }
}

#[derive(Debug)]
enum Into {
    Place(Path),
    /// A `const` declared with the object, and where the object moves on
    /// from it.
    Name(VariableId, Span),
    Object,
    Array,
    Caller,
    Function(FunctionId, Done),
    /// A closure that is kept, and takes each variable it uses.
    // ownership #6
    Closure(FunctionId),
    /// A task that a call starts with no `await` before it. The call
    /// names this.
    // concurrency #A
    Task(ExprId),
    /// An `await`, which uses up its promise.
    Await,
}

/// What can have moved before a step.
#[derive(Debug, Clone, PartialEq)]
struct State {
    /// The sites that can have run, with no new value given since.
    reached_by: Bits,
    /// The variables that a move is on every way to the step for.
    surely_moved: Bits,
}

struct Tracker<'a> {
    tree: &'a Tree,
    names: &'a Names,
    /// The moves of the function, in the order they are written.
    sites: Vec<Site>,
    /// The site of each step that moves, by block and step.
    site_of: HashMap<(usize, usize), usize>,
    /// The sites that move each variable, which are numbered one after
    /// the other, and the variable's place in `surely_moved`.
    moves_of: HashMap<VariableId, (usize, Range<usize>)>,
    /// The call each argument that names an object is passed in.
    call_of: HashMap<ExprId, usize>,
    /// The steps that would move an object borrowed from the result of a
    /// call.
    out_of_borrow: Vec<Site>,
    /// What the function does that is not compiled yet.
    not_built: Vec<Diagnostic>,
    /// Each function passed where it can be called more than once, that
    /// moves a variable away.
    // ownership #6
    run_again: Vec<Diagnostic>,
}

/// A function that is passed where it can be called more than once.
// ownership #6
struct Runs {
    /// The argument that passes the function.
    passed: ExprId,
    function: FunctionId,
    /// The function it is passed to.
    taker: FunctionId,
    /// Where that one can call it for a second time.
    again: ExprId,
}

/// The report of a function that keeps `path`, which is a variable it uses
/// from around it, and is passed where it can be called more than once:
/// the second call would use what the first moved.
// ownership #6
fn moved_by_each_run(
    tree: &Tree,
    names: &Names,
    modes: &Modes,
    path: &Path,
    runs: Runs,
    kept: Done,
) -> Diagnostic {
    let name = path.text(tree, names);
    let function = names.function_name(tree, runs.function);
    let taker = names.function_name(tree, runs.taker);
    let mut diagnostic = Diagnostic::new(
        ErrorName::UsedAfterMove,
        format!(
            "{function} keeps `{name}`, so it can run once, and {taker} can call it more than once"
        ),
        tree.expr_span(runs.passed),
        "passed here".to_owned(),
    )
    .with_secondary(kept.at, kept.label(&function, "keeps"))
    .with_secondary(
        tree.expr_span(runs.again),
        format!("{taker} can call it again here"),
    );
    if let By::Code(value) = kept.by
        && let Some(edits) = modes.copied(value)
    {
        let help = format!("to keep `{name}`, have {function} keep a copy of it");
        diagnostic = diagnostic.with_fix(help, edits);
    }
    diagnostic
}

/// Every use, in one function, of an object that has moved away, and every
/// move of an object that a name only borrows from the result of a call.
// ownership #2, ownership #3
pub(super) fn wrong_moves(
    tree: &Tree,
    names: &Names,
    modes: &Modes,
    (function, flow): (FunctionId, &Flow),
) -> Vec<Diagnostic> {
    let mut tracker = Tracker::new(tree, names, modes, (function, flow));
    let mut diagnostics = std::mem::take(&mut tracker.not_built);
    diagnostics.append(&mut tracker.run_again);
    diagnostics.extend(tracker.moved_out_of_borrow(modes, flow));
    diagnostics.extend(tracker.used_after_move(modes, flow));
    diagnostics.extend(tracker.promises_not_used(modes, (function, flow)));
    diagnostics
}

/// For each block, its place in an order that has a block after the
/// blocks that lead to it, as far as the loops allow.
fn ranks(flow: &Flow) -> Vec<usize> {
    let mut ranks = vec![usize::MAX; flow.blocks.len()];
    let mut seen = vec![false; flow.blocks.len()];
    let mut finished = Vec::new();
    let mut walk = vec![(0, 0)];
    seen[0] = true;
    while let Some((block, tried)) = walk.pop() {
        let Some(&next) = flow.blocks[block].next.get(tried) else {
            finished.push(block);
            continue;
        };
        walk.push((block, tried + 1));
        if !seen[next] {
            seen[next] = true;
            walk.push((next, 0));
        }
    }
    for (rank, block) in finished.into_iter().rev().enumerate() {
        ranks[block] = rank;
    }
    ranks
}

/// Adds what `from` knows to what is known before a block. Returns whether
/// that changed it.
fn joined(before: &mut Option<State>, from: &State) -> bool {
    let Some(before) = before else {
        *before = Some(from.clone());
        return true;
    };
    let mut changed = false;
    for (known, &new) in before.reached_by.0.iter_mut().zip(&from.reached_by.0) {
        changed |= *known | new != *known;
        *known |= new;
    }
    for (known, &new) in before.surely_moved.0.iter_mut().zip(&from.surely_moved.0) {
        changed |= *known & new != *known;
        *known &= new;
    }
    changed
}

impl<'a> Tracker<'a> {
    fn new(
        tree: &'a Tree,
        names: &'a Names,
        modes: &Modes<'a>,
        (function, flow): (FunctionId, &Flow),
    ) -> Self {
        let (mut sites, mut out_of_borrow, mut not_built) = (Vec::new(), Vec::new(), Vec::new());
        let mut run_again = Vec::new();
        for (block, steps) in flow.blocks.iter().enumerate() {
            for (index, step) in steps.steps.iter().enumerate() {
                let (path, at, into) = match step {
                    Step::Set { .. }
                    | Step::Read { .. }
                    | Step::Change { .. }
                    | Step::NamedResult { .. }
                    | Step::Called { .. }
                    | Step::Runs { .. } => continue,
                    Step::Take { path, at, into }
                        if !modes.passes_object(path, *at)
                            && !modes.taken_with_function(path.root, *at, into) =>
                    {
                        continue;
                    }
                    Step::Pass { path, at, .. } if !modes.passes_object(path, *at) => continue,
                    // ownership #3
                    Step::Take {
                        path,
                        at,
                        into: Taker::Return,
                    } if modes.returns_borrow_of(function, path) => {
                        if let Some(kept) = modes.kept_parameter_of(function, path) {
                            let returned = tree.expr_span(*at);
                            not_built
                                .push(kept_and_returned(tree, names, function, kept, returned));
                        }
                        continue;
                    }
                    Step::Named { name, path, at } => {
                        if modes.second_name(*name) != SecondName::Owner {
                            continue;
                        }
                        // types #a-part-of-an-array-is-a-view
                        // A view never takes its array over: keeping one
                        // is reported as that.
                        if modes.is_view(*name) {
                            continue;
                        }
                        let Some(moved_on) = modes.moved_on(*name) else {
                            continue;
                        };
                        (path, *at, Into::Name(*name, moved_on))
                    }
                    Step::Take { path, at, into } => {
                        let into = match into {
                            Taker::Place(place) => Into::Place(place.clone()),
                            Taker::Object | Taker::Result => Into::Object,
                            Taker::Array => Into::Array,
                            Taker::Return => Into::Caller,
                            Taker::Closure(closure) => Into::Closure(*closure),
                            Taker::Task { started } => Into::Task(*started),
                            Taker::Await => Into::Await,
                        };
                        (path, *at, into)
                    }
                    Step::Pass { path, at, to } => {
                        let (To::Parameter(function, _), Some(kept)) = (*to, modes.kept_by(*to))
                        else {
                            continue;
                        };
                        // types #a-part-of-an-array-is-a-view
                        if modes.passes_view(*at) {
                            continue;
                        }
                        // ownership #6
                        // A function that moves a variable away runs once.
                        let taker = modes.flows.passed_for(*at);
                        let again =
                            taker.and_then(|taker| Some((taker, modes.flows.run_again(taker)?)));
                        if let Some(((taker, _), again)) = again {
                            let runs = Runs {
                                passed: *at,
                                function,
                                taker,
                                again,
                            };
                            run_again.push(moved_by_each_run(tree, names, modes, path, runs, kept));
                            continue;
                        }
                        (path, *at, Into::Function(function, kept))
                    }
                };
                let (step, path) = ((block, index), path.clone());
                let site = Site {
                    step,
                    path,
                    at,
                    into,
                };
                // ownership #3
                if modes.borrowed_result_name(site.path.root).is_some() {
                    out_of_borrow.push(site);
                } else {
                    sites.push(site);
                }
            }
        }
        // The moves of one variable follow each other, in the order they
        // are written.
        sites.sort_by_key(|site| tree.expr_span(site.at).start);
        let mut order = HashMap::new();
        for site in &sites {
            let variables = order.len();
            order.entry(site.path.root).or_insert(variables);
        }
        sites.sort_by_key(|site| order[&site.path.root]);
        let mut site_of = HashMap::new();
        let mut moves_of: HashMap<VariableId, (usize, Range<usize>)> = HashMap::new();
        for (index, site) in sites.iter().enumerate() {
            site_of.insert(site.step, index);
            let place = order[&site.path.root];
            let (_, moves) = moves_of
                .entry(site.path.root)
                .or_insert((place, index..index));
            moves.end = index + 1;
        }
        let mut call_of = HashMap::new();
        for (index, call) in flow.calls.iter().enumerate() {
            call_of.extend(call.passed.iter().map(|&(_, at, _)| (at, index)));
        }
        Self {
            tree,
            names,
            sites,
            site_of,
            moves_of,
            call_of,
            out_of_borrow,
            not_built,
            run_again,
        }
    }

    /// Every use of an object that has moved away.
    fn used_after_move(&self, modes: &Modes, flow: &Flow) -> Vec<Diagnostic> {
        if self.sites.is_empty() {
            return Vec::new();
        }
        let ranks = ranks(flow);
        let mut before: Vec<Option<State>> = vec![None; flow.blocks.len()];
        before[0] = Some(State {
            reached_by: Bits::new(self.sites.len()),
            surely_moved: Bits::new(self.moves_of.len()),
        });
        // A block waits until the blocks before it are done, so that code with
        // no loop is gone through once.
        let mut unfinished = BTreeSet::from([(ranks[0], 0)]);
        while let Some((_, block)) = unfinished.pop_first() {
            let mut state = before[block].clone().expect("a block waits with its state");
            for step in 0..flow.blocks[block].steps.len() {
                self.after(&mut state, flow, block, step);
            }
            for &next in &flow.blocks[block].next {
                if joined(&mut before[next], &state) {
                    unfinished.insert((ranks[next], next));
                }
            }
        }

        // The use reported for a move is the first one in the file.
        let mut first_uses: HashMap<usize, Use> = HashMap::new();
        for (block, state) in before.into_iter().enumerate() {
            let Some(mut state) = state else {
                continue;
            };
            for (index, step) in flow.blocks[block].steps.iter().enumerate() {
                let moved = match step {
                    Step::Read { path, at }
                    | Step::Change { path, at }
                    | Step::Take { path, at, .. }
                    | Step::Named { path, at, .. }
                    | Step::Pass { path, at, .. } => self.moved(&state, path.root).zip(Some(*at)),
                    // A function that borrows what it is passed uses it when
                    // the call starts, after every argument is worked out.
                    Step::Called { path, at, to }
                        if modes.passes_object(path, *at) && modes.kept_by(*to).is_none() =>
                    {
                        let moved = self.moved_outside_call(&state, path.root, *at);
                        moved.zip(Some(*at))
                    }
                    // concurrency #A
                    Step::Set {
                        variable,
                        at: Some(at),
                    } if !flow.next_round.contains(at) => {
                        let moved = self.moved(&state, *variable);
                        let taken =
                            moved.filter(|&(site, _)| self.is_taken_with_function(modes, site));
                        taken.zip(Some(*at))
                    }
                    Step::Set { .. }
                    | Step::NamedResult { .. }
                    | Step::Called { .. }
                    | Step::Runs { .. } => None,
                };
                let given = matches!(step, Step::Set { .. });
                if let Some(((site, surely), at)) = moved {
                    let (moved_in, moved_at) = self.sites[site].step;
                    let comes_round =
                        ranks[moved_in] > ranks[block] || (moved_in == block && moved_at >= index);
                    let by = modes.flows.closure_use(at);
                    let at = self.tree.expr_span(at);
                    let found = Use {
                        at,
                        surely,
                        comes_round,
                        by,
                        given,
                    };
                    let first = first_uses.entry(site).or_insert(found);
                    if at.start < first.at.start {
                        *first = found;
                    }
                }
                self.after(&mut state, flow, block, index);
            }
        }
        let mut first_uses: Vec<(usize, Use)> = first_uses.into_iter().collect();
        first_uses.sort_by_key(|&(site, _)| site);
        let uses = first_uses.into_iter();
        uses.map(|(site, used)| self.used_after(modes, site, used))
            .collect()
    }

    /// Every step that would move an object that a name only borrows from
    /// the result of a call. One is reported for each such name.
    // ownership #3
    fn moved_out_of_borrow(&self, modes: &Modes, flow: &Flow) -> Vec<Diagnostic> {
        let mut first_moves: HashMap<VariableId, &Site> = HashMap::new();
        for site in &self.out_of_borrow {
            let Some(result) = modes.borrowed_result_name(site.path.root) else {
                continue;
            };
            let first = first_moves.entry(result).or_insert(site);
            if self.tree.expr_span(site.at).start < self.tree.expr_span(first.at).start {
                *first = site;
            }
        }
        let mut first_moves: Vec<(VariableId, &Site)> = first_moves.into_iter().collect();
        first_moves.sort_by_key(|(_, site)| self.tree.expr_span(site.at).start);
        let steps = || flow.blocks.iter().flat_map(|block| &block.steps);
        let moves = first_moves.into_iter().map(|(result, moved)| {
            let name = self.path_text(&Path::variable(moved.path.root));
            let sources = modes.first_places(&Path::variable(result));
            let mut sources: Vec<String> = sources
                .iter()
                .map(|source| format!("`{}`", self.path_text(&source.path)))
                .collect();
            if modes.is_of_made_object(result) {
                sources.push("an object made for the call".to_owned());
            }
            let from = match sources.as_slice() {
                [.., last] if sources.len() > 1 => {
                    format!("{} and {last}", sources[..sources.len() - 1].join(", "))
                }
                _ => sources.concat(),
            };
            let moved_at = self.tree.expr_span(moved.at);
            let mut would_move = format!(
                "this would move it {}",
                self.destination(modes, &moved.into)
            );
            if moved.is_call_that_starts_task() {
                would_move.push_str(", which no `await` waits for here");
            }
            let mut diagnostic = Diagnostic::new(
                ErrorName::MovedOutOfBorrow,
                format!("`{name}` is borrowed from {from}, and a borrowed object cannot be kept"),
                moved_at,
                would_move,
            );
            let declared = steps().find_map(|step| match step {
                Step::NamedResult { name, at, .. } if *name == result => Some(*at),
                _ => None,
            });
            let declared = declared.map(|declared| self.tree.expr_span(declared));
            if let Some(declared) = declared.filter(|&declared| declared != moved_at) {
                let result = self.path_text(&Path::variable(result));
                diagnostic = diagnostic
                    .with_secondary(declared, format!("`{result}` borrows from {from} here"));
            }
            match &moved.into {
                Into::Function(function, kept) => {
                    let function = self.function_name(*function);
                    let keeps = kept.label(&function, "keeps");
                    diagnostic = diagnostic.with_secondary(kept.at, keeps);
                }
                Into::Name(_, moved_on) if *moved_on == moved_at => {}
                Into::Name(to, moved_on) => {
                    let to = self.path_text(&Path::variable(*to));
                    let owns = format!("`{to}` moves here, so it owns the object");
                    diagnostic = diagnostic.with_secondary(*moved_on, owns);
                }
                Into::Task(started) => {
                    diagnostic = self.with_task_start(modes, diagnostic, moved.at, *started);
                }
                Into::Place(_)
                | Into::Object
                | Into::Array
                | Into::Caller
                | Into::Closure(_)
                | Into::Await => {}
            }
            if let Some((closure, edits)) = self.copy_in_place(modes, moved) {
                let help = match closure {
                    Some(closure) => format!("have {closure} keep a copy of it"),
                    None => "keep a copy of it".to_owned(),
                };
                diagnostic = diagnostic.with_fix(help, edits);
            }
            diagnostic
        });
        moves.collect()
    }

    /// The edits that make `moved` move a copy. When the call of a closure
    /// moves a variable the closure uses, the copy is made where the
    /// closure keeps it, and the closure's name is given. `None` where no
    /// `clone` can be written.
    fn copy_in_place(&self, modes: &Modes, moved: &Site) -> Option<(Option<String>, Vec<Edit>)> {
        // ownership #6
        let (closure, value) = match (modes.flows.closure_used(moved.at), &moved.into) {
            (None, _) => (None, moved.at),
            (Some(closure), Into::Function(_, kept)) => match kept.by {
                // A function that keeps the variable in turn has no
                // place to write a copy at.
                By::Code(value) if modes.flows.closure_used(value).is_some() => return None,
                By::Code(value) => (Some(self.function_name(closure)), value),
                By::PassingOn | By::Mode | By::Callback => return None,
            },
            (Some(_), _) => return None,
        };
        let edits = modes.copied(value)?;
        Some((closure, edits))
    }

    /// Where a move goes, as a message says it: "into `cache.latest`".
    fn destination(&self, modes: &Modes, into: &Into) -> String {
        match into {
            // concurrency #two-ways-for-tasks-to-exchange-data
            Into::Place(place) if modes.is_channel(place.root) => {
                let channel = self.path_text(&Path::variable(place.root));
                format!("into the channel `{channel}`")
            }
            Into::Place(place) => format!("into `{}`", self.path_text(place)),
            Into::Name(to, _) => format!("into `{}`", self.path_text(&Path::variable(*to))),
            Into::Object => "into a new object".to_owned(),
            Into::Array => "into a new array".to_owned(),
            Into::Caller => "to the caller".to_owned(),
            Into::Function(function, _) | Into::Closure(function) => {
                format!("into {}", self.function_name(*function))
            }
            Into::Task(started) => match self.tree.expr(*started) {
                Expr::Name(starter) => {
                    format!("into the task that `{}` starts", self.tree.text(*starter))
                }
                _ => "into the task that starts here".to_owned(),
            },
            Into::Await => "into an `await`".to_owned(),
        }
    }

    /// `diagnostic` with the call that starts a task, which names
    /// `started`, shown as what makes `moved` a move.
    // concurrency #A
    fn with_task_start(
        &self,
        modes: &Modes,
        diagnostic: Diagnostic,
        moved: ExprId,
        started: ExprId,
    ) -> Diagnostic {
        // The call of a closure is where its variables move, and the
        // label there says both.
        if moved == started {
            return diagnostic;
        }
        let label = match modes.flows.closure_used(moved) {
            Some(_) => NOT_AWAITED_SPAWN,
            None => NOT_AWAITED,
        };
        diagnostic.with_secondary(self.tree.expr_span(started), label.to_owned())
    }

    /// Whether the move number `site` is a variable going into a kept
    /// closure or a task with the function that uses it: the variable is
    /// that function's from there, where an object that is passed leaves
    /// its variable free.
    // ownership #6, concurrency #A
    fn is_taken_with_function(&self, modes: &Modes, site: usize) -> bool {
        let moved = &self.sites[site];
        let keeps = matches!(moved.into, Into::Task(_) | Into::Closure(_));
        keeps && modes.flows.closure_used(moved.at).is_some()
    }

    /// The first move in the file that can have taken what `variable`
    /// holds, and whether a move is on every way here.
    fn moved(&self, state: &State, variable: VariableId) -> Option<(usize, bool)> {
        let (place, moves) = self.moves_of.get(&variable)?;
        let site = state.reached_by.first_in(moves.clone())?;
        Some((site, state.surely_moved.has(*place)))
    }

    /// As `moved`, for the argument `passed` when its call starts. A move
    /// into the function by another argument of the call is left out: what
    /// one call may be passed together is the rule for passing twice.
    // ownership #5
    fn moved_outside_call(
        &self,
        state: &State,
        variable: VariableId,
        passed: ExprId,
    ) -> Option<(usize, bool)> {
        let (place, moves) = self.moves_of.get(&variable)?;
        let call = self.call_of.get(&passed);
        let mut rest = moves.clone();
        while let Some(site) = state.reached_by.first_in(rest.clone()) {
            let moved = &self.sites[site];
            let in_call =
                matches!(moved.into, Into::Function(..)) && self.call_of.get(&moved.at) == call;
            if !in_call {
                return Some((site, state.surely_moved.has(*place)));
            }
            rest.start = site + 1;
        }
        None
    }

    /// Changes `state` to what holds after a step.
    fn after(&self, state: &mut State, flow: &Flow, block: usize, step: usize) {
        if let Step::Set { variable, .. } = &flow.blocks[block].steps[step] {
            if let Some((place, moves)) = self.moves_of.get(variable) {
                state.reached_by.clear(moves.clone());
                state.surely_moved.set(*place, false);
            }
            return;
        }
        let Some(&site) = self.site_of.get(&(block, step)) else {
            return;
        };
        let variable = self.sites[site].path.root;
        // A second move of an object is a use after the first.
        if self.moved(state, variable).is_none() {
            state.reached_by.set(site, true);
            state.surely_moved.set(self.moves_of[&variable].0, true);
        }
    }

    fn used_after(&self, modes: &Modes, site: usize, used: Use) -> Diagnostic {
        let Use {
            at,
            surely,
            comes_round,
            by,
            given,
        } = used;
        let moved = &self.sites[site];
        let moved_at = self.tree.expr_span(moved.at);
        let name = self.path_text(&Path::variable(moved.path.root));
        let gone = self.path_text(&moved.path);
        let whole = moved.path.fields.is_empty();
        let into = self.destination(modes, &moved.into);
        let awaited = matches!(moved.into, Into::Await);
        let message = match (whole, surely) {
            // concurrency #tasks-cannot-outlive-their-owner
            (_, true) if awaited => format!("`{name}` is used after it was awaited"),
            (_, false) if awaited => format!("`{name}` is used where it may have been awaited"),
            (_, true) if given => format!("`{name}` is given a new value after it moved {into}"),
            (_, false) if given => {
                format!("`{name}` is given a new value where it may have moved {into}")
            }
            (true, true) => format!("`{name}` is used after it moved {into}"),
            (true, false) => format!("`{name}` is used where it may have moved {into}"),
            (false, true) => format!("`{name}` is used after `{gone}` moved {into}"),
            (false, false) => format!("`{name}` is used where `{gone}` may have moved {into}"),
        };
        let when = if comes_round {
            ", and the loop comes round to the use"
        } else if moved_at.start >= at.start {
            ", before the use"
        } else if surely {
            ""
        } else {
            ", on one way to the use"
        };
        // ownership #1
        let wider = match &moved.into {
            Into::Name(to, moved_on) if *moved_on == moved_at => Some(*to),
            _ => None,
        };
        let moves = if awaited {
            format!("`{name}` is awaited here{when}")
        } else if let Some(to) = wider {
            let to = self.path_text(&Path::variable(to));
            format!("`{name}` moves here{when}: `{to}` has a wider type, so it owns the object")
        } else if moved.is_call_that_starts_task() {
            format!("no `await` stands before this call, so `{name}` moves into its task{when}")
        } else if whole {
            format!("`{name}` moves here{when}")
        } else {
            format!("this uses up `{name}`{when}")
        };
        let label = match (by.map(|(_, used)| used), surely) {
            (None, true) if given => "given a new value after the move",
            (None, false) if given => "given a new value here",
            (None, true) if awaited => "used after the `await`",
            (None, true) => "used after the move",
            (None, false) => "used here",
            (Some(ClosureUse::Called), true) => "called after the move",
            (Some(ClosureUse::Called), false) => "called here",
            (Some(ClosureUse::Passed(_)), true) => "passed after the move",
            (Some(ClosureUse::Passed(_)), false) => "passed here",
            (Some(ClosureUse::Kept), true) => "kept after the move",
            (Some(ClosureUse::Kept), false) => "kept here",
        };
        let label = label.to_owned();
        let mut diagnostic = Diagnostic::new(ErrorName::UsedAfterMove, message, at, label)
            .with_secondary(moved_at, moves);
        // ownership #6
        let by = by.map(|(by, _)| by);
        let uses = by.zip(by.and_then(|by| self.names.captured_at(by, moved.path.root)));
        let kept_at = match &moved.into {
            Into::Function(_, kept) => Some(kept.at),
            _ => None,
        };
        if let Some((closure, uses)) = uses
            && Some(self.tree.expr_span(uses)) != kept_at
        {
            let closure = self.function_name(closure);
            let uses_it = format!("{closure} uses `{name}` here");
            diagnostic = diagnostic.with_secondary(self.tree.expr_span(uses), uses_it);
        }
        if let Some((closure, edits)) = self.copy_in_place(modes, moved) {
            let copied = if whole { "it" } else { &format!("`{gone}`") };
            let help = match closure {
                Some(closure) => format!("to keep `{name}`, have {closure} keep a copy of it"),
                None => format!("to keep `{name}`, move a copy of {copied}"),
            };
            diagnostic = diagnostic.with_fix(help, edits);
        }
        let (function, kept) = match &moved.into {
            Into::Function(function, kept) => (function, kept),
            Into::Name(..) if wider.is_some() => return diagnostic,
            Into::Name(to, moved_on) => {
                let to = self.path_text(&Path::variable(*to));
                let owns = format!("`{to}` moves here, so it owns the object");
                return diagnostic.with_secondary(*moved_on, owns);
            }
            Into::Task(started) => {
                let diagnostic = self.with_task_start(modes, diagnostic, moved.at, *started);
                if given {
                    let help = format!(
                        "the task's function uses the variable `{name}`, so the variable is the \
                         task's from here: give the new value to another variable"
                    );
                    return diagnostic.with_help(help);
                }
                // A number or a string is the task's own once the task
                // or the code after it can give it a new value.
                if modes.passes_object(&moved.path, moved.at) {
                    return diagnostic;
                }
                let help = format!(
                    "the task has its own `{name}` from here: have it return the value, or keep a \
                     copy in a `const` before the task starts"
                );
                return diagnostic.with_help(help);
            }
            Into::Await => {
                let help = "an `await` gives what the task gives once; keep that in a variable";
                return diagnostic.with_help(help.to_owned());
            }
            // ownership #6
            Into::Closure(_) if given => {
                let help = format!(
                    "the function that is kept uses the variable `{name}`, so the variable is \
                     its own from here: give the new value to another variable"
                );
                return diagnostic.with_help(help);
            }
            Into::Closure(_) if !modes.passes_object(&moved.path, moved.at) => {
                let help = format!(
                    "the function that is kept has its own `{name}` from here: have a call of \
                     it return the value, or keep a copy in a `const` before the function is kept"
                );
                return diagnostic.with_help(help);
            }
            Into::Place(_) | Into::Object | Into::Array | Into::Caller | Into::Closure(_) => {
                return diagnostic;
            }
        };
        let function = self.function_name(*function);
        diagnostic.with_secondary(kept.at, kept.label(&function, "keeps"))
    }

    fn function_name(&self, function: FunctionId) -> String {
        self.names.function_name(self.tree, function)
    }

    fn path_text(&self, path: &Path) -> String {
        path.text(self.tree, self.names)
    }
}
