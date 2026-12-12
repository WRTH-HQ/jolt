//! Runs every Jolt program under `tests/`.
//!
//! Each program follows `.agents/skills/test-guard/SKILL.md`: its first line
//! names its rule, and an `// error: name` line sits above each line the
//! compiler must reject. A program under `tests/syntax/` is a piece of code
//! and is only read. One under `tests/programs/` is a whole program and
//! goes through every check; with `// prints: text` lines it is also built
//! and run, and must print exactly those lines. A `// stops: name` line
//! sits above the line a running program must stop at, with that bug. A
//! folder named `parts` holds the files that the programs beside it import
//! from, and none of them is a test.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use jolt::compile::{self, BuildError};
use jolt::diagnostic::Diagnostic;
use jolt::parser;
use jolt::source::SourceFile;

#[test]
fn jolt_programs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    // A program is named by its path under `tests/`, and the files it
    // imports from are found from there.
    env::set_current_dir(&root).expect("the tests directory can be entered");
    let mut files = Vec::new();
    collect_programs(&root, &mut files);
    files.sort();
    assert!(
        !files.is_empty(),
        "no `.jolt` programs found under {}",
        root.display()
    );

    let disputed = fs::read_to_string(root.join("DISPUTED.md")).unwrap_or_default();
    let workers = thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .min(files.len());
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(file) = files.get(index) else {
                        break;
                    };
                    let relative = file.strip_prefix(&root).expect("collected under the root");
                    let name = relative.to_string_lossy().replace('\\', "/");
                    let Err(problem) = run_program(file, &name) else {
                        continue;
                    };
                    if disputed.contains(&name) {
                        println!("disputed: {name}\n{problem}");
                    } else {
                        failures
                            .lock()
                            .expect("failures lock not poisoned")
                            .push((index, format!("{name}\n{problem}")));
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().expect("failures lock not poisoned");
    failures.sort_by_key(|(index, _)| *index);
    let failures: Vec<String> = failures.into_iter().map(|(_, text)| text).collect();
    assert!(
        failures.is_empty(),
        "{} of {} programs failed:\n\n{}",
        failures.len(),
        files.len(),
        failures.join("\n")
    );
}

fn collect_programs(directory: &Path, files: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(directory).expect("the tests directory can be read");
    for entry in entries {
        let path = entry.expect("a directory entry can be read").path();
        // A folder named `parts` holds the other files of the programs
        // beside it, which are no tests themselves.
        if path.is_dir() && path.file_name().is_some_and(|name| name == "parts") {
            continue;
        }
        if path.is_dir() {
            collect_programs(&path, files);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "jolt")
        {
            files.push(path);
        }
    }
}

