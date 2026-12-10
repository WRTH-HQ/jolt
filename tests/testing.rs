//! `jolt test`: the tests of the test files it is given are run, and its
//! exit code says whether all of them passed.
// projects #tests

use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// A folder of its own for one test, with `files` in it.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    for (path, text) in files {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().expect("a file is in a folder"))
            .expect("the folder can be made");
        fs::write(path, text).expect("the file can be written");
    }
    folder
}

/// What `jolt test` writes and the exit code it ends with, run in `folder`
/// with `paths`.
fn jolt_test(folder: &PathBuf, paths: &[&str]) -> (String, Option<i32>) {
    let ran = Command::new(env!("CARGO_BIN_EXE_jolt"))
        .arg("test")
        .args(paths)
        .current_dir(folder)
        .output()
        .expect("`jolt` can be run");
    (
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        ran.status.code(),
    )
}

const PASSING: &str = "\
import { test, expect } from \"std/test\";

test(\"adds\", () => {
  expect(1 + 1).toBe(2);
});
";

const FAILING: &str = "\
import { test, expect } from \"std/test\";

test(\"adds\", () => {
  expect(1 + 1).toBe(3);
  expect(\"a\").toBe(\"b\");
});

test(\"joins\", () => {
  expect(\"a\" + \"b\").toBe(\"ab\");
});
";

// projects #tests
#[test]
fn every_test_file_under_the_folder_is_run() {
    let folder = project(
        "testing-passes",
        &[
            ("add.test.jolt", PASSING),
            ("deep/er/add.test.jolt", PASSING),
            ("add.jolt", "function main() {}\n"),
            ("target/skipped.test.jolt", FAILING),
        ],
    );
    let (output, code) = jolt_test(&folder, &[]);
    let expected = "\
add.test.jolt
ok   adds
1 test, 0 failed
deep/er/add.test.jolt
ok   adds
1 test, 0 failed
2 files, 0 failed
";
    assert_eq!(output, expected);
    assert_eq!(code, Some(0));
}

// projects #tests
#[test]
fn a_failing_test_says_what_it_expected_and_fails_the_run() {
    let folder = project(
        "testing-fails",
        &[("ok.test.jolt", PASSING), ("wrong.test.jolt", FAILING)],
    );
    let (output, code) = jolt_test(&folder, &["wrong.test.jolt", "ok.test.jolt"]);
    let expected = "\
ok.test.jolt
ok   adds
1 test, 0 failed
wrong.test.jolt
FAIL adds
  expected: 3
  received: 2
  expected: b
  received: a
ok   joins
2 tests, 1 failed
2 files, 1 failed
";
    assert_eq!(output, expected);
    assert_eq!(code, Some(1));
}

// projects #tests
#[test]
fn a_folder_with_no_test_file_fails_the_run() {
    let folder = project("testing-none", &[("add.jolt", "function main() {}\n")]);
    let (output, code) = jolt_test(&folder, &[]);
    assert_eq!(output, "");
    assert_eq!(code, Some(1));
}

// projects #the-program-entry
#[test]
fn the_example_programs_are_accepted() {
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let entries = fs::read_dir(&examples).expect("the examples can be listed");
    let mut checked = 0;
    for entry in entries {
        let path = entry.expect("an example can be read").path();
        if path.extension().is_none_or(|extension| extension != "jolt") {
            continue;
        }
        let ran = Command::new(env!("CARGO_BIN_EXE_jolt"))
            .arg("check")
            .arg(&path)
            .output()
            .expect("`jolt` can be run");
        let errors = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "{}:\n{errors}", path.display());
        checked += 1;
    }
    assert!(checked > 0, "no example was found");
}

// projects #the-program-entry
#[test]
fn a_program_is_given_its_arguments_alone() {
    let folder = project(
        "testing-arguments",
        &[(
            "show.jolt",
            "import { args } from \"std/os\";\n\nfunction main() {\n  const given = args();\n  \
             console.log(given.length, given[0], given[1]);\n}\n",
        )],
    );
    let ran = Command::new(env!("CARGO_BIN_EXE_jolt"))
        .args(["run", "show.jolt", "first", "second one"])
        .current_dir(&folder)
        .output()
        .expect("`jolt` can be run");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "2 first second one\n");
    assert_eq!(ran.status.code(), Some(0));
}

// projects #the-program-entry
#[test]
fn exit_ends_a_program_with_its_code() {
    let folder = project(
        "testing-exit",
        &[(
            "leave.jolt",
            "import { env, exit } from \"std/os\";\n\nfunction main() {\n  \
             console.log(env(\"JOLT_TESTING_EXIT\") ?? \"unset\");\n  exit(3);\n}\n",
        )],
    );
    let ran = Command::new(env!("CARGO_BIN_EXE_jolt"))
        .args(["run", "leave.jolt"])
        .env("JOLT_TESTING_EXIT", "set here")
        .current_dir(&folder)
        .output()
        .expect("`jolt` can be run");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "set here\n");
    assert_eq!(ran.status.code(), Some(3));
}
