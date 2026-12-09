use std::env;
use std::fs;
use std::process::ExitCode;

use jolt::format::{self, FormatError};
use jolt::parser;
use jolt::source::SourceFile;

const USAGE: &str = "\
usage: jolt check <file>...         report the errors in each file
       jolt fmt <file>...           rewrite each file in the standard layout
       jolt fmt --check <file>...   list the files that `jolt fmt` would change
       jolt --version               print the version";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--version"] => {
            println!("jolt {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["check", paths @ ..] if !paths.is_empty() => check(paths),
        ["fmt", "--check", paths @ ..] if !paths.is_empty() => format_files(paths, false),
        ["fmt", paths @ ..] if !paths.is_empty() => format_files(paths, true),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Reads a source file, or reports why it cannot be read.
fn read(path: &str) -> Option<SourceFile> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("error: cannot read `{path}`: {error}");
            return None;
        }
    };
    let source = SourceFile::new(path.to_owned(), text);
    if source.is_none() {
        eprintln!("error: `{path}` is larger than 4 GB");
    }
    source
}

fn finish(error_count: usize) -> ExitCode {
    match error_count {
        0 => return ExitCode::SUCCESS,
        1 => eprintln!("1 error"),
        count => eprintln!("{count} errors"),
    }
    ExitCode::FAILURE
}

fn check(paths: &[&str]) -> ExitCode {
    let mut error_count = 0;
    for path in paths {
        let Some(source) = read(path) else {
            error_count += 1;
            continue;
        };
        for diagnostic in parser::parse(&source).diagnostics {
            eprintln!("{}", diagnostic.render(&source));
            error_count += 1;
        }
    }
    finish(error_count)
}

/// Formats each file. With `write` the file is rewritten; without it the
/// files that would change are listed, and one such file is a failure.
fn format_files(paths: &[&str], write: bool) -> ExitCode {
    let mut error_count = 0;
    let mut unformatted_count = 0;
    for path in paths {
        let Some(source) = read(path) else {
            error_count += 1;
            continue;
        };
        let formatted = match format::format(&source) {
            Ok(formatted) => formatted,
            Err(FormatError::Syntax(diagnostics)) => {
                for diagnostic in diagnostics {
                    eprintln!("{}", diagnostic.render(&source));
                    error_count += 1;
                }
                continue;
            }
            Err(FormatError::Comment(diagnostic)) => {
                eprintln!("{}", diagnostic.render(&source));
                error_count += 1;
                continue;
            }
            Err(FormatError::ChangesMeaning) => {
                eprintln!(
                    "error: `{path}` is left as it is: the new layout would not read as the \
                     same program. This is a bug in `jolt fmt`."
                );
                error_count += 1;
                continue;
            }
        };
        if formatted == source.text() {
            continue;
        }
        if !write {
            println!("{path}");
            unformatted_count += 1;
        } else if let Err(error) = fs::write(path, formatted) {
            eprintln!("error: cannot write `{path}`: {error}");
            error_count += 1;
        }
    }
    if error_count == 0 && unformatted_count > 0 {
        return ExitCode::FAILURE;
    }
    finish(error_count)
}
