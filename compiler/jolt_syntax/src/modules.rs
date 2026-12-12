//! The files of a program: which file an import names, and the files a
//! program is made of besides the one it starts in, in an order in
//! which each comes after the files it imports from.
// projects #modules

use std::fs;
use std::path::{Path, PathBuf};

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::parser;
use crate::project::{self, Config, Dependency, Permission};
use crate::source::{SourceFile, Span};
use crate::syntax::{Stmt, Tree};

/// The name the file a program starts in goes by.
pub const ENTRY: &str = "./";

/// Metadata for a file belonging to a dependency package declared in `jolt.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageInfo {
    pub name: String,
    pub version: Option<String>,
    pub allow: Vec<Permission>,
}

/// A file of a program other than the one it starts in.
#[derive(Debug)]
pub struct File {
    /// The module key used to resolve imports pointing at this file:
    /// `./path` for local files or `pkg[/subpath]` for package files.
    pub name: String,
    pub source: SourceFile,
    pub package: Option<PackageInfo>,
}

/// What stops the files of a program from being read: errors in the
/// file the program starts in, or errors in one of the others.
pub struct Unread {
    pub diagnostics: Vec<Diagnostic>,
    pub file: Option<SourceFile>,
}

/// The name of the file that `source`, the text after `from` in an
/// import written in the file named `importer`, stands for. `None` for
/// what names no local file of the program: a module of the library or a
/// dependency.
pub fn named_by(importer: &str, source: &str) -> Option<String> {
    if !source.starts_with("./") && !source.starts_with("../") {
        return None;
    }
    let folder = importer.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut parts: Vec<&str> = folder.split('/').filter(|part| *part != ".").collect();
    let source = source.strip_suffix(".jt").unwrap_or(source);
    for part in source.split('/') {
        match part {
            "." | "" => {}
            // A folder above the one the program starts in keeps its dots.
            ".." if parts.last().is_none_or(|last| *last == "..") => parts.push(".."),
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.retain(|part| !part.is_empty());
    Some(format!("./{}", parts.join("/")))
}

/// Resolves an import `source` written inside `importer` to a module key,
/// supporting both relative `./` imports (in the entry app or inside a package)
/// and bare dependency package specifiers (`"pkg"` or `"pkg/sub"`).
pub fn resolve_module_name(importer: &str, source: &str) -> Option<String> {
    if source.starts_with("std/") {
        return None;
    }
    if source.starts_with("./") || source.starts_with("../") {
        if importer.starts_with("./") {
            return named_by(importer, source);
        }
        let pkg = importer.split('/').next().unwrap_or(importer);
        let sub_folder = match importer.split_once('/') {
            Some((_, rest)) => rest.rsplit_once('/').map_or("", |(folder, _)| folder),
            None => "",
        };
        let mut parts: Vec<&str> = sub_folder
            .split('/')
            .filter(|p| !p.is_empty() && *p != ".")
            .collect();
        let source = source.strip_suffix(".jt").unwrap_or(source);
        for part in source.split('/') {
            match part {
                "." | "" => {}
                ".." => {
                    parts.pop();
                }
                part => parts.push(part),
            }
        }
        if parts.is_empty() {
            return Some(pkg.to_owned());
        }
        return Some(format!("{pkg}/{}", parts.join("/")));
    }
    Some(source.strip_suffix(".jt").unwrap_or(source).to_owned())
}

fn imports_of(tree: &Tree) -> Vec<(String, Span)> {
    let imports = tree
        .root()
        .iter()
        .filter_map(|&stmt| match tree.stmt(stmt) {
            Stmt::Import(import) => {
                let source = tree.text(import.source);
                let source = source.trim_matches(|quote| quote == '"' || quote == '\'');
                Some((source.to_owned(), tree.stmt_span(stmt)))
            }
            Stmt::ExportList {
                source: Some(source),
                ..
            } => {
                let source = tree.text(*source);
                let source = source.trim_matches(|quote| quote == '"' || quote == '\'');
                Some((source.to_owned(), tree.stmt_span(stmt)))
            }
            _ => None,
        });
    imports.collect()
}

/// The files of the program that starts in `entry`, besides `entry`:
/// each file an import names, and the files those import, once each. A
/// file comes after every file it imports from.
pub fn of_program(entry: &SourceFile) -> Result<Vec<File>, Unread> {
    let parsed = parser::parse(entry);
    let mut files = Vec::new();
    if !parsed.diagnostics.is_empty() {
        // The file is read again as a whole, and reports its errors then.
        return Ok(files);
    }
    let entry_path = Path::new(entry.path());
    let folder = entry_path.parent().unwrap_or(Path::new(""));
    let (project_root, deps) = match project::find(entry_path) {
        Ok(Some((manifest, config))) => {
            let root = manifest
                .parent()
                .map_or_else(|| folder.to_path_buf(), Path::to_path_buf);
            (root, config.dependencies)
        }
        _ => (folder.to_path_buf(), Vec::new()),
    };
    let root_ctx = ScopeContext {
        dir: folder.to_path_buf(),
        project_root,
        deps,
        package: None,
    };
    let mut reader = Reader {
        files: &mut files,
        being_read: vec![ENTRY.to_owned()],
    };
    reader
        .imported_by(ENTRY, &parsed.tree, &root_ctx)
        .map_err(|found| {
            let (diagnostics, file) = found;
            Unread { diagnostics, file }
        })?;
    Ok(files)
}

type Found = (Vec<Diagnostic>, Option<SourceFile>);

#[derive(Clone)]
struct ScopeContext {
    /// Directory of the current file (for resolving relative `./` imports).
    dir: PathBuf,
    /// Root directory of the current package/project (for resolving `dependencies`).
    project_root: PathBuf,
    deps: Vec<Dependency>,
    package: Option<PackageInfo>,
}

struct Reader<'a> {
    files: &'a mut Vec<File>,
    being_read: Vec<String>,
}

fn find_package_entry(pkg_dir: &Path, config: Option<&Config>) -> PathBuf {
    if let Some(entry) = config.and_then(|c| c.entry.as_ref()) {
        return entry.clone();
    }
    for candidate in ["src/lib.jt", "index.jt", "lib.jt", "src/main.jt"] {
        let p = pkg_dir.join(candidate);
        if p.is_file() {
            return p;
        }
    }
    pkg_dir.join("src/lib.jt")
}

fn find_package_subpath(pkg_dir: &Path, subpath: &str) -> PathBuf {
    let clean = subpath.strip_suffix(".jt").unwrap_or(subpath);
    let direct = pkg_dir.join(format!("{clean}.jt"));
    if direct.is_file() {
        return direct;
    }
    let in_src = pkg_dir.join("src").join(format!("{clean}.jt"));
    if in_src.is_file() {
        return in_src;
    }
    direct
}

impl Reader<'_> {
    fn imported_by(
        &mut self,
        importer: &str,
        tree: &Tree,
        ctx: &ScopeContext,
    ) -> Result<(), Found> {
        for (source, at) in imports_of(tree) {
            if source.starts_with("std/") {
                continue;
            }
            if source.starts_with("./") || source.starts_with("../") {
                let Some(name) = resolve_module_name(importer, &source) else {
                    continue;
                };
                let rel = source.strip_suffix(".jt").unwrap_or(&source);
                let rel = rel.strip_prefix("./").unwrap_or(rel);
                let path = ctx.dir.join(format!("{rel}.jt"));
                let child_dir = path
                    .parent()
                    .map_or_else(|| ctx.dir.clone(), Path::to_path_buf);
                let child_ctx = ScopeContext {
                    dir: child_dir,
                    project_root: ctx.project_root.clone(),
                    deps: ctx.deps.clone(),
                    package: ctx.package.clone(),
                };
                self.load_file(&source, at, name, path, &child_ctx)?;
                continue;
            }

            // Bare package specifier (`"pkg"` or `"pkg/subpath"`).
            let (pkg_name, subpath) = match source.split_once('/') {
                Some((p, sub)) => (p, Some(sub)),
                None => (source.as_str(), None),
            };
            let Some(dep) = ctx.deps.iter().find(|d| d.name == pkg_name) else {
                continue;
            };
            let pkg_dir = dep.package_dir(&ctx.project_root);
            let pkg_config = fs::read_to_string(pkg_dir.join("jolt.json"))
                .ok()
                .and_then(|text| project::parse(&text, &pkg_dir).ok());
            let effective_allow = match &ctx.package {
                Some(parent_pkg) => project::intersect_permissions(&parent_pkg.allow, &dep.allow),
                None => dep.allow.clone(),
            };
            let pkg_info = PackageInfo {
                name: dep.name.clone(),
                version: dep
                    .version
                    .clone()
                    .or_else(|| pkg_config.as_ref().and_then(|c| c.version.clone())),
                allow: effective_allow,
            };
            let path = match subpath {
                Some(sub) => find_package_subpath(&pkg_dir, sub),
                None => find_package_entry(&pkg_dir, pkg_config.as_ref()),
            };
            let name = source.strip_suffix(".jt").unwrap_or(&source).to_owned();
            let child_dir = path
                .parent()
                .map_or_else(|| pkg_dir.clone(), Path::to_path_buf);
            let child_deps = pkg_config.map(|c| c.dependencies).unwrap_or_default();
            let child_ctx = ScopeContext {
                dir: child_dir,
                project_root: pkg_dir,
                deps: child_deps,
                package: Some(pkg_info),
            };
            self.load_file(&source, at, name, path, &child_ctx)?;
        }
        Ok(())
    }

    fn load_file(
        &mut self,
        source: &str,
        at: Span,
        name: String,
        path: PathBuf,
        child_ctx: &ScopeContext,
    ) -> Result<(), Found> {
        if let Some(existing) = self.files.iter_mut().find(|file| file.name == name) {
            // A package reached through two dependencies keeps only permissions granted by both.
            if let (Some(prev), Some(next)) = (&mut existing.package, &child_ctx.package) {
                prev.allow = project::intersect_permissions(&prev.allow, &next.allow);
            }
            return Ok(());
        }
        if self.being_read.contains(&name) {
            let cycle = Diagnostic::new(
                ErrorName::ImportCycle,
                format!("`{source}` is imported by a file that it imports from itself"),
                at,
                "this import closes a circle of files".to_owned(),
            )
            .with_help(
                "move what both files need into a third file that imports from neither".to_owned(),
            );
            return Err((vec![cycle], None));
        }
        let shown = path.to_string_lossy().into_owned();
        let read = fs::read_to_string(&path).ok();
        let read = read.and_then(|text| SourceFile::new(shown.clone(), text));
        let Some(file) = read else {
            let mut missing = Diagnostic::new(
                ErrorName::UnknownModule,
                format!("there is no file `{shown}` to import from"),
                at,
                format!("`{source}` names the file `{shown}`"),
            );
            if child_ctx.package.is_some() {
                missing = missing.with_help(
                    "run `jolt install` to fetch git dependencies, or check the `path` in `jolt.json`"
                        .to_owned(),
                );
            }
            return Err((vec![missing], None));
        };
        let parsed = parser::parse(&file);
        if !parsed.diagnostics.is_empty() {
            return Err((parsed.diagnostics, Some(file)));
        }
        self.being_read.push(name.clone());
        let inside = self.imported_by(&name, &parsed.tree, child_ctx);
        self.being_read.pop();
        if let Err((diagnostics, None)) = inside {
            return Err((diagnostics, Some(file)));
        }
        inside?;
        self.files.push(File {
            name,
            source: file,
            package: child_ctx.package.clone(),
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{named_by, resolve_module_name};

    #[test]
    fn an_import_names_a_file_from_the_folder_of_the_file_it_is_in() {
        assert_eq!(named_by("./", "./config").as_deref(), Some("./config"));
        assert_eq!(
            named_by("./", "./lib/util.jt").as_deref(),
            Some("./lib/util")
        );
        assert_eq!(
            named_by("./lib/util", "./text").as_deref(),
            Some("./lib/text")
        );
        assert_eq!(
            named_by("./lib/util", "../config").as_deref(),
            Some("./config")
        );
        assert_eq!(
            named_by("./config", "../shared/a").as_deref(),
            Some("./../shared/a")
        );
    }

    #[test]
    fn a_module_of_the_library_names_no_file() {
        assert_eq!(named_by("./", "std/fs"), None);
        assert_eq!(named_by("./", "http"), None);
    }

    #[test]
    fn resolves_package_and_nested_package_imports() {
        assert_eq!(resolve_module_name("./", "mylib").as_deref(), Some("mylib"));
        assert_eq!(
            resolve_module_name("./", "mylib/utils").as_deref(),
            Some("mylib/utils")
        );
        assert_eq!(
            resolve_module_name("mylib", "./helper").as_deref(),
            Some("mylib/helper")
        );
        assert_eq!(resolve_module_name("./", "std/net"), None);
    }
}
