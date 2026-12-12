//! Runs the code samples in the documents: every `ts` block in `README.md`
//! and `docs/` must be read without a syntax error and laid out by the
//! formatter.

use std::fs;
use std::path::{Path, PathBuf};

use jolt::format::{self, FormatError};
use jolt::source::SourceFile;

/// A code sample, with blank lines in front so that its line numbers are
/// those of the document it comes from.
struct Sample {
    first_line: usize,
    text: String,
}

/// The `ts` blocks of a document. Code that a sample leaves out is written
/// `...`: a line that is only `...` is dropped, and `{ ... }` is an empty
/// block.
fn samples(document: &str) -> Vec<Sample> {
    let mut samples = Vec::new();
    let mut current: Option<Sample> = None;
    for (index, line) in document.lines().enumerate() {
        match &mut current {
            None if line.trim_start().starts_with("```ts") => {
                current = Some(Sample {
                    first_line: index + 2,
                    text: "\n".repeat(index + 1),
                });
            }
            None => {}
            Some(_) if line.trim_start().starts_with("```") => samples.extend(current.take()),
            Some(sample) => {
                if line.trim() != "..." {
                    sample.text.push_str(&line.replace("{ ... }", "{     }"));
                }
                sample.text.push('\n');
            }
        }
    }
    samples
}

fn documents() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut documents = vec![root.join("README.md")];
    let entries = fs::read_dir(root.join("docs")).expect("the docs directory can be read");
    for entry in entries {
        let path = entry.expect("a directory entry can be read").path();
        if path.extension().is_some_and(|extension| extension == "md") {
            documents.push(path);
        }
    }
    documents.sort();
    documents
}

// roadmap #what-each-step-is-tested-against
#[test]
fn doc_samples_are_read_and_formatted() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut sample_count = 0;
    let mut failures = Vec::new();
    for document in documents() {
        let name = document
            .strip_prefix(&root)
            .expect("collected under the root");
        let name = name.to_string_lossy().replace('\\', "/");
        let text = fs::read_to_string(&document).expect("a document can be read");
        for sample in samples(&text) {
            sample_count += 1;
            let source = SourceFile::new(name.clone(), sample.text).expect("a document is small");
            let problems: Vec<String> = match format::format(&source) {
                Ok(_) => continue,
                Err(FormatError::Syntax(diagnostics)) => diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.render(&source))
                    .collect(),
                Err(FormatError::Comment(diagnostic)) => vec![diagnostic.render(&source)],
                Err(FormatError::TooDeep) => {
                    vec!["the formatter's layout is nested too deep".to_owned()]
                }
                Err(FormatError::ChangesMeaning) => {
                    vec!["the formatter's layout reads as a different program".to_owned()]
                }
            };
            failures.push(format!(
                "{name}:{}\n{}",
                sample.first_line,
                problems.join("\n")
            ));
        }
    }
    assert!(sample_count > 0, "no code samples were found");
    assert!(
        failures.is_empty(),
        "{} of {sample_count} samples failed:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}
