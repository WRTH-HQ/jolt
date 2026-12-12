//! Shared semantic analysis pipeline: loads imported modules and `std/`,
//! parses, resolves names, checks types, ownership, freestanding rules, and
//! evaluates compile-time constants. Used by both `jolt_codegen` and `jolt_lsp`.

use std::sync::Arc;

use jolt_syntax::diagnostic::Diagnostic;
use jolt_syntax::modules::{self, PackageInfo};
use jolt_syntax::nesting;
use jolt_syntax::parser;
use jolt_syntax::project::RuntimeMode;
use jolt_syntax::source::SourceFile;
use jolt_syntax::syntax::Tree;

use crate::evaluate::{self, Constants};
use crate::flow;
use crate::freestanding;
use crate::names::{self, Names};
use crate::ownership::{self, Ownership};
use crate::permissions;
use crate::types::{self, Types};

/// The standard library modules written in Jolt, loaded after every program.
pub const LIBRARY: &[(&str, &str)] = &[
    (
        "",
        concat!(
            include_str!("../../../std/core/array.jt"),
            "\n",
            include_str!("../../../std/core/collection.jt")
        ),
    ),
    (
        "std/collections",
        include_str!("../../../std/collections.jt"),
    ),
    ("std/crypto", include_str!("../../../std/crypto.jt")),
    ("std/fs", include_str!("../../../std/fs.jt")),
    ("std/io", include_str!("../../../std/io.jt")),
    ("std/json", include_str!("../../../std/json.jt")),
    ("std/math", include_str!("../../../std/math.jt")),
    ("std/mem", include_str!("../../../std/mem.jt")),
    ("std/net", include_str!("../../../std/net.jt")),
    ("std/os", include_str!("../../../std/os.jt")),
    ("std/path", include_str!("../../../std/path.jt")),
    ("std/process", include_str!("../../../std/process.jt")),
    ("std/random", include_str!("../../../std/random.jt")),
    ("std/regex", include_str!("../../../std/regex.jt")),
    ("std/test", include_str!("../../../std/test.jt")),
    ("std/time", include_str!("../../../std/time.jt")),
    ("std/http", include_str!("../../../std/http.jt")),
];

/// Standard library module names available to user imports.
pub fn std_module_names() -> impl Iterator<Item = &'static str> {
    LIBRARY
        .iter()
        .filter_map(|&(name, _)| (!name.is_empty()).then_some(name))
}

/// Whether the file at `path` holds tests: its name ends in `.test.jt`.
// projects #tests
pub fn is_test_file(path: &str) -> bool {
    path.ends_with(".test.jt")
}

/// Byte offsets of the entry file, imported files, and embedded stdlib modules
/// inside the concatenated `SourceFile`.
pub struct Parts {
    pub file_end: u32,
    pub files: Vec<(u32, Arc<SourceFile>)>,
    pub names: Vec<(String, u32)>,
    pub modules: Vec<(&'static str, u32)>,
    pub packages: Vec<(u32, u32, PackageInfo)>,
}

impl Parts {
    pub fn library_start(&self) -> u32 {
        self.modules
            .first()
            .map_or(self.file_end, |&(_, start)| start)
    }

