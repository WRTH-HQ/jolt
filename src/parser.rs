//! Turns one source file into a syntax tree.
//!
//! The parser keeps going after an error: it skips to the next statement and
//! reports one error for the statement it could not read.

mod core;
mod declaration;
mod expression;
mod pattern;
mod statement;
mod types;

pub use core::{Parsed, parse};
