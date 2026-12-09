//! Whether the objects passed to one call can be passed together.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::names::Names;
use crate::path::Path;
use crate::syntax::{FunctionId, Tree};

use super::modes::Modes;
use crate::flow::{Call, Done, Flow, Source};

/// Every call, in one function, that passes an object twice, whole or in
/// part, to a function that changes or keeps what one of the two
/// parameters is passed.
// ownership #5
pub(super) fn passed_twice(
    tree: &Tree,
    names: &Names,
    modes: &Modes,
    flow: &Flow,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for call in &flow.calls {
        // Two names for one object are one object here.
        let objects = call.passed.iter().map(|(path, at, _)| {
            let places = modes.owned_places(path);
            if modes.moves(*at) { places } else { Vec::new() }
        });
        let objects: Vec<Vec<Source>> = objects.collect();
        for (later, object) in objects.iter().enumerate() {
            let overlaps =
                |earlier: &Vec<Source>| inside(object, earlier) || inside(earlier, object);
            let earlier = (0..later).filter(|&earlier| overlaps(&objects[earlier]));
            let mut wrong = earlier.filter_map(|earlier| {
                together(tree, names, modes, call, (earlier, later), &objects)
            });
            diagnostics.extend(wrong.next());
        }
    }
    diagnostics
}

/// Whether one of the places of `inner` is one of the places of `outer` or
/// inside it.
fn inside(inner: &[Source], outer: &[Source]) -> bool {
    let mut inner = inner.iter();
    inner.any(|place| {
        outer
            .iter()
            .any(|around| place.path.is_within(&around.path))
    })
}

/// What is wrong with passing the arguments numbered `first` and `second`
/// of `call`, which share an object, in one call.
fn together(
    tree: &Tree,
    names: &Names,
    modes: &Modes,
    call: &Call,
    (first, second): (usize, usize),
    objects: &[Vec<Source>],
) -> Option<Diagnostic> {
    let function = function_name(tree, call.function);
    let (first_path, first_at, first_param) = &call.passed[first];
    let (second_path, second_at, second_param) = &call.passed[second];
    let done_to = |param: usize| -> Option<(&str, Done)> {
        let kept = modes.kept(call.function, param).map(|done| ("keeps", done));
        let changed = modes.changed(call.function, param);
        kept.or(changed.map(|done| ("changes", done)))
    };
    // An object the function keeps for the first of the two has moved
    // when the second is passed, and that is reported as a use after a
    // move.
    if modes.kept(call.function, *first_param).is_some() {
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
    let both = first_done.is_some() && second_done.is_some();
    // Which part of its arguments a borrowed result is, is not known here.
    let part_known = |object: &Vec<Source>| object.iter().all(|place| place.exact);
    let message = if first_path == second_path {
        format!("`{first_text}` is passed to `{function}` twice, and `{function}` {does} it")
    } else if !part_known(&objects[first]) || !part_known(&objects[second]) {
        let which = if both { "both" } else { "one" };
        format!(
            "`{first_text}` and `{second_text}` can name one object, and `{function}` is passed both and {does} {which}"
        )
    } else if objects[first] == objects[second] {
        let which = if both { "both" } else { "one" };
        format!(
            "`{first_text}` and `{second_text}` name one object, and `{function}` is passed both and {does} {which}"
        )
    } else {
        let which = if both {
            "both".to_owned()
        } else {
            format!("`{}`", path_text(tree, names, done_to_path))
        };
        let (inner, outer) = if inside(&objects[first], &objects[second]) {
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
