//! Whether the objects passed to one call can be passed together.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::names::Names;
use crate::path::Path;
use crate::syntax::{ExprId, FunctionId, Tree};

use super::modes::Modes;
use crate::flow::{By, Call, Done, Flow, Source, To};

/// Every call, in one function, that passes an object twice, whole or in
/// part, to a function that changes or keeps what one of the two
/// parameters is passed.
// ownership #5
pub(super) fn passed_twice(
    tree: &Tree,
    names: &Names,
    modes: &Modes,
    (function, flow): (FunctionId, &Flow),
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    // types #arrays-map-and-set
    // The library passes a function two elements of one array where it
    // has picked them by two different numbers, as `sort` does: they are
    // two objects, which the rules for a program's own code cannot tell.
    let picks_apart =
        |path: &Path| tree.is_library(function) && path.fields.last() == Some(&tree.element());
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
            let apart = |earlier: usize| {
                let both_picked =
                    picks_apart(&call.passed[earlier].0) && picks_apart(&call.passed[later].0);
                call.passed[earlier].2 != call.passed[later].2 && !both_picked
            };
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

/// Every object, in one function, that two tasks which are waited for
/// together are both lent, whole or in part, where one of the two changes
/// or keeps it: the tasks run at the same time, and the other would see
/// the object change under it.
// concurrency #B
pub(super) fn changed_together(
    tree: &Tree,
    names: &Names,
    modes: &Modes,
    flow: &Flow,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    // A variable that a function uses from around it is shared with the
    // code around, whatever it holds: a number as much as an object.
    let objects = |call: &Call| -> Vec<Vec<Source>> {
        let passed = call.passed.iter();
        passed.map(|(path, ..)| modes.owned_places(path)).collect()
    };
    for together in &flow.together {
        for (later, &second) in together.iter().enumerate() {
            let second = &flow.calls[second];
            let second_objects = objects(second);
            for &first in &together[..later] {
                let first = &flow.calls[first];
                let first_objects = objects(first);
                let pairs = first_objects.iter().enumerate().flat_map(|(one, object)| {
                    let others = second_objects.iter().enumerate();
                    let shared = others
                        .filter(move |(_, other)| inside(object, other) || inside(other, object));
                    shared.map(move |(other, _)| (one, other))
                });
                let mut wrong = pairs.filter_map(|(one, other)| {
                    let lent = (&first.passed[one], &second.passed[other]);
                    changed_by_one(tree, names, modes, lent)
                });
                diagnostics.extend(wrong.next());
            }
        }
    }
    diagnostics
}

/// Every variable, in one function, that the tasks an `await` waits for
/// through the `map` of an array are all lent, where their function
/// changes or keeps it. The function `map` calls starts one task for
/// each element, so what it lends of the code around it is lent to all
/// of them at once, and what it lends of its own parameter is a
/// different element for each.
// concurrency #B
pub(super) fn changed_by_tasks_of_map(
    tree: &Tree,
    names: &Names,
    modes: &Modes,
    (function, flow): (FunctionId, &Flow),
) -> Vec<Diagnostic> {
    let own = tree.function(function).params.len();
    let own: Vec<_> = (0..own)
        .filter_map(|param| names.binding(tree.function(function).params[param].pattern))
        .collect();
    let mut diagnostics = Vec::new();
    for &call in &flow.lent_by_map {
        let passed = &flow.calls[call].passed;
        let is_own = |(path, ..): &&(Path, ExprId, To)| own.contains(&path.root);
        let shared = || passed.iter().filter(|lent| !is_own(lent));
        let wrong = shared().filter_map(|lent| changed_by_one(tree, names, modes, (lent, lent)));
        let wrong: Vec<Diagnostic> = wrong.take(1).collect();
        // An element that one task changes can be a part of an object
        // that every task reads.
        let read_by_all = shared().find(|(path, at, _)| modes.passes_object(path, *at));
        let apart = passed.iter().filter(is_own);
        let part = read_by_all.filter(|_| wrong.is_empty()).and_then(|whole| {
            let mut changed =
                apart.filter_map(|lent| changed_by_one(tree, names, modes, (lent, whole)));
            changed.next()
        });
        diagnostics.extend(wrong);
        diagnostics.extend(part);
    }
    diagnostics
}

/// What is wrong with lending `first` and `second`, which share an
/// object, to two tasks that run at the same time. `None` where both
/// tasks only read it.
fn changed_by_one(
    tree: &Tree,
    names: &Names,
    modes: &Modes,
    (first, second): (&(Path, ExprId, To), &(Path, ExprId, To)),
) -> Option<Diagnostic> {
    let done_to = |(path, at, to): &(Path, ExprId, To)| -> Option<(&str, Done)> {
        let kept = modes.kept_by(*to).map(|done| ("keeps", done));
        let changed = modes.changed_by(*at, *to).map(|done| ("changes", done));
        // A variable that the function of a task uses from around it is
        // changed by a new value as well.
        let given = match to {
            To::Parameter(function, _) if path.fields.is_empty() => {
                modes.gives_new_value(*function, path.root)
            }
            _ => None,
        };
        let given = given.map(|at| {
            let (at, by) = (tree.expr_span(at), By::Code(at));
            ("changes", Done { at, by })
        });
        kept.or(changed).or(given)
    };
    let (does, done, changed, other) = match (done_to(first), done_to(second)) {
        (Some((does, done)), _) => (does, done, first, second),
        (None, Some((does, done))) => (does, done, second, first),
        (None, None) => return None,
    };
    let (path, at, to) = changed;
    let text = path.text(tree, names);
    let doer = modes.taker(names, *to);
    let user = modes.taker(names, other.2);
    let done_by = match does {
        "keeps" => "kept",
        _ => "changed",
    };
    let message = format!(
        "`{text}` is {done_by} by a task while another task that runs at the same time uses it"
    );
    let label = format!("the task of {doer} {does} `{text}`");
    let mut diagnostic = Diagnostic::new(
        ErrorName::ChangedByTasks,
        message,
        tree.expr_span(*at),
        label,
    );
    let other_text = other.0.text(tree, names);
    let uses = match other_text == text {
        true => format!("the task of {user} uses it at the same time"),
        false => format!("the task of {user} uses `{other_text}` at the same time"),
    };
    if other.1 != *at {
        diagnostic = diagnostic.with_secondary(tree.expr_span(other.1), uses);
    }
    if done.by != By::Callback {
        diagnostic = diagnostic.with_secondary(done.at, done.label(&doer, does));
    }
    Some(diagnostic.with_help(format!(
        "tasks that are waited for together may read the same thing, and none of them may \
         change or keep it: wait for the task that {does} `{text}` on its own, with an \
         `await` of its own"
    )))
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

/// What one of the places a call is passed is to the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// An argument that is written.
    Argument,
    /// A variable that the closure the call names uses from around it.
    // ownership #6
    Used,
    /// A variable that a function the call is passed uses from around it.
    // ownership #6
    UsedByPassed(FunctionId),
}

fn role(tree: &Tree, call: &Call, to: To) -> Role {
    match to {
        To::Parameter(function, param) if param >= tree.function(function).params.len() => {
            if call
                .functions
                .iter()
                .any(|&(_, passed, _)| passed == function)
            {
                Role::UsedByPassed(function)
            } else {
                Role::Used
            }
        }
        To::Parameter(..) | To::Callback(..) => Role::Argument,
    }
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
    let (first_path, first_at, first_to) = &call.passed[first];
    let (second_path, second_at, second_to) = &call.passed[second];
    let (first_role, second_role) = (role(tree, call, *first_to), role(tree, call, *second_to));
    // ownership #6
    // The function that is passed two functions calls one at a time, and
    // holds nothing of what they use while it does.
    if let (Role::UsedByPassed(one), Role::UsedByPassed(other)) = (first_role, second_role)
        && one != other
    {
        return None;
    }
    let done_to = |path: &Path, at: ExprId, to: To| -> Option<(&str, Done)> {
        let kept = modes.kept_by(to).map(|done| ("keeps", done));
        let changed = modes.changed_by(at, to).map(|done| match done.by {
            // ownership #6
            _ if modes.is_function(path) => ("calls", done),
            By::Callback => ("can change", done),
            By::Code(_) | By::PassingOn | By::Mode => ("changes", done),
        });
        kept.or(changed)
    };
    // An object the function keeps for the first of the two has moved
    // when the second is passed, and that is reported as a use after a
    // move.
    if modes.kept_by(*first_to).is_some() {
        return None;
    }
    let first_done = done_to(first_path, *first_at, *first_to);
    let second_done = done_to(second_path, *second_at, *second_to);
    let (does, done, done_to_path, doer) = match (first_done, second_done) {
        (Some((does, done)), _) => (does, done, first_path, *first_to),
        (None, Some((does, done))) => (does, done, second_path, *second_to),
        (None, None) => return None,
    };

    let (first_text, second_text) = (first_path.text(tree, names), second_path.text(tree, names));
    let function = &modes.taker(names, *first_to);
    let uses = |role: Role| role != Role::Argument;
    // ownership #6
    // A function is passed nothing for a variable it uses from around it.
    let passed_function = [first_role, second_role]
        .into_iter()
        .find_map(|role| match role {
            Role::UsedByPassed(passed) => Some(passed),
            Role::Argument | Role::Used => None,
        });
    let with = passed_function.map(|passed| {
        let named = names.has_name(tree, passed);
        let (other_text, used_text, other_role) = match first_role {
            Role::UsedByPassed(_) => (&second_text, &first_text, second_role),
            Role::Argument | Role::Used => (&first_text, &second_text, first_role),
        };
        let callee = match call.function {
            Some(callee) => names.function_name(tree, callee),
            None => function.clone(),
        };
        let gets = match other_role {
            Role::Argument => format!("is passed `{other_text}` with"),
            Role::Used => format!("uses `{other_text}` itself and is passed"),
            Role::UsedByPassed(_) => "is passed".to_owned(),
        };
        let passed_name = if named {
            format!("{}, which", names.function_name(tree, passed))
        } else {
            "a function that".to_owned()
        };
        let used = match other_role {
            Role::UsedByPassed(_) => "both itself".to_owned(),
            Role::Argument | Role::Used => format!("`{used_text}` itself"),
        };
        let doer = match doer {
            To::Parameter(doer, _) if doer == passed && !named => "that function".to_owned(),
            doer => modes.taker(names, doer),
        };
        (format!("{callee} {gets} {passed_name} uses {used}"), doer)
    });
    let gets = match (uses(first_role), uses(second_role)) {
        (false, false) => "is passed both and".to_owned(),
        (false, true) => format!("is passed `{first_text}`, uses `{second_text}` itself, and"),
        (true, _) => "uses both itself and".to_owned(),
    };
    let both = first_done.is_some() && second_done.is_some();
    let which = if both { "both" } else { "one" };
    // Which part of its arguments a borrowed result is, is not known here.
    let part_known = |object: &Vec<Source>| object.iter().all(|place| place.exact);
    let (inner, outer) = if inside(&objects[first], &objects[second]) {
        (&first_text, &second_text)
    } else {
        (&second_text, &first_text)
    };
    let message = if let Some((gets, doer)) = &with {
        if first_path == second_path {
            format!("{gets}, and {doer} {does} it")
        } else if !part_known(&objects[first]) || !part_known(&objects[second]) {
            format!(
                "`{first_text}` and `{second_text}` can name one object: {gets}, and {doer} {does} {which}"
            )
        } else if objects[first] == objects[second] {
            format!(
                "`{first_text}` and `{second_text}` name one object: {gets}, and {doer} {does} {which}"
            )
        } else {
            let which = if both {
                "both".to_owned()
            } else {
                format!("`{}`", done_to_path.text(tree, names))
            };
            format!("`{inner}` is inside `{outer}`: {gets}, and {doer} {does} {which}")
        }
    } else if first_path == second_path && uses(second_role) {
        format!(
            "`{first_text}` is passed to {function}, which uses `{first_text}` itself, and {function} {does} it"
        )
    } else if first_path == second_path {
        format!("`{first_text}` is passed to {function} twice, and {function} {does} it")
    } else if !part_known(&objects[first]) || !part_known(&objects[second]) {
        format!(
            "`{first_text}` and `{second_text}` can name one object, and {function} {gets} {does} {which}"
        )
    } else if objects[first] == objects[second] {
        format!(
            "`{first_text}` and `{second_text}` name one object, and {function} {gets} {does} {which}"
        )
    } else {
        let which = if both {
            "both".to_owned()
        } else {
            format!("`{}`", done_to_path.text(tree, names))
        };
        format!("`{inner}` is inside `{outer}`, and {function} {gets} {does} {which}")
    };
    let (again, before) = match (first_role, second_role) {
        (_, Role::Used) => ("called here", "passed here"),
        (Role::UsedByPassed(_), Role::UsedByPassed(_)) => ("passed here", ""),
        (_, Role::UsedByPassed(_)) => ("passed with this function", "passed here"),
        (Role::UsedByPassed(_), _) => ("passed here", "passed with this function"),
        (_, Role::Argument) => ("passed again here", "first passed here"),
    };
    let mut diagnostic = Diagnostic::new(
        ErrorName::PassedTwice,
        message,
        tree.expr_span(*second_at),
        again.to_owned(),
    );
    if first_at != second_at && first_role != Role::Used {
        diagnostic = diagnostic.with_secondary(tree.expr_span(*first_at), before.to_owned());
    }
    for (path, _, to) in [&call.passed[first], &call.passed[second]] {
        let To::Parameter(user, _) = *to else {
            continue;
        };
        let used_at = names.captured_at(user, path.root);
        let used_at = used_at.filter(|_| uses(role(tree, call, *to)));
        let used_at = used_at.map(|at| tree.expr_span(at));
        if let Some(used_at) = used_at.filter(|&at| at != done.at) {
            let user = names.function_name(tree, user);
            let uses_it = format!("{user} uses `{}` here", path.text(tree, names));
            diagnostic = diagnostic.with_secondary(used_at, uses_it);
        }
    }
    // ownership #6
    if done.by == By::Callback {
        return Some(diagnostic);
    }
    let here = done.label(&modes.taker(names, doer), does);
    Some(diagnostic.with_secondary(done.at, here))
}
