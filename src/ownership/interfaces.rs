//! Whether each method of a class does no more to what it is passed than
//! the interface method it stands in for says.
// objects #interfaces-with-methods

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::flow::Done;
use crate::names::Names;
use crate::syntax::{Mode, Param, Tree};
use crate::types::Implemented;

use super::modes::Modes;

/// Every method of a class that changes or keeps what the interface it
/// implements says is only read, or returns a borrow where the interface
/// says the caller owns the result, or the other way round.
pub(super) fn does_more_than_asked(tree: &Tree, names: &Names, modes: &Modes) -> Vec<Diagnostic> {
    let (types, flows) = (modes.types, modes.flows);
    let mut diagnostics = Vec::new();
    for &Implemented {
        by,
        asked,
        declared,
    } in types.implemented()
    {
        let (written, wanted) = (tree.function(by), tree.function(asked));
        let method = names.function_name(tree, by);
        let mut report = |does: &str, says: &str, done: Done, help: String| {
            let diagnostic = Diagnostic::new(
                ErrorName::NotImplemented,
                format!("{method} {does}, and the interface it implements says it {says}"),
                done.at,
                done.label(&method, does_word(does)),
            )
            .with_secondary(declared, "the interface declares it here".to_owned())
            .with_help(help);
            diagnostics.push(diagnostic);
        };
        let this = written.params.len();
        let on_this = wanted.receiver.as_ref();
        let passed = written.params.iter().zip(&wanted.params).enumerate();
        let passed = passed.map(|(index, (_, wanted))| (index, Some(wanted), false));
        for (index, wanted, is_this) in passed.chain([(this, on_this, true)]) {
            let name = match (is_this, written.params.get(index)) {
                (false, Some(param)) => names
                    .binding(param.pattern)
                    .map(|name| tree.text(names.variable(name).name.symbol)),
                _ => Some("this"),
            };
            let name = name.unwrap_or("the value");
            let mode = wanted.and_then(|wanted: &Param| wanted.mode.as_ref());
            let mode = mode.map(|mode| mode.node);
            if let (Some(kept), false) = (modes.kept(by, index), mode == Some(Mode::Own)) {
                let help = format!("write `own {name}` in the interface, or keep a copy of it");
                let does = format!("keeps `{name}`");
                report(&does, "only borrows it", kept, help);
            } else if let (Some(changed), None) = (flows.changes((by, index)), mode) {
                let help = format!("write `mut {name}` in the interface");
                let does = format!("changes `{name}`");
                report(&does, "only reads it", changed, help);
            }
        }
        let gives_borrow = types.returns_borrow(by);
        let says_borrow = wanted.result.as_ref().is_some_and(|result| result.is_ref);
        if gives_borrow != says_borrow {
            let (does, says, help) = if gives_borrow {
                (
                    "returns a borrow",
                    "returns an object of its own",
                    "write `ref` before the result type in the interface, or return a copy",
                )
            } else {
                (
                    "returns an object of its own",
                    "returns a borrow",
                    "remove `ref` from the result type in the interface",
                )
            };
            let place = names.method_span(tree, by);
            let diagnostic = Diagnostic::new(
                ErrorName::NotImplemented,
                format!("{method} {does}, and the interface it implements says it {says}"),
                place.expect("a method of a class has a name"),
                format!("{method} {does}"),
            )
            .with_secondary(declared, "the interface declares it here".to_owned())
            .with_help(help.to_owned());
            diagnostics.push(diagnostic);
        }
    }
    diagnostics
}

/// The verb of `does`, which starts with it: "keeps" of "keeps `log`".
fn does_word(does: &str) -> &str {
    does.split(' ').next().unwrap_or(does)
}
