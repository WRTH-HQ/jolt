//! Whether the objects passed to one call can be passed together.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::names::Names;
use crate::path::Path;
use crate::syntax::{FunctionId, Tree};

use super::modes::{self, Kept};
use crate::flow::{Call, Done, Flow, Flows};
use crate::types::Types;

/// Every call, in one function, that passes an object twice, whole or in
/// part, to a function that changes or keeps what one of the two
/// parameters is passed.
// ownership #5
pub(super) fn passed_twice(
    tree: &Tree,
    names: &Names,
    types: &Types,
    modes: (&Flows, &Kept),
    flow: &Flow,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for call in &flow.calls {
        for (later, (path, at, _)) in call.passed.iter().enumerate() {
            if !modes::moves(types, *at) {
                continue;
            }
            let overlaps = |(earlier, at, _): &(Path, _, _)| {
                modes::moves(types, *at) && (path.is_within(earlier) || earlier.is_within(path))
            };
            if let Some(earlier) = call.passed[..later].iter().position(overlaps)
                && let Some(diagnostic) = together(tree, names, modes, call, earlier, later)
            {
                diagnostics.push(diagnostic);
            }
        }
    }
    diagnostics
}

/// What is wrong with passing the arguments numbered `first` and `second`
/// of `call`, which share an object, in one call.
fn together(
    tree: &Tree,
    names: &Names,
    (flows, kept): (&Flows, &Kept),
    call: &Call,
    first: usize,
    second: usize,
) -> Option<Diagnostic> {
    let function = function_name(tree, call.function);
    let (first_path, first_at, first_param) = &call.passed[first];
    let (second_path, second_at, second_param) = &call.passed[second];
    let done_to = |param: usize| -> Option<(&str, Done)> {
        let kept = kept.by(call.function, param).map(|done| ("keeps", done));
        let changed = flows.changed(call.function, param);
        kept.or(changed.map(|done| ("changes", done)))
    };
    // An object the function keeps for the first of the two has moved
    // when the second is passed, and that is reported as a use after a
    // move.
    if kept.by(call.function, *first_param).is_some() {
        return None;
    }
    let (first_done, second_done) = (done_to(*first_param), done_to(*second_param));
    let (does, done, done_to_path) = match (first_done, second_done) {
        (Some((does, done)), _) => (does, done, first_path),
        (None, Some((does, done))) => (does, done, second_path),
        (None, None) => return None,
    };

    let (first_text, second_text) = (
        path_text(tree, names, first_path),
        path_text(tree, names, second_path),
    );
    let message = if first_path == second_path {
        format!("`{first_text}` is passed to `{function}` twice, and `{function}` {does} it")
    } else {
        let both = first_done.is_some() && second_done.is_some();
        let which = if both {
            "both".to_owned()
        } else {
            format!("`{}`", path_text(tree, names, done_to_path))
        };
        let (inner, outer) = if first_path.is_within(second_path) {
            (&first_text, &second_text)
        } else {
            (&second_text, &first_text)
        };
        format!("`{inner}` is inside `{outer}`, and `{function}` is passed both and {does} {which}")
    };
    let here = if done.passed_on {
        format!("`{function}` passes it on here, to a function that {does} it")
    } else {
        format!("`{function}` {does} it here")
    };
    let diagnostic = Diagnostic::new(
        ErrorName::PassedTwice,
        message,
        tree.expr_span(*second_at),
        "passed again here".to_owned(),
    )
    .with_secondary(tree.expr_span(*first_at), "first passed here".to_owned())
    .with_secondary(done.at, here);
    Some(diagnostic)
}

fn function_name(tree: &Tree, function: FunctionId) -> &str {
    let name = tree.function(function).name;
    name.map_or("the function", |name| tree.text(name.symbol))
}

/// A path as the program writes it: `order.customer`.
fn path_text(tree: &Tree, names: &Names, path: &Path) -> String {
    let root = names.variable(path.root).name.symbol;
    let mut text = tree.text(root).to_owned();
    for &field in &path.fields {
        text.push('.');
        text.push_str(tree.text(field));
    }
    text
}
