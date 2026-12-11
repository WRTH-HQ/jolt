//! Programs made of more than one file: what is wrong in a file is shown
//! in that file, and the program starts in the file it is built from.
// projects #modules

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

/// What `jolt` writes when it is run in `folder` with `args`: what the
/// program printed, then the errors, and the exit code.
fn jolt(folder: &PathBuf, args: &[&str]) -> (String, String, Option<i32>) {
    let ran = Command::new(env!("CARGO_BIN_EXE_jolt"))
        .args(args)
        .current_dir(folder)
        .output()
        .expect("`jolt` can be run");
    (
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
        ran.status.code(),
    )
}

#[test]
fn an_error_in_an_imported_file_is_shown_in_that_file() {
    let folder = project(
        "error_in_imported_file",
        &[
            (
                "main.jolt",
                "import { half } from \"./lib/numbers\";\n\nfunction main() {\n  \
                 console.log(half(4));\n}\n",
            ),
            (
                "lib/numbers.jolt",
                "export function half(n: number): number {\n  return \"two\";\n}\n",
            ),
        ],
    );
    let (_, errors, code) = jolt(&folder, &["check", "main.jolt"]);
    let expected = "\
error[type-mismatch]: expected a `number`, found a `string`
 --> lib/numbers.jolt:2:10
  |
1 | export function half(n: number): number {
  |                                  ------ `half` is declared to return a `number`
2 |   return \"two\";
  |          ^^^^^ this is a `string`

1 error
";
    assert_eq!(errors, expected);
    assert_eq!(code, Some(1));
}

#[test]
fn two_files_that_import_each_other_are_reported_where_the_circle_closes() {
    let folder = project(
        "import_cycle",
        &[
            (
                "main.jolt",
                "import { one } from \"./one\";\n\nfunction main() {\n  console.log(one());\n}\n",
            ),
            (
                "one.jolt",
                "import { two } from \"./two\";\n\nexport function one(): number {\n  \
                 return two();\n}\n",
            ),
            (
                "two.jolt",
                "import { one } from \"./one\";\n\nexport function two(): number {\n  \
                 return one();\n}\n",
            ),
        ],
    );
    let (_, errors, code) = jolt(&folder, &["check", "main.jolt"]);
    let expected = "\
error[import-cycle]: `./one` is imported by a file that it imports from itself
 --> two.jolt:1:1
  |
1 | import { one } from \"./one\";
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^ this import closes a circle of files
  |
help: move what both files need into a third file that imports from neither

1 error
";
    assert_eq!(errors, expected);
    assert_eq!(code, Some(1));
}

#[test]
fn a_program_starts_in_the_main_of_the_file_it_is_built_from() {
    let folder = project(
        "main_of_the_entry",
        &[
            (
                "main.jolt",
                "import { name } from \"./other\";\n\nfunction main() {\n  \
                 console.log(\"main\", name());\n}\n",
            ),
            (
                "other.jolt",
                "export function name(): string {\n  return \"other\";\n}\n\nfunction main() {\n  \
                 console.log(\"not run\");\n}\n",
            ),
        ],
    );
    let (printed, errors, code) = jolt(&folder, &["run", "main.jolt"]);
    assert_eq!((printed.as_str(), errors.as_str()), ("main other\n", ""));
    assert_eq!(code, Some(0));
    let (printed, _, _) = jolt(&folder, &["run", "other.jolt"]);
    assert_eq!(printed, "not run\n");
}

#[test]
fn a_test_file_imports_from_the_file_it_tests() {
    let folder = project(
        "test_file_imports",
        &[
            (
                "config.jolt",
                "export function double(n: number): number {\n  return n * 2;\n}\n",
            ),
            (
                "config.test.jolt",
                "import { test, expect } from \"std/test\";\nimport { double } from \
                 \"./config\";\n\ntest(\"doubles\", () => {\n  expect(double(4)).toBe(8);\n});\n",
            ),
        ],
    );
    let (printed, _, code) = jolt(&folder, &["test"]);
    let expected = "\
config.test.jolt
ok   doubles
1 test, 0 failed
1 file, 0 failed
";
    assert_eq!(printed, expected);
    assert_eq!(code, Some(0));
}

#[test]
fn export_lists_and_reexports_expose_values_and_types() {
    let folder = project(
        "export_lists_and_reexports",
        &[
            (
                "math.jolt",
                "\
export { add, SCALE as FACTOR, Point, Counter, Color };

const SCALE = 10;

function add(a: number, b: number): number {
  return a + b;
}

type Point = {
  x: number;
  y: number;
};

class Counter {
  value: number;
  constructor(value: number) {
    this.value = value;
  }
  static zero(): Counter {
    return new Counter(0);
  }
}

enum Color {
  Red,
  Green,
}
",
            ),
            (
                "barrel.jolt",
                "export { add as sum, FACTOR, Point, Counter, Color } from \"./math\";\n",
            ),
            (
                "main.jolt",
                "\
import { sum, FACTOR, Point, Counter, Color } from \"./barrel\";

const BIG = FACTOR * 3;

function main() {
  const p: Point = { x: sum(1, 2), y: BIG };
  const c = new Counter(p.x + p.y);
  const z = Counter.zero();
  console.log(c.value, z.value, Color.Green === Color.Green);
}
",
            ),
        ],
    );
    let (printed, errors, code) = jolt(&folder, &["run", "main.jolt"]);
    assert_eq!((printed.as_str(), errors.as_str()), ("33 0 true\n", ""));
    assert_eq!(code, Some(0));
}

#[test]
fn namespace_imports_reach_values_types_classes_enums_and_stdlib() {
    let folder = project(
        "namespace_imports",
        &[
            (
                "math.jolt",
                "\
export const SCALE = 5;

export function add(a: number, b: number): number {
  return a + b;
}

export function double(n: number): number {
  return n * 2;
}

export type Point = {
  x: number;
  y: number;
};

export class Counter {
  value: number;
  constructor(value: number) {
    this.value = value;
  }
  static zero(): Counter {
    return new Counter(0);
  }
}

export enum Color {
  Red,
  Blue,
}
",
            ),
            (
                "main.jolt",
                "\
import * as math from \"./math\";
import * as os from \"std/os\";

const TEN = math.SCALE * 2;

function main() {
  const p: math.Point = { x: math.add(2, 3), y: TEN };
  const c = new math.Counter(p.x + p.y);
  const z = math.Counter.zero();
  const doubled = [1, 2, 3].map(math.double);
  const missing = os.env(\"JOLT_DEFINITELY_UNSET_VAR_999\") ?? \"unset\";
  console.log(c.value, z.value, math.Color.Blue === math.Color.Blue, doubled, missing);
}
",
            ),
        ],
    );
    let (printed, errors, code) = jolt(&folder, &["run", "main.jolt"]);
    assert_eq!(
        (printed.as_str(), errors.as_str()),
        ("15 0 true [2, 4, 6] unset\n", "")
    );
    assert_eq!(code, Some(0));
}

#[test]
fn namespace_and_export_list_errors_are_reported() {
    let folder = project(
        "namespace_and_export_errors",
        &[
            (
                "math.jolt",
                "\
export const SCALE = 5;
export type Point = {
  x: number;
};
",
            ),
            (
                "bad.jolt",
                "\
import * as math from \"./math\";
export { nope } from \"./math\";

function main() {
  const a: math.Missing = 1;
  console.log(a);
  console.log(math.unknown);
  console.log(math.Point);
}
",
            ),
            (
                "assign.jolt",
                "\
import * as math from \"./math\";

function main() {
  math.SCALE = 2;
}
",
            ),
        ],
    );
    let (_, errors, code) = jolt(&folder, &["check", "bad.jolt"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("error[unknown-name]: `./math` has no `nope`"),
        "{errors}"
    );
    assert!(
        errors.contains("error[unknown-type]: `./math` has no type named `Missing`"),
        "{errors}"
    );
    assert!(
        errors.contains("error[unknown-member]: `./math` has no `unknown`"),
        "{errors}"
    );
    assert!(
        errors.contains("error[unknown-member]: `Point` in `./math` is a type, not a value"),
        "{errors}"
    );

    let (_, errors, code) = jolt(&folder, &["check", "assign.jolt"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("error[not-assignable]: an exported constant cannot be assigned"),
        "{errors}"
    );
}
