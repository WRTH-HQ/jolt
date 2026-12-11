//! The promises that a function owns and, on some way to its end, neither
//! awaits nor hands on: their tasks would be cancelled without a word.
// concurrency #tasks-cannot-outlive-their-owner

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::flow::{Flow, Step};
use crate::names::VariableId;
use crate::syntax::{ExprId, FunctionId};
use crate::types::Type;

use super::super::bits::Bits;
use super::super::modes::{Modes, SecondName};
use super::{Into, Tracker};

/// What holds a promise that the function owns.
#[derive(Debug, Clone, Copy)]
enum Holder {
    /// A variable the function declares.
    Variable,
    /// A parameter that the function takes over.
    Parameter,
    /// A call whose result has no name.
    Call(ExprId),
}

impl Tracker<'_> {
    /// Every promise that `function` owns and can reach its end with, or
    /// declare again when a loop comes round, without having awaited it or
    /// handed it on.
    pub(super) fn promises_not_used(
        &self,
        modes: &Modes,
        (function, flow): (FunctionId, &Flow),
    ) -> Vec<Diagnostic> {
        let holders = self.promise_holders(modes, function, flow);
        if holders.is_empty() {
            return Vec::new();
        }
        let place: HashMap<VariableId, usize> = holders
            .iter()
            .enumerate()
            .map(|(place, &(variable, _))| (variable, place))
            .collect();
        let mut held = Bits::new(holders.len());
        for (place, (_, holder)) in holders.iter().enumerate() {
            held.set(place, matches!(holder, Holder::Parameter));
        }
        let mut before: Vec<Option<Bits>> = vec![None; flow.blocks.len()];
        before[0] = Some(held);
        let mut dropped = Bits::new(holders.len());
        let mut unfinished = vec![0];
        while let Some(block) = unfinished.pop() {
            let mut held = before[block].clone().expect("a block waits with its state");
            // types #optional
            // A variable that holds `null` holds no promise.
            let shown_null = flow.null_in.iter().filter(|&&(start, _)| start == block);
            for place in shown_null.filter_map(|(_, variable)| place.get(variable)) {
                held.set(*place, false);
            }
            for (index, step) in flow.blocks[block].steps.iter().enumerate() {
                if let Step::Set { variable, at } = step
                    && let Some(&place) = place.get(variable)
                {
                    // A declaration that a loop comes round to lets go
                    // of what the turn before left in it.
                    if at.is_none() && held.has(place) {
                        dropped.set(place, true);
                    }
                    held.set(place, !flow.given_null.contains(&(block, index)));
                }
                let moved = self.site_of.get(&(block, index));
                let moved = moved.map(|&site| &self.sites[site].path);
                if let Some(path) = moved.filter(|path| path.fields.is_empty())
                    && let Some(&place) = place.get(&path.root)
                {
                    held.set(place, false);
                }
            }
            let next = &flow.blocks[block].next;
            if next.is_empty() && flow.blocks[block].runs {
                dropped.add_all(&held);
            }
            for &next in next {
                let changed = match &mut before[next] {
                    Some(known) => known.add_all(&held),
                    unknown @ None => {
                        *unknown = Some(held.clone());
                        true
                    }
                };
                if changed {
                    unfinished.push(next);
                }
            }
        }
        let mut diagnostics: Vec<Diagnostic> = dropped
            .iter()
            .map(|place| self.promise_not_used(modes, function, holders[place]))
            .collect();
        diagnostics.sort_by_key(|diagnostic| diagnostic.primary.span.start);
        diagnostics
    }

    /// Each variable of `function` that holds a promise the function owns:
    /// one it declares or is given, and not one it only borrows.
    fn promise_holders(
        &self,
        modes: &Modes,
        function: FunctionId,
        flow: &Flow,
    ) -> Vec<(VariableId, Holder)> {
        // types #optional
        // An array of promises owns its tasks as a promise owns one.
        let is_promise = |ty| match ty {
            Type::Promise(_) => true,
            Type::Optional(optional) => matches!(modes.types.inner(optional), Type::Promise(_)),
            Type::Array(array) => matches!(modes.types.element(array), Type::Promise(_)),
            _ => false,
        };
        let mut holders: Vec<(VariableId, Holder)> = Vec::new();
        let mut add = |variable: VariableId, holder: Holder| {
            if !holders.iter().any(|&(held, _)| held == variable) {
                holders.push((variable, holder));
            }
        };
        let steps = || flow.blocks.iter().flat_map(|block| &block.steps);
        for step in steps() {
            match step {
                Step::Set { variable, .. } if !self.names.variable(*variable).is_result => {
                    let owns = matches!(
                        modes.second_name(*variable),
                        SecondName::Apart | SecondName::Owner
                    );
                    let parameter = modes.flows.parameter_in(function, *variable);
                    if owns && parameter.is_none() && is_promise(modes.types.variable(*variable)) {
                        add(*variable, Holder::Variable);
                    }
                }
                Step::Read { path, at }
                | Step::Take { path, at, .. }
                | Step::Pass { path, at, .. }
                    if self.names.result(*at) == Some(path.root) =>
                {
                    let borrowed = modes.borrowed_result_name(path.root).is_some();
                    if !borrowed && is_promise(modes.types.of(*at)) {
                        add(path.root, Holder::Call(*at));
                    }
                }
                _ => {}
            }
        }
        let written = self.tree.function(function).params.iter().enumerate();
        let written =
            written.filter_map(|(index, param)| Some((index, self.names.binding(param.pattern)?)));
        let captured = self.names.captured_parameters(self.tree, function);
        for (index, variable) in written.chain(captured) {
            let taken_over = modes.kept(function, index).is_some();
            if taken_over && is_promise(modes.types.variable(variable)) {
                add(variable, Holder::Parameter);
            }
        }
        holders
    }

    fn promise_not_used(
        &self,
        modes: &Modes,
        function: FunctionId,
        (variable, holder): (VariableId, Holder),
    ) -> Diagnostic {
        let help = "`await` it, return it or store it, on every way through the code".to_owned();
        if let Holder::Call(call) = holder {
            return Diagnostic::new(
                ErrorName::UnusedPromise,
                "this promise is only lent, so its task would be cancelled once the code moves on"
                    .to_owned(),
                self.tree.expr_span(call),
                "nothing waits for this task or keeps it".to_owned(),
            )
            .with_help("`await` it, or give it a name and `await` that".to_owned());
        }
        let declared = self.names.variable(variable).name;
        let name = self.tree.text(declared.symbol);
        let inside = self.function_name(function);
        let moves = self.moves_of.get(&variable);
        let first_move = moves.map(|(_, moves)| &self.sites[moves.start]);
        // An array of promises holds a task for each.
        let is_array = matches!(modes.types.variable(variable), Type::Array(_));
        let tasks = if is_array { "tasks" } else { "task" };
        let message = if first_move.is_some() {
            format!(
                "`{name}` is not awaited or kept on every way through {inside}, so its {tasks} could be cancelled"
            )
        } else {
            format!("`{name}` is never awaited or kept, so its {tasks} would be cancelled")
        };
        // types #optional
        let may_be_null = matches!(modes.types.variable(variable), Type::Optional(_));
        let label = match holder {
            Holder::Parameter => format!("{inside} takes over a promise here"),
            Holder::Variable if may_be_null => format!("`{name}` can hold a promise"),
            Holder::Variable if is_array => format!("`{name}` holds promises from here"),
            Holder::Variable | Holder::Call(_) => format!("`{name}` holds a promise from here"),
        };
        let help = match is_array {
            true => "wait for them with a function of `Promise`, as in \
                     `await Promise.all(...)`, on every way through the code"
                .to_owned(),
            false => help,
        };
        let diagnostic = Diagnostic::new(ErrorName::UnusedPromise, message, declared.span, label)
            .with_help(help);
        let Some(moved) = first_move else {
            return diagnostic;
        };
        let does = match moved.into {
            Into::Await => "is awaited",
            _ => "is handed on",
        };
        let label = format!("`{name}` {does} here, on some ways only");
        diagnostic.with_secondary(self.tree.expr_span(moved.at), label)
    }
}
