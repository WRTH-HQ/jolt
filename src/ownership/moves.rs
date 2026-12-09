//! Which objects have moved away at each step of a function, and the uses
//! that come after a move.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::names::{Names, VariableId};
use crate::path::Path;
use crate::source::Span;
use crate::syntax::{ExprId, FunctionId, Tree};
use crate::types::{Type, Types};

use super::bits::Bits;
use super::modes::{Modes, SecondName};
use crate::flow::{Done, Flow, Step, Taker};

/// A step that moves what a variable holds.
#[derive(Debug)]
struct Site {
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
    /// The sites that move each variable, and the variable's place in
    /// `surely_moved`.
    moves_of: HashMap<VariableId, (usize, Vec<usize>)>,
}

/// Every use, in one function, of an object that has moved away.
// ownership #2
pub(super) fn used_after_move(
    tree: &Tree,
    names: &Names,
    modes: &Modes,
    flow: &Flow,
) -> Vec<Diagnostic> {
    let tracker = Tracker::new(tree, names, modes, flow);
    if tracker.sites.is_empty() {
        return Vec::new();
    }
    let ranks = ranks(flow);
    let mut before: Vec<Option<State>> = vec![None; flow.blocks.len()];
    before[0] = Some(State {
        reached_by: Bits::new(tracker.sites.len()),
        surely_moved: Bits::new(tracker.moves_of.len()),
    });
    // A block waits until the blocks before it are done, so that code with
    // no loop is gone through once.
    let mut unfinished = BTreeSet::from([(ranks[0], 0)]);
    while let Some((_, block)) = unfinished.pop_first() {
        let mut state = before[block].clone().expect("a block waits with its state");
        for step in 0..flow.blocks[block].steps.len() {
            tracker.after(&mut state, flow, block, step);
        }
        for &next in &flow.blocks[block].next {
            if joined(&mut before[next], &state) {
                unfinished.insert((ranks[next], next));
            }
        }
    }

    let mut diagnostics = Vec::new();
    let mut reported = HashSet::new();
    for (block, state) in before.into_iter().enumerate() {
        let Some(mut state) = state else {
            continue;
        };
        for (index, step) in flow.blocks[block].steps.iter().enumerate() {
            let used = match step {
                Step::Read { path, at }
                | Step::Change { path, at }
                | Step::Take { path, at, .. }
                | Step::Named { path, at, .. }
                | Step::Pass { path, at, .. } => Some((path, *at)),
                Step::Set { .. } | Step::NamedResult { .. } => None,
            };
            let moved = used.and_then(|(path, at)| Some((tracker.moved(&state, path.root)?, at)));
            if let Some(((site, surely), at)) = moved
                && reported.insert(site)
            {
                diagnostics.push(tracker.used_after(site, surely, tree.expr_span(at)));
            }
            tracker.after(&mut state, flow, block, index);
        }
    }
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
    fn new(tree: &'a Tree, names: &'a Names, modes: &Modes<'a>, flow: &Flow) -> Self {
        let mut sites = Vec::new();
        for (block, steps) in flow.blocks.iter().enumerate() {
            for (index, step) in steps.steps.iter().enumerate() {
                let (path, at, into) = match step {
                    Step::Set { .. }
                    | Step::Read { .. }
                    | Step::Change { .. }
                    | Step::NamedResult { .. } => continue,
                    Step::Take { at, .. } if !modes.moves(*at) => continue,
                    // ownership #3
                    Step::Take {
                        path,
                        into: Taker::Return,
                        ..
                    } if modes.is_of_parameter(path) => continue,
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
                let path = path.clone();
                sites.push(((block, index), Site { path, at, into }));
            }
        }
        sites.sort_by_key(|(_, site)| tree.expr_span(site.at).start);
        let mut site_of = HashMap::new();
        let mut moves_of: HashMap<VariableId, (usize, Vec<usize>)> = HashMap::new();
        for (index, (step, site)) in sites.iter().enumerate() {
            site_of.insert(*step, index);
            let variables = moves_of.len();
            let (_, moves) = moves_of
                .entry(site.path.root)
                .or_insert((variables, Vec::new()));
            moves.push(index);
        }
        Self {
            tree,
            names,
            types: modes.types,
            sites: sites.into_iter().map(|(_, site)| site).collect(),
            site_of,
            moves_of,
        }
    }

    /// The first move in the file that can have taken what `variable`
    /// holds, and whether a move is on every way here.
    fn moved(&self, state: &State, variable: VariableId) -> Option<(usize, bool)> {
        let (place, moves) = self.moves_of.get(&variable)?;
        let site = moves.iter().find(|&&site| state.reached_by.has(site))?;
        Some((*site, state.surely_moved.has(*place)))
    }

    /// Changes `state` to what holds after a step.
    fn after(&self, state: &mut State, flow: &Flow, block: usize, step: usize) {
        if let Step::Set { variable, .. } = &flow.blocks[block].steps[step] {
            if let Some((place, moves)) = self.moves_of.get(variable) {
                for &site in moves {
                    state.reached_by.set(site, false);
                }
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

    fn used_after(&self, site: usize, surely: bool, at: Span) -> Diagnostic {
        let moved = &self.sites[site];
        let moved_at = self.tree.expr_span(moved.at);
        let name = self.path_text(&Path::variable(moved.path.root));
        let gone = self.path_text(&moved.path);
        let whole = moved.path.fields.is_empty();
        let into = match &moved.into {
            Into::Place(place) => format!("into `{}`", self.path_text(place)),
            Into::Name(to, _) => format!("into `{}`", self.path_text(&Path::variable(*to))),
            Into::Object => "into a new object".to_owned(),
            Into::Caller => "to the caller".to_owned(),
            Into::Function(function, _) => format!("into `{}`", self.function_name(*function)),
        };
        let message = match (whole, surely) {
            (true, true) => format!("`{name}` is used after it moved {into}"),
            (true, false) => format!("`{name}` is used where it may have moved {into}"),
            (false, true) => format!("`{name}` is used after `{gone}` moved {into}"),
            (false, false) => format!("`{name}` is used where `{gone}` may have moved {into}"),
        };
        let comes_round = moved_at.start >= at.start;
        let when = if comes_round {
            ", and the loop comes round to the use"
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
        let label = if surely {
            "used after the move"
        } else {
            "used here"
        };
        let label = label.to_owned();
        let mut diagnostic = Diagnostic::new(ErrorName::UsedAfterMove, message, at, label)
            .with_secondary(moved_at, moves);
        // A value that may be `null` has no `clone` to call.
        if !matches!(self.types.of(moved.at), Type::Optional(_)) {
            let edit = Edit {
                span: Span::new(moved_at.end, moved_at.end),
                replacement: ".clone()".to_owned(),
            };
            let copied = if whole { "it" } else { &format!("`{gone}`") };
            let help = format!("to keep `{name}`, move a copy of {copied}");
            diagnostic = diagnostic.with_fix(help, vec![edit]);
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
        let keeps = if kept.passed_on {
            format!("`{function}` passes it on here, to a function that keeps it")
        } else {
            format!("`{function}` keeps it here")
        };
        diagnostic.with_secondary(kept.at, keeps)
    }

    fn function_name(&self, function: FunctionId) -> &str {
        let name = self.tree.function(function).name;
        name.map_or("the function", |name| self.tree.text(name.symbol))
    }

    /// A path as the program writes it: `order.customer`.
    fn path_text(&self, path: &Path) -> String {
        let root = self.names.variable(path.root).name.symbol;
        let mut text = self.tree.text(root).to_owned();
        for &field in &path.fields {
            text.push('.');
            text.push_str(self.tree.text(field));
        }
        text
    }
}
