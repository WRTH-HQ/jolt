//! Whether every expression in a file has a type, and fits the place it is
//! used in.

mod annotation;
mod bits;
mod checker;
mod expression;
mod number;
mod object;
mod statement;
mod string;
mod ty;
mod undecided;

pub use checker::{Types, check};
pub use ty::{Integer, Object, Type};
