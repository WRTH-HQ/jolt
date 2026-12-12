//! Frontend syntax crate for Jolt: source files, diagnostics, lexer, parser,
//! AST, module loading, and `jolt.json` project settings.

pub mod diagnostic;
pub mod lexer;
pub mod library;
pub mod literal;
pub mod modules;
pub mod nesting;
pub mod parser;
pub mod project;
pub mod source;
pub mod syntax;
pub mod token;
