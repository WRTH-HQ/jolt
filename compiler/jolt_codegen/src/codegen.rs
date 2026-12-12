//! LLVM code for a program that passed every check.
//!
//! The generator trusts the checker: it asks [`Types`](jolt_sema::types::Types)
//! for each type and never decides one itself.

mod array;
mod array_method;
mod atomic;
mod boxed;
mod bug;
mod callback;
mod channel;
mod conversion;
mod coroutine;
mod count;
mod debug;
mod expression;
mod failure;
mod fixed_array;
mod generator;
mod hash;
mod isolate;
mod json;
mod lent;
mod math;
mod mem;
mod number;
mod object;
mod optional;
mod pattern;
mod pointer;
mod scope;
mod shared;
mod spawn;
mod statement;
mod string;
mod task;
mod task_group;
mod together;
mod union;
mod view;

pub use generator::{Program, write_object};
