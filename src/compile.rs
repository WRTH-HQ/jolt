//! The steps one source file goes through.

use crate::diagnostic::Diagnostic;
use crate::names;
use crate::parser;
use crate::source::SourceFile;
use crate::types;

/// Everything wrong with `source`, in the order it is written. A file that
/// cannot be read as Jolt gets its syntax errors only.
pub fn check(source: &SourceFile) -> Vec<Diagnostic> {
    let parsed = parser::parse(source);
    if !parsed.diagnostics.is_empty() {
        return parsed.diagnostics;
    }
    let names = names::resolve(&parsed.tree);
    let mut diagnostics = types::check(&parsed.tree, &names);
    diagnostics.extend(names.diagnostics);
    diagnostics.sort_by_key(|diagnostic| diagnostic.primary.span.start);
    diagnostics
}
