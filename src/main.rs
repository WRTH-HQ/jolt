use std::env;
use std::fs;
#[cfg(unix)]
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, ExitCode, ExitStatus};

use jolt::compile::{self, BuildError};
use jolt::format::{self, FormatError};
use jolt::source::SourceFile;

const USAGE: &str = "\
usage: jolt run <file> [argument]...          build the program and run it
       jolt build [--release] <file> [-o <program>]
                                              build the program
       jolt test [path]...                    run the tests of each `*.test.jolt` file
       jolt check <file>...                   report the errors in each file
       jolt fmt <file>...                     rewrite each file in the standard layout
       jolt fmt --check <file>...             list the files that `jolt fmt` would change
       jolt --version                         print the version";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--version"] => {
            println!("jolt {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["run", path, arguments @ ..] => run(path, arguments),
        ["build", "--release", path] => build(path, None, true),
        ["build", "--release", path, "-o", program] => build(path, Some(program), true),
        ["build", path] => build(path, None, false),
        ["build", path, "-o", program] => build(path, Some(program), false),
        ["test", paths @ ..] => test(paths),
        ["check", paths @ ..] if !paths.is_empty() => check(paths),
        ["fmt", "--check", paths @ ..] if !paths.is_empty() => format_files(paths, false),
        ["fmt", paths @ ..] if !paths.is_empty() => format_files(paths, true),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Builds the program in `path`. Without `program` it is named after the
/// source file and put in the current folder.
fn build(path: &str, program: Option<&str>, optimize: bool) -> ExitCode {
    let program = match program {
        Some(program) => PathBuf::from(program),
        None => {
            let name = Path::new(path).file_stem().unwrap_or_default();
            PathBuf::from(name).with_extension(env::consts::EXE_EXTENSION)
        }
    };
    match build_to(path, &program, optimize) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

/// Builds the program in `path` and runs it with `arguments`. The program's
/// exit code becomes this one's.
fn run(path: &str, arguments: &[&str]) -> ExitCode {
    let directory = env::temp_dir().join(format!("jolt-run-{}", process::id()));
    if let Err(error) = fs::create_dir_all(&directory) {
        eprintln!("error: cannot make `{}`: {error}", directory.display());
        return ExitCode::FAILURE;
    }
    let name = Path::new(path).file_stem().unwrap_or_default();
    let program = directory
        .join(name)
        .with_extension(env::consts::EXE_EXTENSION);
    let code = match build_to(path, &program, false) {
        Ok(()) => match Command::new(&program).args(arguments).status() {
            Ok(status) => ExitCode::from(code_of(status)),
            Err(error) => {
                eprintln!("error: cannot run `{}`: {error}", program.display());
                ExitCode::FAILURE
            }
        },
        Err(code) => code,
    };
    let _ = fs::remove_dir_all(&directory);
    code
}

/// The exit code of `jolt run` for a program that ended with `status`:
/// the program's own. One that the system stopped has none, so that is
/// reported, and the code is 128 and the number of the signal.
// projects #commands
fn code_of(status: ExitStatus) -> u8 {
    if let Some(code) = status.code() {
        return code as u8;
    }
    #[cfg(unix)]
    if let Some(signal) = status.signal() {
        eprintln!("error: the system stopped the program with signal {signal}");
        return 128_u8.wrapping_add(signal as u8);
    }
    1
}

/// Builds `path` into `program`, reporting what goes wrong.
fn build_to(path: &str, program: &Path, optimize: bool) -> Result<(), ExitCode> {
    let Some(source) = read(path) else {
        return Err(finish(1));
    };
    match compile::build(&source, program, optimize) {
        Ok(()) => Ok(()),
        Err(BuildError::Rejected(diagnostics)) => {
            for diagnostic in &diagnostics {
                eprintln!("{}", diagnostic.render(&source));
            }
            Err(finish(diagnostics.len()))
        }
        Err(BuildError::Failed(reason)) => {
            eprintln!("error: `{path}` could not be built: {reason}");
            Err(ExitCode::FAILURE)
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

/// Runs the tests of each test file in `paths`: a file is run itself, and
/// a folder is searched for files named `*.test.jolt`. With no path the
/// current folder is searched. The exit code says whether every test of
/// every file passed.
// projects #tests
fn test(paths: &[&str]) -> ExitCode {
    let mut files = Vec::new();
    for path in if paths.is_empty() { &["."] } else { paths } {
        let path = Path::new(path);
        if path.is_dir() {
            test_files_in(path, &mut files);
        } else {
            files.push(path.to_owned());
        }
    }
    files.sort();
    if files.is_empty() {
        eprintln!("error: no file named `*.test.jolt` was found");
        return ExitCode::FAILURE;
    }
    let mut failed = 0;
    for file in &files {
        let path = file.to_string_lossy();
        let path = path.strip_prefix("./").unwrap_or(&path);
        println!("{path}");
        if run(path, &[]) != ExitCode::SUCCESS {
            failed += 1;
        }
    }
    let files = match files.len() {
        1 => "1 file".to_owned(),
        count => format!("{count} files"),
    };
    println!("{files}, {failed} failed");
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Adds the test files in `folder` and the folders in it to `files`. A
/// folder whose name starts with a dot, and `target` and `node_modules`,
/// hold no tests of the project.
// projects #tests
fn test_files_in(folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            let is_skipped = name.starts_with('.') || name == "target" || name == "node_modules";
            if !is_skipped {
                test_files_in(&path, files);
            }
        } else if compile::is_test_file(&name) {
            files.push(path);
        }
    }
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
        for diagnostic in compile::check(&source) {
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
            Err(FormatError::TooDeep) => {
                eprintln!(
                    "error[nested-too-deep]: `{path}` is left as it is: with the brackets the \
                     layout adds, the code would be nested too deep\n\nhelp: give a part of it \
                     a name of its own: a variable for a part of an expression, a function for \
                     a part of a block"
                );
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

#[cfg(all(test, unix))]
mod tests {
    use std::process::Command;

    use super::code_of;

    // projects #commands
    #[test]
    fn a_program_the_system_stopped_ends_with_128_and_the_signal() {
        let stopped = Command::new("sh").args(["-c", "kill -SEGV $$"]).status();
        assert_eq!(code_of(stopped.expect("`sh` runs")), 139);
        let ended = Command::new("sh").args(["-c", "exit 70"]).status();
        assert_eq!(code_of(ended.expect("`sh` runs")), 70);
    }
}
