//! The steps one source file goes through.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::codegen::{self, Program};
use crate::diagnostic::{Diagnostic, ErrorName};
use crate::evaluate::{self, Constants};
use crate::flow::{self, Flows};
use crate::link;
use crate::modules;
use crate::names::{self, Names};
use crate::nesting;
use crate::ownership::{self, Ownership};
use crate::parser;
use crate::source::{SourceFile, Span};
use crate::syntax::Tree;
use crate::types::{self, Types};

/// Why a file did not become a program.
#[derive(Debug)]
pub enum BuildError {
    /// The file has errors.
    Rejected(Vec<Diagnostic>),
    /// The file is fine and the program could not be written. The text says
    /// why.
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
            include_str!("../library/array.jolt"),
            "\n",
            include_str!("../library/collection.jolt")
        ),
    ),
    ("std/fs", include_str!("../library/fs.jolt")),
    ("std/os", include_str!("../library/os.jolt")),
    ("std/random", include_str!("../library/random.jolt")),
    ("std/test", include_str!("../library/test.jolt")),
    ("std/time", include_str!("../library/time.jolt")),
];

/// Whether the file at `path` holds tests: its name ends in `.test.jolt`.
// projects #tests
pub fn is_test_file(path: &str) -> bool {
    path.ends_with(".test.jolt")
}

/// Where each part of the text that is read as a whole starts: the file
/// the program starts in, then its other files, then the library.
struct Parts {
    file_end: u32,
    /// The other files of the program, each with where its text starts.
    // projects #modules
    files: Vec<(u32, Arc<SourceFile>)>,
    names: Vec<(String, u32)>,
    modules: Vec<(&'static str, u32)>,
}

impl Parts {
    /// Where the text of the library starts.
    fn library_start(&self) -> u32 {
        self.modules
            .first()
            .map_or(self.file_end, |&(_, start)| start)
    }
}

/// `source` with the other files of its program and the library after
/// it, and where each part starts. `Err` with what is wrong where a file
/// the program imports from cannot be read.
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
    nesting::with_room(|| {
        let (whole, parts) = match whole_program(source) {
            Ok(read) => read,
            Err(diagnostics) => return diagnostics,
        };
        match checked(&whole, &parts) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => of_files(diagnostics, &parts),
        }
    })
}

/// Compiles `source` into the program at `output`.
pub fn build(source: &SourceFile, output: &Path, optimize: bool) -> Result<(), BuildError> {
    nesting::with_room(|| write_program(source, output, optimize))
}

fn write_program(source: &SourceFile, output: &Path, optimize: bool) -> Result<(), BuildError> {
    let (whole, parts) = whole_program(source).map_err(BuildError::Rejected)?;
    let (tree, names, types, ownership, constants, flows) = checked(&whole, &parts)
        .map_err(|diagnostics| BuildError::Rejected(of_files(diagnostics, &parts)))?;
    let Some(main) = types.main() else {
        return Err(BuildError::Rejected(vec![no_main(source)]));
    };
    let source = &whole;
    // concurrency #starting-tasks
    // Both are checked, and are not run yet.
    let unrun = types
        .first_spawn()
        .map(|at| (at, "running a task that `spawn` starts"));
    let of_closure = flows.first_task_of_closure().map(|at| {
        let what = "running a task of a closure that is not waited for where it starts";
        (tree.expr_span(at), what)
    });
    if let Some((at, what)) = unrun.or(of_closure) {
        let not_built = Diagnostic::not_built(at, what)
            .with_help("`jolt check` checks it, and nothing runs it yet".to_owned());
        return Err(BuildError::Rejected(of_files(vec![not_built], &parts)));
    }
    let program = Program {
        source,
        tree: &tree,
        names: &names,
        types: &types,
        ownership: &ownership,
        constants: &constants,
        main,
    };

    let directory = scratch_directory().map_err(BuildError::Failed)?;
    let object = directory.join("program.o");
    let built = codegen::write_object(&program, &object, optimize)
        .and_then(|()| link::link(&object, &directory, output));
    let _ = fs::remove_dir_all(&directory);
    built.map_err(BuildError::Failed)
}

type Checked = (Tree, Names, Types, Ownership, Constants, Flows);

/// `diagnostics` as the text of each file shows them. One in another
/// file of the program is a diagnostic of that file. The file the
/// program starts in ends at `file_end`, and a place in the library is
/// not a place in it.
fn of_files(diagnostics: Vec<Diagnostic>, parts: &Parts) -> Vec<Diagnostic> {
    let library_start = parts.library_start();
    let shown = |diagnostic: Diagnostic| {
        let at = diagnostic.primary.span.start;
        let starts = parts.files.iter().map(|&(start, _)| start);
        let ends = starts.skip(1).chain([library_start]);
        let mut files = parts.files.iter().zip(ends);
        // projects #modules
        let file = files.find(|&(&(start, _), end)| at >= start && at < end);
        match file {
            Some(((start, file), end)) => diagnostic.in_file(Arc::clone(file), *start, end),
            None => diagnostic.within(parts.file_end),
        }
    };
    diagnostics.into_iter().map(shown).collect()
}

/// Takes `source`, a file with the other `parts` of its program after
/// it, through every check.
fn checked(source: &SourceFile, parts: &Parts) -> Result<Checked, Vec<Diagnostic>> {
    let mut parsed = parser::parse(source);
    if !parsed.diagnostics.is_empty() {
        return Err(parsed.diagnostics);
    }
    parsed.tree.set_libraries(parts.modules.clone());
    // projects #modules
    parsed.tree.set_files(parts.names.clone());
    // projects #tests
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
    flows.without_unmatched(|subject| types.covers_every_value(subject));
    // The ownership rules are checked against types that have no errors.
    let mut ownership = ownership::check(&parsed.tree, &names, &types, &flows);
    if !ownership.diagnostics.is_empty() {
        return Err(in_order(std::mem::take(&mut ownership.diagnostics)));
    }
    // projects #modules
    // A constant is worked out by code that has passed every check.
    let constants = evaluate::constants(&parsed.tree, &names, &types)?;
    Ok((parsed.tree, names, types, ownership, constants, flows))
}

/// `diagnostics` in the order of the places they report, each once: a
/// function that is copied for the classes it is used with is read once
/// for each, and what is wrong in it is wrong in every copy.
// objects #interfaces-with-methods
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

/// Makes an empty folder for the files of one build.
fn scratch_directory() -> Result<PathBuf, String> {
    static BUILDS: AtomicU32 = AtomicU32::new(0);
    let build = BUILDS.fetch_add(1, Ordering::Relaxed);
    let directory = env::temp_dir().join(format!("jolt-{}-{build}", process::id()));
    fs::create_dir_all(&directory)
        .map_err(|error| format!("cannot make `{}`: {error}", directory.display()))?;
    Ok(directory)
}
