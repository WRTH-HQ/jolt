//! The Jolt compiler facade used by the `jolt` CLI and integration tests.

pub use jolt_codegen::compile;
pub use jolt_fmt as format;
pub use jolt_syntax::{diagnostic, parser, project, source, syntax};
