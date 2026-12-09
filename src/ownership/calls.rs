//! Whether the objects passed to one call can be passed together.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::names::Names;
use crate::syntax::Tree;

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
            if modes.passes_object(path, *at) {
                places
            } else {
                Vec::new()
            }
        });
        let objects: Vec<Vec<Source>> = objects.collect();
        for (later, object) in objects.iter().enumerate() {
            let overlaps =
                |earlier: &Vec<Source>| inside(object, earlier) || inside(earlier, object);
            // The two sides of a `? :` or a `??` are one argument.
            let apart = |earlier: usize| call.passed[earlier].2 != call.passed[later].2;
            let earlier =
                (0..later).filter(|&earlier| apart(earlier) && overlaps(&objects[earlier]));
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
    let function = names.function_name(tree, call.function);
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

    let (first_text, second_text) = (first_path.text(tree, names), second_path.text(tree, names));
    // ownership #6
    // A closure is passed nothing for a variable it uses from around it.
    let written = tree.function(call.function).params.len();
    let uses = |param: &usize| *param >= written;
    let gets = match (uses(first_param), uses(second_param)) {
        (false, false) => "is passed both and".to_owned(),
        (false, true) => format!("is passed `{first_text}`, uses `{second_text}` itself, and"),
        (true, _) => "uses both itself and".to_owned(),
    };
    let both = first_done.is_some() && second_done.is_some();
    // Which part of its arguments a borrowed result is, is not known here.
    let part_known = |object: &Vec<Source>| object.iter().all(|place| place.exact);
    let message = if first_path == second_path && uses(second_param) {
        format!(
            "`{first_text}` is passed to `{function}`, which uses `{first_text}` itself, and `{function}` {does} it"
        )
    } else if first_path == second_path {
        format!("`{first_text}` is passed to `{function}` twice, and `{function}` {does} it")
    } else if !part_known(&objects[first]) || !part_known(&objects[second]) {
        let which = if both { "both" } else { "one" };
        format!(
            "`{first_text}` and `{second_text}` can name one object, and `{function}` {gets} {does} {which}"
        )
    } else if objects[first] == objects[second] {
        let which = if both { "both" } else { "one" };
        format!(
            "`{first_text}` and `{second_text}` name one object, and `{function}` {gets} {does} {which}"
        )
    } else {
        let which = if both {
            "both".to_owned()
        } else {
            format!("`{}`", done_to_path.text(tree, names))
        };
        let (inner, outer) = if inside(&objects[first], &objects[second]) {
            (&first_text, &second_text)
        } else {
            (&second_text, &first_text)
        };
        format!("`{inner}` is inside `{outer}`, and `{function}` {gets} {does} {which}")
    };
    let here = done.label(function, does);
    let (again, before) = match uses(second_param) {
        true => ("called here", "passed here"),
        false => ("passed again here", "first passed here"),
    };
    let mut diagnostic = Diagnostic::new(
        ErrorName::PassedTwice,
        message,
        tree.expr_span(*second_at),
        again.to_owned(),
    );
    if !uses(first_param) {
        diagnostic = diagnostic.with_secondary(tree.expr_span(*first_at), before.to_owned());
    }
    for (path, _, param) in [&call.passed[first], &call.passed[second]] {
        let used_at = names.captured_at(call.function, path.root);
        let used_at = used_at.filter(|_| uses(param)).map(|at| tree.expr_span(at));
        if let Some(used_at) = used_at.filter(|&at| at != done.at) {
            let uses_it = format!("`{function}` uses `{}` here", path.text(tree, names));
            diagnostic = diagnostic.with_secondary(used_at, uses_it);
        }
    }
    Some(diagnostic.with_secondary(done.at, here))
}
