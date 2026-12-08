use std::env;
use std::fs;
use std::process::ExitCode;

use jolt::parser;
use jolt::source::SourceFile;

const USAGE: &str = "\
usage: jolt check <file>...   report the errors in each file
       jolt --version         print the version";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.split_first() {
        Some((command, [])) if command == "--version" => {
            println!("jolt {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some((command, paths)) if command == "check" && !paths.is_empty() => check(paths),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn check(paths: &[String]) -> ExitCode {
    let mut error_count = 0;
    for path in paths {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("error: cannot read `{path}`: {error}");
                error_count += 1;
                continue;
            }
        };
        let Some(source) = SourceFile::new(path.clone(), text) else {
            eprintln!("error: `{path}` is larger than 4 GB");
            error_count += 1;
            continue;
        };
        for diagnostic in parser::parse(&source).diagnostics {
            eprintln!("{}", diagnostic.render(&source));
            error_count += 1;
        }
    }
    match error_count {
        0 => ExitCode::SUCCESS,
        1 => {
            eprintln!("1 error");
            ExitCode::FAILURE
        }
        count => {
            eprintln!("{count} errors");
            ExitCode::FAILURE
        }
    }
}
