//! Whether every object is used only where it still has its owner.

mod calls;
mod flow;
mod lower;
mod modes;
mod moves;

use crate::diagnostic::Diagnostic;
use crate::names::Names;
use crate::syntax::{ItemKind, Stmt, Tree};
use crate::types::Types;

use modes::Modes;

/// Every use of an object that the ownership rules forbid, in a file that
/// has passed the type checker.
pub fn check(tree: &Tree, names: &Names, types: &Types) -> Vec<Diagnostic> {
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
    let flows: Vec<_> = functions
        .map(|function| (function, lower::flow_of(tree, names, types, function)))
        .collect();
    let modes = Modes::of(tree, names, &flows);
    let mut diagnostics = Vec::new();
    for (_, flow) in &flows {
        diagnostics.append(&mut moves::used_after_move(
            tree, names, types, &modes, flow,
        ));
        diagnostics.append(&mut calls::passed_twice(tree, names, &modes, flow));
    }
    diagnostics.sort_by_key(|diagnostic| diagnostic.primary.span.start);
    diagnostics
}
