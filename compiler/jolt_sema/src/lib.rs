//! Semantic analysis crate for Jolt: name resolution, control flow,
//! type checking, ownership/borrowing, compile-time evaluation, and
//! freestanding checks.

pub mod evaluate;
pub mod flow;
pub mod freestanding;
pub mod names;
pub mod ownership;
pub mod path;
pub mod permissions;
pub mod pipeline;
pub mod types;
