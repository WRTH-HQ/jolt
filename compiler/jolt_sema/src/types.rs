//! Whether every expression in a file has a type, and fits the place it is
//! used in.

mod annotation;
mod array;
mod atomic;
mod bits;
mod callback;
mod channel;
mod checker;
mod class;
mod cleanup;
mod closure;
mod constant;
mod conversion;
mod enums;
mod expression;
mod failure;
mod fixed_array;
mod generic;
mod interface;
mod json;
mod lazy;
mod math;
mod mem;
mod narrowing;
mod number;
mod object;
mod optional;
mod pattern;
mod pointer;
mod promise;
mod result;
mod shared;
mod statement;
mod string;
mod string_set;
mod task_group;
mod ty;
mod undecided;
mod union;
mod view;

pub use array::ArrayMake;
pub use checker::{Types, check};
pub use class::Start;
pub use conversion::number_type_named;
pub use enums::EnumValue;
pub use failure::Outcome;
pub use interface::Implemented;
pub use json::JsonCall;
pub use mem::{AsmCall, MemCall};
pub use object::Field;
pub use ty::{
    Array, Atomic, Callable, Channel, FixedArray, Integer, Object, Optional, Type, Union, ViewKind,
};
pub use union::Kind;
