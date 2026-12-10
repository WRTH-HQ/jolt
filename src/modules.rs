//! The files of a program: which file an import names, and the files a
//! program is made of besides the one it starts in, in an order in
//! which each comes after the files it imports from.
// projects #modules

use std::fs;
use std::path::Path;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::parser;
use crate::source::{SourceFile, Span};
use crate::syntax::{Stmt, Tree};

/// The name the file a program starts in goes by.
pub const ENTRY: &str = "./";

/// A file of a program other than the one it starts in.
#[derive(Debug)]
pub struct File {
    /// The path of the file from the folder of the file the program
    /// starts in, with `./` before it and no `.jolt` after it: the name
    /// an import of that file gives.
    pub name: String,
    pub source: SourceFile,
}

/// What stops the files of a program from being read: errors in the
/// file the program starts in, or errors in one of the others.
pub struct Unread {
    pub diagnostics: Vec<Diagnostic>,
    /// The file the errors are in, where that is not the one the program
    /// starts in.
    pub file: Option<SourceFile>,
}

/// The name of the file that `source`, the text after `from` in an
/// import written in the file named `importer`, stands for. `None` for
/// what names no file of the program: a module of the library or a
/// dependency.
pub fn named_by(importer: &str, source: &str) -> Option<String> {
    if !source.starts_with("./") && !source.starts_with("../") {
        return None;
    }
    let folder = importer.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut parts: Vec<&str> = folder.split('/').filter(|part| *part != ".").collect();
    let source = source.strip_suffix(".jolt").unwrap_or(source);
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

/// The text after `from` in each import of `tree` that names a file,
/// with where it is written.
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
    let folder = Path::new(entry.path()).parent().unwrap_or(Path::new(""));
    let mut reader = Reader {
        folder,
        files: &mut files,
        being_read: vec![ENTRY.to_owned()],
    };
    reader.imported_by(ENTRY, &parsed.tree).map_err(|found| {
        let (diagnostics, file) = found;
        Unread { diagnostics, file }
    })?;
    Ok(files)
}

/// Errors, and the file they are in when it is not the one the program
/// starts in.
type Found = (Vec<Diagnostic>, Option<SourceFile>);

struct Reader<'a> {
    /// The folder of the file the program starts in.
    folder: &'a Path,
    files: &'a mut Vec<File>,
    /// The files whose imports are being followed, the innermost last.
    being_read: Vec<String>,
}

impl Reader<'_> {
    /// Reads the files that `tree`, the file named `importer`, imports
    /// from, each after the files it imports from itself.
    fn imported_by(&mut self, importer: &str, tree: &Tree) -> Result<(), Found> {
        for (source, at) in imports_of(tree) {
            let Some(name) = named_by(importer, &source) else {
                continue;
            };
            if self.files.iter().any(|file| file.name == name) {
                continue;
            }
            // projects #modules
            if self.being_read.contains(&name) {
                let cycle = Diagnostic::new(
                    ErrorName::ImportCycle,
                    format!("`{source}` is imported by a file that it imports from itself"),
                    at,
                    "this import closes a circle of files".to_owned(),
                )
                .with_help(
                    "move what both files need into a third file that imports from neither"
                        .to_owned(),
                );
                return Err((vec![cycle], None));
            }
            let beside = name.strip_prefix("./").unwrap_or(&name);
            let path = self.folder.join(format!("{beside}.jolt"));
            let shown = path.to_string_lossy().into_owned();
            let read = fs::read_to_string(&path).ok();
            let read = read.and_then(|text| SourceFile::new(shown.clone(), text));
            let Some(file) = read else {
                let missing = Diagnostic::new(
                    ErrorName::UnknownModule,
                    format!("there is no file `{shown}` to import from"),
                    at,
                    format!("`{source}` names the file `{shown}`"),
                );
                return Err((vec![missing], None));
            };
            let parsed = parser::parse(&file);
            if !parsed.diagnostics.is_empty() {
                return Err((parsed.diagnostics, Some(file)));
            }
            self.being_read.push(name.clone());
            let inside = self.imported_by(&name, &parsed.tree);
            self.being_read.pop();
            // An error in the file itself is shown in the file that
            // imports it, where the import is written.
            if let Err((diagnostics, None)) = inside {
                return Err((diagnostics, Some(file)));
            }
            inside?;
            self.files.push(File { name, source: file });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::named_by;

    #[test]
    fn an_import_names_a_file_from_the_folder_of_the_file_it_is_in() {
        assert_eq!(named_by("./", "./config").as_deref(), Some("./config"));
        assert_eq!(
            named_by("./", "./lib/util.jolt").as_deref(),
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
}
