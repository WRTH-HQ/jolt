//! Writes a source file out again in the one standard layout.

mod doc;
mod expression;
mod formatter;
mod function;
mod statement;
mod types;

pub use formatter::{FormatError, format};
