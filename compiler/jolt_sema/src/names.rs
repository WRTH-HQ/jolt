//! Which declaration each name in a file refers to.
//!
//! Every name in an expression or a type is looked up once, here. The other
//! modules ask [`Names`] and never search a scope themselves.

mod resolver;
mod scope;
mod table;

pub use resolver::resolve;
pub use table::{
    Builtin, BuiltinType, Definition, Generic, Global, GlobalType, Names, TasksOfMap, Together,
    TypeDefinition, VariableId,
};