    /// Maps a byte offset inside the concatenated `SourceFile` back to
    /// `(file_path, local_byte_offset)` when it belongs to the entry file or
    /// one of its imported local files. Returns `None` for embedded `std/` code.
    pub fn locate(&self, entry_path: &str, offset: u32) -> Option<(String, u32)> {
        if offset < self.file_end {
            return Some((entry_path.to_owned(), offset));
        }
        let library_start = self.library_start();
        let starts = self.files.iter().map(|&(start, _)| start);
        let ends = starts.skip(1).chain([library_start]);
        for (&(start, ref file), end) in self.files.iter().zip(ends) {
            if offset >= start && offset < end {
                return Some((file.path().to_owned(), offset - start));
            }
        }
        None
    }
}

/// Output of full compiler checking (with zero errors), ready for codegen.
pub type Checked = (Tree, Names, Types, Ownership, Constants);

/// Output of semantic analysis for editor/LSP queries (preserves partial `Tree`,
/// `Names`, and `Types` even when diagnostics are present).
pub struct Analysis {
    pub whole: SourceFile,
    pub parts: Parts,
    pub tree: Option<Tree>,
    pub names: Option<Names>,
    pub types: Option<Types>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Loads `source`, all transitively imported local `.jt` files, and the
/// embedded `std/` library into a single concatenated `SourceFile`.
pub fn whole_program(source: &SourceFile) -> Result<(SourceFile, Parts), Vec<Diagnostic>> {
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
    let (mut files, mut names, mut packages) = (Vec::new(), Vec::new(), Vec::new());
    for other in others {
        whole.push('\n');
        let start = whole.len() as u32;
        whole.push_str(other.source.text());
        let end = whole.len() as u32;
        if let Some(pkg) = other.package {
            packages.push((start, end, pkg));
        }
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
        packages,
    };
    Ok((whole, parts))
}

/// Maps concatenated-buffer diagnostics back to their original source files.
pub fn of_files(diagnostics: Vec<Diagnostic>, parts: &Parts) -> Vec<Diagnostic> {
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

/// Runs the full checking pipeline and returns either `Checked` or diagnostics.
pub fn checked(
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
    let (mut names, mut flows, mut types) = resolve_and_typecheck(&mut parsed.tree);
    let mut diagnostics = std::mem::take(&mut types.diagnostics);
    diagnostics.append(&mut names.diagnostics);
    if !diagnostics.is_empty() {
        return Err(in_order(diagnostics));
    }
    let perm_errors = permissions::check(&parsed.tree, &names, parts);
    if !perm_errors.is_empty() {
        return Err(in_order(perm_errors));
    }
    if runtime == RuntimeMode::None {
        let runtime_errors = freestanding::check(&parsed.tree, &names, &types);
        if !runtime_errors.is_empty() {
            return Err(in_order(runtime_errors));
        }
    }
    flows.without_unmatched(|subject| types.covers_every_value(subject));
    let mut ownership = ownership::check(&parsed.tree, &names, &types, &flows);
    if !ownership.diagnostics.is_empty() {
        return Err(in_order(std::mem::take(&mut ownership.diagnostics)));
    }
    let constants = evaluate::constants(&parsed.tree, &names, &types)?;
    Ok((parsed.tree, names, types, ownership, constants))
}

/// Runs analysis for editor/LSP tooling, returning partial `Tree`, `Names`, and
/// `Types` alongside mapped diagnostics even when errors are present.
pub fn analyze(source: &SourceFile, runtime: RuntimeMode) -> Analysis {
    nesting::with_room(|| {
        let (whole, parts) = match whole_program(source) {
            Ok(read) => read,
            Err(diagnostics) => {
                let empty = Parts {
                    file_end: source.text().len() as u32,
                    files: Vec::new(),
                    names: Vec::new(),
                    modules: Vec::new(),
                    packages: Vec::new(),
                };
                return Analysis {
                    whole: SourceFile::new(source.path().to_owned(), source.text().to_owned())
                        .expect("source already valid"),
                    parts: empty,
                    tree: None,
                    names: None,
                    types: None,
                    diagnostics,
                };
            }
        };
        let mut parsed = parser::parse(&whole);
        if !parsed.diagnostics.is_empty() {
            let diagnostics = of_files(parsed.diagnostics, &parts);
            return Analysis {
                whole,
                parts,
                tree: Some(parsed.tree),
                names: None,
                types: None,
                diagnostics,
            };
        }
        parsed.tree.set_libraries(parts.modules.clone());
        parsed.tree.set_files(parts.names.clone());
        if is_test_file(whole.path()) {
            parsed.tree.tests_as_main(parts.file_end);
        }
        let (mut names, mut flows, mut types) = resolve_and_typecheck(&mut parsed.tree);
        let mut diagnostics = std::mem::take(&mut types.diagnostics);
        diagnostics.append(&mut names.diagnostics);
        if !diagnostics.is_empty() {
            let diagnostics = of_files(in_order(diagnostics), &parts);
            return Analysis {
                whole,
                parts,
                tree: Some(parsed.tree),
                names: Some(names),
                types: Some(types),
                diagnostics,
            };
        }
        let perm_errors = permissions::check(&parsed.tree, &names, &parts);
        if !perm_errors.is_empty() {
            let diagnostics = of_files(in_order(perm_errors), &parts);
            return Analysis {
                whole,
                parts,
                tree: Some(parsed.tree),
                names: Some(names),
                types: Some(types),
                diagnostics,
            };
        }
        if runtime == RuntimeMode::None {
            let runtime_errors = freestanding::check(&parsed.tree, &names, &types);
            if !runtime_errors.is_empty() {
                let diagnostics = of_files(in_order(runtime_errors), &parts);
                return Analysis {
                    whole,
                    parts,
                    tree: Some(parsed.tree),
                    names: Some(names),
                    types: Some(types),
                    diagnostics,
                };
            }
        }
        flows.without_unmatched(|subject| types.covers_every_value(subject));
        let mut ownership = ownership::check(&parsed.tree, &names, &types, &flows);
        if !ownership.diagnostics.is_empty() {
            let diagnostics =
                of_files(in_order(std::mem::take(&mut ownership.diagnostics)), &parts);
            return Analysis {
                whole,
                parts,
                tree: Some(parsed.tree),
                names: Some(names),
                types: Some(types),
                diagnostics,
            };
        }
        let diagnostics = match evaluate::constants(&parsed.tree, &names, &types) {
            Ok(_) => Vec::new(),
            Err(errors) => of_files(errors, &parts),
        };
        Analysis {
            whole,
            parts,
            tree: Some(parsed.tree),
            names: Some(names),
            types: Some(types),
            diagnostics,
        }
    })
}

fn resolve_and_typecheck(tree: &mut Tree) -> (Names, flow::Flows, Types) {
    let mut methods = flow::Methods::new();
    let mut effects = flow::Effects::new();
    loop {
        let names = names::resolve(tree);
        let (flows, types) = loop {
            let flows = flow::read(tree, &names, &methods, &effects);
            let types = types::check(tree, &names, &flows);
            if *types.methods_called() == methods && *types.effects() == effects {
                break (flows, types);
            }
            methods.clone_from(types.methods_called());
            effects.clone_from(types.effects());
        };
        let mut copied = false;
        for (function, made_for) in types.instances_wanted() {
            let before = tree.instances().len();
            tree.instance(*function, made_for);
            copied |= tree.instances().len() > before;
        }
        for (class, made_for) in types.class_instances_wanted() {
            let before = tree.class_instances().len();
            tree.class_instance(*class, made_for);
            copied |= tree.class_instances().len() > before;
        }
        if !copied {
            return (names, flows, types);
        }
    }
}

fn in_order(mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics.sort_by_key(|diagnostic| diagnostic.primary.span.start);
    diagnostics.dedup_by(|second, first| second.repeats(first));
    diagnostics
}
