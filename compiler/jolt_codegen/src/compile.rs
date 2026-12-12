//! The steps one source file goes through.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::codegen::{self, Program};
use crate::link;
use jolt_sema::evaluate::{self, Constants};
use jolt_sema::flow;
use jolt_sema::freestanding;
use jolt_sema::names::{self, Names};
use jolt_sema::ownership::{self, Ownership};
use jolt_sema::types::{self, Types};
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::modules;
use jolt_syntax::nesting;
use jolt_syntax::parser;
use jolt_syntax::project::RuntimeMode;
use jolt_syntax::source::{SourceFile, Span};
use jolt_syntax::syntax::Tree;

/// Build settings for compiling one program.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    pub optimize: bool,
    pub runtime: RuntimeMode,
}

/// Why a file did not become a program.
#[derive(Debug)]
pub enum BuildError {
    Rejected(Vec<Diagnostic>),
    Failed(String),
}

/// The part of the library that is written in Jolt, one module after
/// another: the name a program imports each by, and its text. The one
/// with no name holds what every program has without an import: the
/// methods of arrays, `Map` and `Set`. The library is read after every
/// file, as if the file ended with it.
const LIBRARY: &[(&str, &str)] = &[
    (
        "",
        concat!(
            include_str!("../../../std/core/array.jolt"),
            "\n",
            include_str!("../../../std/core/collection.jolt")
        ),
    ),
    ("std/fs", include_str!("../../../std/fs.jolt")),
    ("std/json", include_str!("../../../std/json.jolt")),
    ("std/math", include_str!("../../../std/math.jolt")),
    ("std/mem", include_str!("../../../std/mem.jolt")),
    ("std/net", include_str!("../../../std/net.jolt")),
    ("std/os", include_str!("../../../std/os.jolt")),
    ("std/random", include_str!("../../../std/random.jolt")),
    ("std/test", include_str!("../../../std/test.jolt")),
    ("std/time", include_str!("../../../std/time.jolt")),
];

/// Whether the file at `path` holds tests: its name ends in `.test.jolt`.
// projects #tests
pub fn is_test_file(path: &str) -> bool {
    path.ends_with(".test.jolt")
}

