//! Whether every object is used only where it still has its owner.

mod calls;
mod modes;
mod moves;

use crate::diagnostic::Diagnostic;
use crate::flow::Flows;
use crate::names::Names;
use crate::syntax::Tree;
use crate::types::Types;

use modes::Kept;

/// Every use of an object that the ownership rules forbid, in a file that
/// has passed the type checker.
pub fn check(tree: &Tree, names: &Names, types: &Types, flows: &Flows) -> Vec<Diagnostic> {
    let kept = Kept::of(tree, types, flows);
    let mut diagnostics = Vec::new();
    for (_, flow) in &flows.functions {
        diagnostics.append(&mut moves::used_after_move(tree, names, types, &kept, flow));
        let together = calls::passed_twice(tree, names, types, (flows, &kept), flow);
        diagnostics.extend(together);
    }
    diagnostics.sort_by_key(|diagnostic| diagnostic.primary.span.start);
    diagnostics
}
