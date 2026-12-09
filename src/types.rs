//! Whether every expression in a file has a type, and fits the place it is
//! used in.

mod annotation;
mod checker;
mod expression;
mod statement;
mod ty;

pub use checker::{Types, check};
pub use ty::Type;
