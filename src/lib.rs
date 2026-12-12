//! The Jolt compiler.

mod codegen;
pub mod compile;
pub mod diagnostic;
mod evaluate;
mod flow;
pub mod format;
mod freestanding;
mod lexer;
mod library;
mod link;
mod literal;
mod modules;
mod names;
mod nesting;
mod ownership;
pub mod parser;
mod path;
pub mod project;
pub mod source;
pub mod syntax;
mod token;
mod types;