/// `name` is the program's path under `tests/`:
/// `<syntax or programs>/<doc>/<rule>/<file>.jolt`.
fn run_program(file: &Path, name: &str) -> Result<(), String> {
    let text = fs::read_to_string(file).map_err(|error| format!("  cannot be read: {error}"))?;

    let parts: Vec<&str> = name.split('/').collect();
    let [stage @ ("syntax" | "programs"), doc, rule, _] = parts[..] else {
        return Err("  must be at tests/syntax/<doc>/<rule>/<file>.jolt or \
             tests/programs/<doc>/<rule>/<file>.jolt"
            .to_owned());
    };
    let header = format!("// {doc} #{rule}: ");
    if !text.starts_with(&header) {
        return Err(format!("  its first line must start with `{header}`"));
    }

    let mut expected = Vec::new();
    let mut pending = Vec::new();
    let mut printed = Vec::new();
    let mut pending_stop = None;
    let mut stop = None;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if let Some(output) = line.strip_prefix("// prints:") {
            printed.push(output.strip_prefix(' ').unwrap_or(output).to_owned());
        } else if let Some(error_name) = line.strip_prefix("// error: ") {
            pending.push(error_name.to_owned());
        } else if let Some(bug_name) = line.strip_prefix("// stops: ") {
            pending_stop = Some(bug_name.to_owned());
        } else {
            for error_name in pending.drain(..) {
                expected.push((index + 1, error_name));
            }
            if let Some(bug_name) = pending_stop.take() {
                stop = Some(Stop {
                    line: index + 1,
                    bug_name,
                });
            }
        }
    }

    let source = SourceFile::new(name.to_owned(), text).expect("a test program is small");
    let runs =
        stage == "programs" && expected.is_empty() && (!printed.is_empty() || stop.is_some());
    let diagnostics = if stage == "syntax" {
        parser::parse(&source).diagnostics
    } else if runs {
        match run_of(&source) {
            Ok(run) => return compare_run(&source, &printed, stop.as_ref(), &run),
            Err(diagnostics) => diagnostics?,
        }
    } else {
        compile::check(&source)
    };
    let mut problems = String::new();
    for diagnostic in &diagnostics {
        let found = (
            source.position(diagnostic.primary.span.start).line,
            diagnostic.name.as_str().to_owned(),
        );
        match expected.iter().position(|wanted| *wanted == found) {
            Some(index) => {
                expected.remove(index);
            }
            None => {
                problems.push_str("  unexpected error:\n");
                problems.push_str(&diagnostic.render(&source));
            }
        }
    }
    for (line, error_name) in expected {
        problems.push_str(&format!(
            "  line {line}: expected `{error_name}`, and it was accepted\n"
        ));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// Where a running program must stop, and the name of the bug it must
/// stop with.
struct Stop {
    line: usize,
    bug_name: String,
}

/// What a program did when it was run.
struct Run {
    output: String,
    error_output: String,
    exit_code: Option<i32>,
}

/// Builds and runs a program. The outer error is the program being
/// rejected; the inner one is anything else going wrong.
fn run_of(source: &SourceFile) -> Result<Run, Result<Vec<Diagnostic>, String>> {
    let name = source.path().replace('/', "-");
    let program = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    match compile::build(source, &program, false) {
        Ok(()) => {}
        Err(BuildError::Rejected(diagnostics)) => return Err(Ok(diagnostics)),
        Err(BuildError::Failed(reason)) => return Err(Err(format!("  not built: {reason}\n"))),
    }
    // The runtime then checks that every string the program made was freed
    // once and not used after that, and fails the run when one was not.
    let ran = Command::new(&program)
        .env("JOLT_CHECK_MEMORY", "1")
        .output();
    let _ = fs::remove_file(&program);
    let ran = ran.map_err(|error| Err(format!("  cannot be run: {error}\n")))?;
    Ok(Run {
        output: String::from_utf8_lossy(&ran.stdout).into_owned(),
        error_output: String::from_utf8_lossy(&ran.stderr).into_owned(),
        exit_code: ran.status.code(),
    })
}

/// The exit code of a program that stopped on a bug.
const BUG_EXIT_CODE: i32 = 70;

fn compare_run(
    source: &SourceFile,
    printed: &[String],
    stop: Option<&Stop>,
    run: &Run,
) -> Result<(), String> {
    let printed: String = printed.iter().map(|line| format!("{line}\n")).collect();
    let mut problems = String::new();
    if printed != run.output {
        problems.push_str(&format!(
            "  it must print:\n{printed}  and it printed:\n{}",
            run.output
        ));
    }
    match stop {
        None if run.exit_code != Some(0) => {
            problems.push_str(&format!(
                "  it must run to its end, and it ended with {:?}:\n{}",
                run.exit_code, run.error_output
            ));
        }
        None => {}
        Some(stop) => {
            let bug = format!("bug[{}]", stop.bug_name);
            let place = format!(" --> {}:{}:", source.path(), stop.line);
            let stopped = run.exit_code == Some(BUG_EXIT_CODE)
                && run.error_output.starts_with(&bug)
                && run.error_output.contains(&place);
            if !stopped {
                problems.push_str(&format!(
                    "  it must stop at line {} with `{}`, and it ended with {:?}:\n{}",
                    stop.line, stop.bug_name, run.exit_code, run.error_output
                ));
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}