struct Parts {
    file_end: u32,
    // projects #modules
    files: Vec<(u32, Arc<SourceFile>)>,
    names: Vec<(String, u32)>,
    modules: Vec<(&'static str, u32)>,
}

impl Parts {
    fn library_start(&self) -> u32 {
        self.modules
            .first()
            .map_or(self.file_end, |&(_, start)| start)
    }
}

fn whole_program(source: &SourceFile) -> Result<(SourceFile, Parts), Vec<Diagnostic>> {
    let others = modules::of_program(source).map_err(|unread| {
        let file = unread.file.map(Arc::new);
        let shown = |diagnostic: Diagnostic| match &file {
            Some(file) => diagnostic.of_file(Arc::clone(file)),
            None => diagnostic,
        };
        unread
            .diagnostics
            .into_iter()
            .map(shown)
            .collect::<Vec<_>>()
    })?;
    let mut whole = source.text().to_owned();
    let file_end = whole.len() as u32;
    let (mut files, mut names) = (Vec::new(), Vec::new());
    for other in others {
        whole.push('\n');
        let start = whole.len() as u32;
        whole.push_str(other.source.text());
        names.push((other.name, start));
        files.push((start, Arc::new(other.source)));
    }
    let mut modules = Vec::new();
    for &(name, text) in LIBRARY {
        whole.push('\n');
        modules.push((name, whole.len() as u32));
        whole.push_str(text);
    }
    let whole = SourceFile::new(source.path().to_owned(), whole);
    let whole = whole.expect("a program leaves room for the library");
    let parts = Parts {
        file_end,
        files,
        names,
        modules,
    };
    Ok((whole, parts))
}

/// Everything wrong with `source`, in the order it is written. A file that
/// cannot be read as Jolt gets its syntax errors only.
pub fn check(source: &SourceFile) -> Vec<Diagnostic> {
    check_with(source, RuntimeMode::Default)
}

/// Everything wrong with `source` under `runtime`, in the order it is written.
pub fn check_with(source: &SourceFile, runtime: RuntimeMode) -> Vec<Diagnostic> {
    nesting::with_room(|| {
        let (whole, parts) = match whole_program(source) {
            Ok(read) => read,
            Err(diagnostics) => return diagnostics,
        };
        match checked(&whole, &parts, runtime) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => of_files(diagnostics, &parts),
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
        },
    )
}

/// Compiles `source` into the program at `output` with `options`.
pub fn build_with(source: &SourceFile, output: &Path, options: Options) -> Result<(), BuildError> {
    nesting::with_room(|| write_program(source, output, options))
}

fn write_program(source: &SourceFile, output: &Path, options: Options) -> Result<(), BuildError> {
    let (whole, parts) = whole_program(source).map_err(BuildError::Rejected)?;
    let (tree, names, types, ownership, constants) = checked(&whole, &parts, options.runtime)
        .map_err(|diagnostics| BuildError::Rejected(of_files(diagnostics, &parts)))?;
    let Some(main) = types.main() else {
        return Err(BuildError::Rejected(vec![no_main(source)]));
    };
    let no_runtime = options.runtime == RuntimeMode::None;
    let source = &whole;
    let program = Program {
        source,
        tree: &tree,
        names: &names,
        types: &types,
        ownership: &ownership,
        constants: &constants,
        main,
        no_runtime,
    };

    let directory = scratch_directory().map_err(BuildError::Failed)?;
    let object = directory.join("program.o");
    let built = codegen::write_object(&program, &object, options.optimize).and_then(|()| {
        if no_runtime {
            link::link_freestanding(&object, output)
        } else {
            link::link(&object, &directory, output)
        }
    });
    let _ = fs::remove_dir_all(&directory);
    built.map_err(BuildError::Failed)
}

type Checked = (Tree, Names, Types, Ownership, Constants);

fn of_files(diagnostics: Vec<Diagnostic>, parts: &Parts) -> Vec<Diagnostic> {
    let library_start = parts.library_start();
    let shown = |diagnostic: Diagnostic| {
        let at = diagnostic.primary.span.start;
        let starts = parts.files.iter().map(|&(start, _)| start);
        let ends = starts.skip(1).chain([library_start]);
        let mut files = parts.files.iter().zip(ends);
        let file = files.find(|&(&(start, _), end)| at >= start && at < end);
        match file {
            Some(((start, file), end)) => diagnostic.in_file(Arc::clone(file), *start, end),
            None => diagnostic.within(parts.file_end),
        }
    };
    diagnostics.into_iter().map(shown).collect()
}

fn checked(
    source: &SourceFile,
    parts: &Parts,
    runtime: RuntimeMode,
) -> Result<Checked, Vec<Diagnostic>> {
    let mut parsed = parser::parse(source);
    if !parsed.diagnostics.is_empty() {
        return Err(parsed.diagnostics);
    }
    parsed.tree.set_libraries(parts.modules.clone());
    parsed.tree.set_files(parts.names.clone());
    if is_test_file(source.path()) {
        parsed.tree.tests_as_main(parts.file_end);
    }
    let mut methods = flow::Methods::new();
    // types #arrays-map-and-set
    let mut effects = flow::Effects::new();
    let (mut names, mut flows, mut types) = loop {
        let names = names::resolve(&parsed.tree);
        // objects #classes
        // Which method a call runs is known from the type of its object,
        // and what a function does to its arguments is known from the
        // methods it calls. The file is read until the two agree.
        let (flows, types) = loop {
            let flows = flow::read(&parsed.tree, &names, &methods, &effects);
            let types = types::check(&parsed.tree, &names, &flows);
            if *types.methods_called() == methods && *types.effects() == effects {
                break (flows, types);
            }
            methods.clone_from(types.methods_called());
            effects.clone_from(types.effects());
        };
        // objects #interfaces-with-methods
        // A function that takes an object of any class an interface fits
        // is copied for each class it is passed, and each copy is read as
        // a function of its own. A copy can need another.
        let mut copied = false;
        for (function, made_for) in types.instances_wanted() {
            let before = parsed.tree.instances().len();
            parsed.tree.instance(*function, made_for);
            copied |= parsed.tree.instances().len() > before;
        }
        // objects #generics
        for (class, made_for) in types.class_instances_wanted() {
            let before = parsed.tree.class_instances().len();
            parsed.tree.class_instance(*class, made_for);
            copied |= parsed.tree.class_instances().len() > before;
        }
        if !copied {
            break (names, flows, types);
        }
    };
    let mut diagnostics = std::mem::take(&mut types.diagnostics);
    diagnostics.append(&mut names.diagnostics);
    if !diagnostics.is_empty() {
        return Err(in_order(diagnostics));
    }
    if runtime == RuntimeMode::None {
        let runtime_errors = freestanding::check(&parsed.tree, &names, &types);
        if !runtime_errors.is_empty() {
            return Err(in_order(runtime_errors));
        }
    }
    flows.without_unmatched(|subject| types.covers_every_value(subject));
    // The ownership rules are checked against types that have no errors.
    let mut ownership = ownership::check(&parsed.tree, &names, &types, &flows);
    if !ownership.diagnostics.is_empty() {
        return Err(in_order(std::mem::take(&mut ownership.diagnostics)));
    }
    // A constant is worked out by code that has passed every check.
    let constants = evaluate::constants(&parsed.tree, &names, &types)?;
    Ok((parsed.tree, names, types, ownership, constants))
}

fn in_order(mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics.sort_by_key(|diagnostic| diagnostic.primary.span.start);
    diagnostics.dedup_by(|second, first| second.repeats(first));
    diagnostics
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
