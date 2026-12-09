//! The steps one source file goes through.

use crate::diagnostic::Diagnostic;
use crate::names;
use crate::parser;
use crate::source::SourceFile;

/// Everything wrong with `source`, in the order it is written. A file that
/// cannot be read as Jolt gets its syntax errors only.
pub fn check(source: &SourceFile) -> Vec<Diagnostic> {
    let parsed = parser::parse(source);
    if !parsed.diagnostics.is_empty() {
        return parsed.diagnostics;
    }
    names::resolve(&parsed.tree).diagnostics
}
