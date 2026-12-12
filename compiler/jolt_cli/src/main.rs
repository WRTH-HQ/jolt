use std::env;
use std::fs;
#[cfg(unix)]
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, ExitCode, ExitStatus};

use jolt::compile::{self, BuildError, Options};
use jolt::format::{self, FormatError};
use jolt::project::{self, RuntimeMode};
use jolt::source::SourceFile;

mod package;

const USAGE: &str = "\
usage: jolt init [<name>]                     create a new `jolt.json` project
       jolt add <name> (--path <dir> | --git <url> [--tag <ref>]) [--allow <perms>]
                                              add a dependency to `jolt.json`
       jolt install                           install dependencies and update `jolt.lock`
       jolt run [--runtime none] [<file>] [argument]...
                                              build the program and run it
       jolt build [--release] [--runtime none] [<file>] [-o <program>]
                                              build the program
       jolt test [path]...                    run the tests of each `*.test.jt` file
       jolt check [--runtime none] [<file>...]
                                              report the errors in each file
       jolt fmt <file>...                     rewrite each file in the standard layout
       jolt fmt --check <file>...             list the files that `jolt fmt` would change
       jolt lsp                               start the Language Server on stdio
       jolt --version                         print the version";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--version"] => {
            println!("jolt {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["init", rest @ ..] => package::init_command(rest),
        ["add", rest @ ..] => package::add_command(rest),
        ["install", rest @ ..] => package::install_command(rest),
        ["run", rest @ ..] => run_command(rest),
        ["build", rest @ ..] => build_command(rest),
        ["test", paths @ ..] => test(paths),
        ["check", rest @ ..] => check_command(rest),
        ["fmt", "--check", paths @ ..] if !paths.is_empty() => format_files(paths, false),
        ["fmt", paths @ ..] if !paths.is_empty() => format_files(paths, true),
        ["lsp"] => {
            jolt_lsp::run();
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn parse_runtime_flag(value: &str) -> Result<RuntimeMode, ExitCode> {
    match value {
        "default" => Ok(RuntimeMode::Default),
        "none" => Ok(RuntimeMode::None),
        _ => {
            eprintln!("error: `--runtime` must be `default` or `none`, not `{value}`");
            Err(ExitCode::from(2))
        }
    }
}

fn run_command(mut args: &[&str]) -> ExitCode {
    let mut runtime = None;
    let mut link_args = Vec::new();
    let mut runtime_lib = None;
    while let Some(&first) = args.first() {
        match first {
            "--runtime" => {
                let Some(&mode) = args.get(1) else {
                    return usage();
                };
                match parse_runtime_flag(mode) {
                    Ok(parsed) => runtime = Some(parsed),
                    Err(code) => return code,
                }
                args = &args[2..];
            }
            "--runtime-lib" => {
                let Some(&lib) = args.get(1) else {
                    return usage();
                };
                runtime_lib = Some(PathBuf::from(lib));
                args = &args[2..];
            }
            "-L" | "-l" => {
                let Some(&val) = args.get(1) else {
                    return usage();
                };
                link_args.push(format!("{first}{val}"));
                args = &args[2..];
            }
            "--link-arg" => {
                let Some(&val) = args.get(1) else {
                    return usage();
                };
                link_args.push(val.to_owned());
                args = &args[2..];
            }
            arg if arg.starts_with("-L") || arg.starts_with("-l") => {
                link_args.push(arg.to_owned());
                args = &args[1..];
            }
            _ => break,
        }
    }
    let (path, arguments, config_runtime, config_link) = match args {
        [] => match project_entry_full() {
            Ok((entry, cfg_rt, cfg_link)) => (entry, &[][..], cfg_rt, cfg_link),
            Err(code) => return code,
        },
        [path, arguments @ ..] => match resolve_project_settings(Path::new(path), runtime) {
            Ok((cfg_rt, cfg_link)) => (PathBuf::from(path), arguments, cfg_rt, cfg_link),
            Err(code) => return code,
        },
    };
    let mut all_link = config_link;
    all_link.extend(link_args);
    let options = Options {
        optimize: false,
        runtime: runtime.unwrap_or(config_runtime),
        link_args: all_link,
        runtime_lib,
    };
    run(&path.to_string_lossy(), arguments, options)
}

fn build_command(args: &[&str]) -> ExitCode {
    let mut optimize = false;
    let mut emit_obj = false;
    let mut runtime = None;
    let mut output = None;
    let mut path = None;
    let mut link_args = Vec::new();
    let mut runtime_lib = None;
    let mut index = 0;
    while index < args.len() {
        match args[index] {
            "--release" => {
                optimize = true;
                index += 1;
            }
            "--emit" => {
                let Some(&kind) = args.get(index + 1) else {
                    return usage();
                };
                if kind == "obj" {
                    emit_obj = true;
                } else {
                    eprintln!("error: `--emit` must be `obj`, not `{kind}`");
                    return ExitCode::from(2);
                }
                index += 2;
            }
            "--runtime" => {
                let Some(&mode) = args.get(index + 1) else {
                    return usage();
                };
                match parse_runtime_flag(mode) {
                    Ok(parsed) => runtime = Some(parsed),
                    Err(code) => return code,
                }
                index += 2;
            }
            "--runtime-lib" => {
                let Some(&lib) = args.get(index + 1) else {
                    return usage();
                };
                runtime_lib = Some(PathBuf::from(lib));
                index += 2;
            }
            "-L" | "-l" => {
                let Some(&val) = args.get(index + 1) else {
                    return usage();
                };
                link_args.push(format!("{}{val}", args[index]));
                index += 2;
            }
            "--link-arg" => {
                let Some(&val) = args.get(index + 1) else {
                    return usage();
                };
                link_args.push(val.to_owned());
                index += 2;
            }
            "-o" => {
                let Some(&program) = args.get(index + 1) else {
                    return usage();
                };
                output = Some(program);
                index += 2;
            }
            arg if arg.starts_with("-L") || arg.starts_with("-l") => {
                link_args.push(arg.to_owned());
                index += 1;
            }
            arg if arg.starts_with('-') => return usage(),
            arg => {
                if path.is_some() {
                    return usage();
                }
                path = Some(arg);
                index += 1;
            }
        }
    }
    let (path_buf, runtime, config_link) = match path {
        Some(path) => match resolve_project_settings(Path::new(path), runtime) {
            Ok((mode, link)) => (PathBuf::from(path), mode, link),
            Err(code) => return code,
        },
        None => match project_entry_full() {
            Ok((entry, config_runtime, link)) => (entry, runtime.unwrap_or(config_runtime), link),
            Err(code) => return code,
        },
    };
    let mut all_link = config_link;
    all_link.extend(link_args);
    let path = path_buf.to_string_lossy();
    let options = Options {
        optimize,
        runtime,
        link_args: all_link,
        runtime_lib,
    };
    if emit_obj {
        build_object_cmd(&path, output, options)
    } else {
        build(&path, output, options)
    }
}

fn check_command(mut args: &[&str]) -> ExitCode {
    let mut runtime = None;
    while let Some(&first) = args.first() {
        if first == "--runtime" {
            let Some(&mode) = args.get(1) else {
                return usage();
            };
            match parse_runtime_flag(mode) {
                Ok(parsed) => runtime = Some(parsed),
                Err(code) => return code,
            }
            args = &args[2..];
        } else if first.starts_with('-') {
            return usage();
        } else {
            break;
        }
    }
    if args.is_empty() {
        return match project_entry() {
            Ok((entry, config_runtime)) => {
                let path = entry.to_string_lossy();
                check(&[path.as_ref()], Some(runtime.unwrap_or(config_runtime)))
            }
            Err(code) => code,
        };
    }
    check(args, runtime)
}

fn project_entry() -> Result<(PathBuf, RuntimeMode), ExitCode> {
    let (entry, runtime, _) = project_entry_full()?;
    Ok((entry, runtime))
}

fn project_entry_full() -> Result<(PathBuf, RuntimeMode, Vec<String>), ExitCode> {
    match project::find(Path::new(".")) {
        Ok(Some((_, config))) => match config.entry {
            Some(entry) => Ok((entry, config.runtime, config.link)),
            None => {
                eprintln!("error: `jolt.json` has no `entry` field");
                Err(ExitCode::FAILURE)
            }
        },
        Ok(None) => {
            eprintln!("error: no file given and no `jolt.json` found");
            Err(ExitCode::FAILURE)
        }
        Err(reason) => {
            eprintln!("error: {reason}");
            Err(ExitCode::FAILURE)
        }
    }
}

fn resolve_project_settings(
    path: &Path,
    override_mode: Option<RuntimeMode>,
) -> Result<(RuntimeMode, Vec<String>), ExitCode> {
    match project::find(path) {
        Ok(Some((_, config))) => Ok((override_mode.unwrap_or(config.runtime), config.link)),
        Ok(None) => Ok((override_mode.unwrap_or(RuntimeMode::Default), Vec::new())),
        Err(reason) => {
            eprintln!("error: {reason}");
            Err(ExitCode::FAILURE)
        }
    }
}

fn build(path: &str, program: Option<&str>, options: Options) -> ExitCode {
    let program = match program {
        Some(program) => PathBuf::from(program),
        None => {
            let name = Path::new(path).file_stem().unwrap_or_default();
            PathBuf::from(name).with_extension(env::consts::EXE_EXTENSION)
        }
    };
    match build_to(path, &program, options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

fn build_object_cmd(path: &str, object: Option<&str>, options: Options) -> ExitCode {
    let object = match object {
        Some(object) => PathBuf::from(object),
        None => {
            let name = Path::new(path).file_stem().unwrap_or_default();
            PathBuf::from(name).with_extension("o")
        }
    };
    let Some(source) = read(path) else {
        return finish(1);
    };
    match compile::build_object(&source, &object, options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(BuildError::Rejected(diagnostics)) => {
            for diagnostic in &diagnostics {
                eprintln!("{}", diagnostic.render(&source));
            }
            finish(diagnostics.len())
        }
        Err(BuildError::Failed(reason)) => {
            eprintln!("error: `{path}` could not be built: {reason}");
            ExitCode::FAILURE
        }
    }
}

fn run(path: &str, arguments: &[&str], options: Options) -> ExitCode {
    let directory = env::temp_dir().join(format!("jolt-run-{}", process::id()));
    if let Err(error) = fs::create_dir_all(&directory) {
        eprintln!("error: cannot make `{}`: {error}", directory.display());
        return ExitCode::FAILURE;
    }
    let name = Path::new(path).file_stem().unwrap_or_default();
    let program = directory
        .join(name)
        .with_extension(env::consts::EXE_EXTENSION);
    let code = match build_to(path, &program, options) {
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

fn build_to(path: &str, program: &Path, options: Options) -> Result<(), ExitCode> {
    let Some(source) = read(path) else {
        return Err(finish(1));
    };
    match compile::build_with(&source, program, options) {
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
        eprintln!("error: no file named `*.test.jt` was found");
        return ExitCode::FAILURE;
    }
    let mut failed = 0;
    for file in &files {
        let path = file.to_string_lossy();
        let path = path.strip_prefix("./").unwrap_or(&path);
        println!("{path}");
        if run(path, &[], Options::default()) != ExitCode::SUCCESS {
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

fn check(paths: &[&str], runtime_override: Option<RuntimeMode>) -> ExitCode {
    let mut error_count = 0;
    for path in paths {
        let Ok((runtime, _)) = resolve_project_settings(Path::new(path), runtime_override) else {
            return ExitCode::FAILURE;
        };
        let Some(source) = read(path) else {
            error_count += 1;
            continue;
        };
        for diagnostic in compile::check_with(&source, runtime) {
            eprintln!("{}", diagnostic.render(&source));
            error_count += 1;
        }
    }
    finish(error_count)
}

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

    #[test]
    fn a_program_the_system_stopped_ends_with_128_and_the_signal() {
        let stopped = Command::new("sh").args(["-c", "kill -SEGV $$"]).status();
        assert_eq!(code_of(stopped.expect("`sh` runs")), 139);
        let ended = Command::new("sh").args(["-c", "exit 70"]).status();
        assert_eq!(code_of(ended.expect("`sh` runs")), 70);
    }
}
