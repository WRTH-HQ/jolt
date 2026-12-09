//! Which objects have moved away at each step of a function, the uses
//! that come after a move, and the moves of objects that are only borrowed.

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::names::{Names, VariableId};
use crate::path::Path;
use crate::source::Span;
use crate::syntax::{Expr, ExprId, FunctionId, Tree};
use crate::types::{Type, Types};

use super::bits::Bits;
use super::modes::{Modes, SecondName};
use crate::flow::{By, Done, Flow, Step, Taker};

/// A use of an object that can have moved.
#[derive(Debug, Clone, Copy)]
struct Use {
    at: Span,
    /// Whether a move is on every way to the use.
    surely: bool,
    /// Whether the code gets from the move to the use only by a loop
    /// coming round.
    comes_round: bool,
    /// The closure whose call is the use, when it is one: the closure
    /// uses the object itself.
    // ownership #6
    by: Option<FunctionId>,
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

#[derive(Debug)]
enum Into {
    Place(Path),
    /// A `const` declared with the object, and where the object moves on
    /// from it.
    Name(VariableId, Span),
    Object,
    Caller,
    Function(FunctionId, Done),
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
    types: &'a Types,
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
    diagnostics.extend(tracker.moved_out_of_borrow(modes, flow));
    diagnostics.extend(tracker.used_after_move(modes, flow));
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
        for (block, steps) in flow.blocks.iter().enumerate() {
            for (index, step) in steps.steps.iter().enumerate() {
                let (path, at, into) = match step {
                    Step::Set { .. }
                    | Step::Read { .. }
                    | Step::Change { .. }
                    | Step::NamedResult { .. }
                    | Step::Called { .. } => continue,
                    Step::Take { at, .. } if !modes.moves(*at) => continue,
                    Step::Pass { path, at, .. } if !modes.passes_object(path, *at) => continue,
                    // ownership #3
                    Step::Take {
                        path,
                        at,
                        into: Taker::Return,
                    } if modes.is_of_parameter(function, path) => {
                        if modes.is_of_kept_parameter(function, path) {
                            let what = "returning a parameter that the function also keeps";
                            not_built.push(Diagnostic::not_built(tree.expr_span(*at), what));
                        }
                        continue;
                    }
                    Step::Named { name, path, at } => {
                        if modes.second_name(*name) != SecondName::Owner {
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
                            Taker::Object => Into::Object,
                            Taker::Return => Into::Caller,
                        };
                        (path, *at, into)
                    }
                    Step::Pass {
                        path,
                        at,
                        function,
                        param,
                    } => {
                        let Some(kept) = modes.kept(*function, *param) else {
                            continue;
                        };
                        (path, *at, Into::Function(*function, kept))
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
            types: modes.types,
            sites,
            site_of,
            moves_of,
            call_of,
            out_of_borrow,
            not_built,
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
                    Step::Called {
                        path,
                        at,
                        function,
                        param,
                    } if modes.passes_object(path, *at)
                        && modes.kept(*function, *param).is_none() =>
                    {
                        let moved = self.moved_outside_call(&state, path.root, *at);
                        moved.zip(Some(*at))
                    }
                    Step::Set { .. } | Step::NamedResult { .. } | Step::Called { .. } => None,
                };
                if let Some(((site, surely), at)) = moved {
                    let (moved_in, moved_at) = self.sites[site].step;
                    let comes_round =
                        ranks[moved_in] > ranks[block] || (moved_in == block && moved_at >= index);
                    let by = self.names.closure_called(at);
                    let at = self.tree.expr_span(at);
                    let found = Use {
                        at,
                        surely,
                        comes_round,
                        by,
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
        uses.map(|(site, used)| self.used_after(site, used))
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
            let sources: Vec<String> = sources
                .iter()
                .map(|source| format!("`{}`", self.path_text(&source.path)))
                .collect();
            let from = match sources.as_slice() {
                [.., last] if sources.len() > 1 => {
                    format!("{} and {last}", sources[..sources.len() - 1].join(", "))
                }
                _ => sources.concat(),
            };
            let moved_at = self.tree.expr_span(moved.at);
            let mut diagnostic = Diagnostic::new(
                ErrorName::MovedOutOfBorrow,
                format!("`{name}` is borrowed from {from}, and a borrowed object cannot be kept"),
                moved_at,
                format!("this would move it {}", self.destination(&moved.into)),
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
                    let keeps = kept.label(function, "keeps");
                    diagnostic = diagnostic.with_secondary(kept.at, keeps);
                }
                Into::Name(to, moved_on) => {
                    let to = self.path_text(&Path::variable(*to));
                    let owns = format!("`{to}` moves here, so it owns the object");
                    diagnostic = diagnostic.with_secondary(*moved_on, owns);
                }
                Into::Place(_) | Into::Object | Into::Caller => {}
            }
            if let Some((closure, edits)) = self.copy_in_place(moved) {
                let help = match closure {
                    Some(closure) => format!("have `{closure}` keep a copy of it"),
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
    fn copy_in_place(&self, moved: &Site) -> Option<(Option<&str>, Vec<Edit>)> {
        // ownership #6
        let (closure, value) = match (self.names.closure_called(moved.at), &moved.into) {
            (None, _) => (None, moved.at),
            (Some(closure), Into::Function(_, kept)) => match kept.by {
                By::Code(value) => (Some(self.function_name(closure)), value),
                By::PassingOn | By::Mode => return None,
            },
            (Some(_), _) => return None,
        };
        // A value that may be `null` has no `clone` to call.
        if matches!(self.types.of(value), Type::Optional(_)) {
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
        Some((closure, edits))
    }

    /// Where a move goes, as a message says it: "into `cache.latest`".
    fn destination(&self, into: &Into) -> String {
        match into {
            Into::Place(place) => format!("into `{}`", self.path_text(place)),
            Into::Name(to, _) => format!("into `{}`", self.path_text(&Path::variable(*to))),
            Into::Object => "into a new object".to_owned(),
            Into::Caller => "to the caller".to_owned(),
            Into::Function(function, _) => format!("into `{}`", self.function_name(*function)),
        }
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

    fn used_after(&self, site: usize, used: Use) -> Diagnostic {
        let Use {
            at,
            surely,
            comes_round,
            by,
        } = used;
        let moved = &self.sites[site];
        let moved_at = self.tree.expr_span(moved.at);
        let name = self.path_text(&Path::variable(moved.path.root));
        let gone = self.path_text(&moved.path);
        let whole = moved.path.fields.is_empty();
        let into = self.destination(&moved.into);
        let message = match (whole, surely) {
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
        let moves = if whole {
            format!("`{name}` moves here{when}")
        } else {
            format!("this uses up `{name}`{when}")
        };
        let label = match (by, surely) {
            (None, true) => "used after the move",
            (None, false) => "used here",
            (Some(_), true) => "called after the move",
            (Some(_), false) => "called here",
        };
        let label = label.to_owned();
        let mut diagnostic = Diagnostic::new(ErrorName::UsedAfterMove, message, at, label)
            .with_secondary(moved_at, moves);
        // ownership #6
        let uses = by.zip(by.and_then(|by| self.names.captured_at(by, moved.path.root)));
        let kept_at = match &moved.into {
            Into::Function(_, kept) => Some(kept.at),
            _ => None,
        };
        if let Some((closure, uses)) = uses
            && Some(self.tree.expr_span(uses)) != kept_at
        {
            let closure = self.function_name(closure);
            let uses_it = format!("`{closure}` uses `{name}` here");
            diagnostic = diagnostic.with_secondary(self.tree.expr_span(uses), uses_it);
        }
        if let Some((closure, edits)) = self.copy_in_place(moved) {
            let copied = if whole { "it" } else { &format!("`{gone}`") };
            let help = match closure {
                Some(closure) => format!("to keep `{name}`, have `{closure}` keep a copy of it"),
                None => format!("to keep `{name}`, move a copy of {copied}"),
            };
            diagnostic = diagnostic.with_fix(help, edits);
        }
        let (function, kept) = match &moved.into {
            Into::Function(function, kept) => (function, kept),
            Into::Name(to, moved_on) => {
                let to = self.path_text(&Path::variable(*to));
                let owns = format!("`{to}` moves here, so it owns the object");
                return diagnostic.with_secondary(*moved_on, owns);
            }
            Into::Place(_) | Into::Object | Into::Caller => return diagnostic,
        };
        let function = self.function_name(*function);
        diagnostic.with_secondary(kept.at, kept.label(function, "keeps"))
    }

    fn function_name(&self, function: FunctionId) -> &str {
        self.names.function_name(self.tree, function)
    }

    fn path_text(&self, path: &Path) -> String {
        path.text(self.tree, self.names)
    }
}
