//! The steps one source file goes through to become a native executable.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::codegen::{self, Program};
use crate::link;
use jolt_sema::pipeline;
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::nesting;
use jolt_syntax::project::RuntimeMode;
use jolt_syntax::source::{SourceFile, Span};

pub use jolt_sema::pipeline::is_test_file;

/// Build settings for compiling one program.
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub optimize: bool,
    pub runtime: RuntimeMode,
    pub link_args: Vec<String>,
    pub runtime_lib: Option<PathBuf>,
}

/// Why a file did not become a program.
#[derive(Debug)]
pub enum BuildError {
    Rejected(Vec<Diagnostic>),
    Failed(String),
}

/// Everything wrong with `source`, in the order it is written. A file that
/// cannot be read as Jolt gets its syntax errors only.
pub fn check(source: &SourceFile) -> Vec<Diagnostic> {
    check_with(source, RuntimeMode::Default)
}

/// Everything wrong with `source` under `runtime`, in the order it is written.
pub fn check_with(source: &SourceFile, runtime: RuntimeMode) -> Vec<Diagnostic> {
    nesting::with_room(|| {
        let (whole, parts) = match pipeline::whole_program(source) {
            Ok(read) => read,
            Err(diagnostics) => return diagnostics,
        };
        match pipeline::checked(&whole, &parts, runtime) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => pipeline::of_files(diagnostics, &parts),
        }
    })
}

/// Compiles `source` into the program at `output`.
pub fn build(source: &SourceFile, output: &Path, optimize: bool) -> Result<(), BuildError> {
    build_with(
        source,
        output,
        Options {
            optimize,
            runtime: RuntimeMode::Default,
            ..Options::default()
        },
    )
}

/// Compiles `source` into the program at `output` with `options`.
pub fn build_with(source: &SourceFile, output: &Path, options: Options) -> Result<(), BuildError> {
    nesting::with_room(|| write_program(source, output, options))
}

fn write_program(source: &SourceFile, output: &Path, options: Options) -> Result<(), BuildError> {
    let (whole, parts) = pipeline::whole_program(source).map_err(BuildError::Rejected)?;
    let (tree, names, types, ownership, constants) =
        pipeline::checked(&whole, &parts, options.runtime)
            .map_err(|diagnostics| BuildError::Rejected(pipeline::of_files(diagnostics, &parts)))?;
    let Some(main) = types.main() else {
        return Err(BuildError::Rejected(vec![no_main(source)]));
    };
    let no_runtime = options.runtime == RuntimeMode::None;
    let source = &whole;
    let program = Program {
        source,
        parts: &parts,
        tree: &tree,
        names: &names,
        types: &types,
        ownership: &ownership,
        constants: &constants,
        main: Some(main),
        no_runtime,
    };

    let directory = scratch_directory().map_err(BuildError::Failed)?;
    let object = directory.join("program.o");
    let built = codegen::write_object(&program, &object, options.optimize).and_then(|()| {
        if no_runtime {
            link::link_freestanding(&object, output, options.optimize, &options.link_args)
        } else {
            link::link(
                &object,
                &directory,
                output,
                options.optimize,
                &options.link_args,
                options.runtime_lib.as_deref(),
            )
        }
    });
    let _ = fs::remove_dir_all(&directory);
    built.map_err(BuildError::Failed)
}

/// Compiles `source` into a relocatable object file at `object` without linking.
/// Library files without `main` are allowed so `@extern("C")` exports can be
/// archived into static libraries.
pub fn build_object(
    source: &SourceFile,
    object: &Path,
    options: Options,
) -> Result<(), BuildError> {
    nesting::with_room(|| {
        let (whole, parts) = pipeline::whole_program(source).map_err(BuildError::Rejected)?;
        let (tree, names, types, ownership, constants) =
            pipeline::checked(&whole, &parts, options.runtime).map_err(|diagnostics| {
                BuildError::Rejected(pipeline::of_files(diagnostics, &parts))
            })?;
        let program = Program {
            source: &whole,
            parts: &parts,
            tree: &tree,
            names: &names,
            types: &types,
            ownership: &ownership,
            constants: &constants,
            main: types.main(),
            no_runtime: options.runtime == RuntimeMode::None,
        };
        codegen::write_object(&program, object, options.optimize).map_err(BuildError::Failed)
    })
}

// projects #the-program-entry
fn no_main(source: &SourceFile) -> Diagnostic {
    let end = source.text().len() as u32;
    Diagnostic::new(
        ErrorName::NoMain,
        "a program starts in `main`, and this file has no `main`".to_owned(),
        Span::new(end, end),
        "the file ends with no `main` declared".to_owned(),
    )
    .with_help("add `function main() { ... }`".to_owned())
}

fn scratch_directory() -> Result<PathBuf, String> {
    static BUILDS: AtomicU32 = AtomicU32::new(0);
    let build = BUILDS.fetch_add(1, Ordering::Relaxed);
    let directory = env::temp_dir().join(format!("jolt-{}-{build}", process::id()));
    fs::create_dir_all(&directory)
        .map_err(|error| format!("cannot make `{}`: {error}", directory.display()))?;
    Ok(directory)
}
