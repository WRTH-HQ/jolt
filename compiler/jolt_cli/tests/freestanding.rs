//! End-to-end checks for `"runtime": "none"` and `jolt.json` project config.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{self, Command};
use std::sync::atomic::{AtomicU32, Ordering};

use jolt::compile;
use jolt::diagnostic::ErrorName;
use jolt::project::RuntimeMode;
use jolt::source::SourceFile;

fn temp_project(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = env::temp_dir().join(format!("jolt-freestanding-{name}-{}-{id}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).expect("create temp project");
    dir
}

fn jolt_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_jolt"))
}

// low-level #without-an-operating-system
#[test]
fn freestanding_project_builds_and_runs_without_runtime() {
    let dir = temp_project("build");
    fs::write(
        dir.join("jolt.json"),
        r#"{
  "name": "bare",
  "entry": "src/main.jolt",
  "runtime": "none"
}
"#,
    )
    .expect("write jolt.json");

    fs::write(
        dir.join("src/main.jolt"),
        r#"import { wrap, clamp, safe } from "std/math";
import { Pointer, volatile, Atomic, sizeOf, alignOf } from "std/mem";

@extern("C")
declare function write(fd: i32, buf: Pointer<u8>, count: usize): isize;

@packed
type Header = { kind: u8; length: u32 };

@align(16)
type Aligned = { value: u64 };

function addOne<T>(x: T): T {
  return x;
}

function checkHeader(h: Header): Result<u8, i32> {
  if (sizeOf<Header>() !== 5 || alignOf<Aligned>() !== 16) {
    return Err(1);
  }
  const w: u8 = wrap.add(250 as u8, 10);
  const c: u8 = clamp.add(250 as u8, 20);
  const s = safe.add(200 as u8, 100);
  if (w !== 4 || c !== 255 || s !== null) {
    return Err(2);
  }
  let reg: u32 = 1;
  const ptr = Pointer.of(reg);
  unsafe volatile.write(ptr, 7);
  if (unsafe volatile.read(ptr) !== 7) {
    return Err(3);
  }
  const counter = new Atomic<u64>(10);
  counter.add(5);
  if (counter.load() !== 15 || !counter.compareExchange(15, 20)) {
    return Err(4);
  }
  return Ok(addOne(h.kind));
}

function writeOut(data: View<u8>) {
  const _n = unsafe write(1, data.pointer(), data.length as usize);
}

function main(): Result<void, i32> {
  const h: Header = { kind: 79, length: 4 };
  const first = try checkHeader(h);
  let out: Array<u8, 3> = Array.fill(10);
  out[0] = first;
  out[1] = 75;
  writeOut(out);
  return Ok();
}
"#,
    )
    .expect("write main.jolt");

    let binary = dir.join("bare");
    let build = Command::new(jolt_bin())
        .current_dir(&dir)
        .args(["build", "-o"])
        .arg(&binary)
        .output()
        .expect("run jolt build");
    assert!(
        build.status.success(),
        "jolt build failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );

    if let Ok(nm) = Command::new("nm").arg(&binary).output()
        && nm.status.success()
    {
        let symbols = String::from_utf8_lossy(&nm.stdout);
        for line in symbols.lines() {
            assert!(
                !line.contains(" jolt_"),
                "freestanding binary linked a runtime symbol: {line}"
            );
        }
    }

    let run_bin = Command::new(&binary).output().expect("run built binary");
    assert!(run_bin.status.success());
    assert_eq!(String::from_utf8_lossy(&run_bin.stdout), "OK\n");

    let run_cli = Command::new(jolt_bin())
        .current_dir(&dir)
        .arg("run")
        .output()
        .expect("run jolt run");
    assert!(
        run_cli.status.success(),
        "jolt run failed:\n{}",
        String::from_utf8_lossy(&run_cli.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run_cli.stdout), "OK\n");

    let _ = fs::remove_dir_all(&dir);
}

// low-level #without-an-operating-system
#[test]
fn freestanding_main_err_exits_with_code_1_without_runtime() {
    let dir = temp_project("err");
    let source_path = dir.join("src/main.jolt");
    fs::write(
        &source_path,
        r#"function main(): Result<void, i32> {
  return Err(42);
}
"#,
    )
    .expect("write main.jolt");

    let status = Command::new(jolt_bin())
        .args(["run", "--runtime", "none"])
        .arg(&source_path)
        .status()
        .expect("run jolt run --runtime none");
    assert_eq!(status.code(), Some(1));

    let _ = fs::remove_dir_all(&dir);
}

// low-level #without-an-operating-system
#[test]
fn freestanding_rejects_runtime_and_heap_features() {
    let cases: &[(&str, &str)] = &[
        (
            "growable array",
            r#"function main() {
  const xs = [1, 2, 3];
  const _n = xs.length;
}
"#,
        ),
        (
            "Map",
            r#"function main() {
  const m = new Map<i32, i32>();
  const _n = m.size;
}
"#,
        ),
        (
            "Set",
            r#"function main() {
  const s = new Set<i32>();
  const _n = s.size;
}
"#,
        ),
        (
            "console.log",
            r#"function main() {
  console.log(1);
}
"#,
        ),
        (
            "panic",
            r#"function main() {
  panic("boom");
}
"#,
        ),
        (
            "async function",
            r#"async function work(): Promise<i32> {
  return 1;
}
function main() {}
"#,
        ),
        (
            "std/fs import",
            r#"import { exists } from "std/fs";
function main() {
  const _ok = exists("a");
}
"#,
        ),
        (
            "recursive type",
            r#"type Node = { value: i32; next: Node? };
function main() {
  const n: Node = { value: 1 };
  const _v = n.value;
}
"#,
        ),
        (
            "dynamic interface value",
            r#"interface Area {
  area(): number;
}
class Square implements Area {
  side: number;
  constructor(side: number) {
    this.side = side;
  }
  area(): number {
    return this.side * this.side;
  }
}
function main() {
  const shape: Area = new Square(2);
  const _a = shape.area();
}
"#,
        ),
        (
            "template string",
            r#"function main() {
  const x = 1;
  const _s = `value ${x}`;
}
"#,
        ),
        (
            "string concat",
            r#"function main() {
  const a = "hi";
  const _b = a + "!";
}
"#,
        ),
        (
            "kept capturing closure",
            r#"function main() {
  const k: i32 = 10;
  const f = (x: i32): i32 => x + k;
  const _y = f(1);
}
"#,
        ),
    ];

    for &(label, code) in cases {
        let source = SourceFile::new("main.jolt".to_owned(), code.to_owned()).expect("small test");
        let default_errors = compile::check(&source);
        assert!(
            default_errors.is_empty(),
            "case `{label}` should pass under default runtime, got:\n{}",
            default_errors
                .iter()
                .map(|d| d.render(&source))
                .collect::<Vec<_>>()
                .join("\n")
        );

        let freestanding_errors = compile::check_with(&source, RuntimeMode::None);
        assert!(
            freestanding_errors
                .iter()
                .any(|d| d.name == ErrorName::RuntimeRequired),
            "case `{label}` must be rejected with runtime-required under RuntimeMode::None, got: {freestanding_errors:?}"
        );
    }
}

// low-level #without-an-operating-system
#[test]
fn jolt_check_respects_jolt_json_runtime_none() {
    let dir = temp_project("check");
    fs::write(
        dir.join("jolt.json"),
        r#"{ "entry": "src/main.jolt", "runtime": "none" }"#,
    )
    .expect("write jolt.json");
    fs::write(
        dir.join("src/main.jolt"),
        r#"function main() {
  console.log(1);
}
"#,
    )
    .expect("write main.jolt");

    let check = Command::new(jolt_bin())
        .current_dir(&dir)
        .arg("check")
        .output()
        .expect("run jolt check");
    assert!(!check.status.success());
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert!(
        stderr.contains("error[runtime-required]"),
        "expected runtime-required diagnostic, got:\n{stderr}"
    );

    let _ = fs::remove_dir_all(&dir);
}

// projects #modules
#[test]
fn freestanding_const_lookup_table_works() {
    let dir = temp_project("const_table");
    fs::write(
        dir.join("jolt.json"),
        r#"{ "entry": "src/main.jolt", "runtime": "none" }"#,
    )
    .expect("write jolt.json");
    fs::write(
        dir.join("src/main.jolt"),
        r#"function build(): Array<u32, 8> {
  let out: Array<u32, 8> = Array.fill(0);
  for (let i: u32 = 0; i < 8; i += 1) {
    out[i as usize] = i * i;
  }
  return out;
}

const SQUARES: Array<u32, 8> = build();
const HEADER = { magic: 7 as u32, count: 8 as u32 };

function main(): Result<void, i32> {
  if (SQUARES[5] !== 25 || HEADER.magic !== 7) {
    return Err(1);
  }
  return Ok();
}
"#,
    )
    .expect("write main.jolt");

    let run = Command::new(jolt_bin())
        .current_dir(&dir)
        .arg("run")
        .output()
        .expect("run freestanding const table");
    assert!(
        run.status.success(),
        "freestanding const table failed:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn freestanding_std_math_and_mem_helpers_work() {
    let dir = temp_project("std_math_mem");
    fs::write(
        dir.join("jolt.json"),
        r#"{ "entry": "src/main.jolt", "runtime": "none" }"#,
    )
    .expect("write jolt.json");
    fs::write(
        dir.join("src/main.jolt"),
        r#"import { gcd, isPowerOfTwo, nextPowerOfTwo } from "std/math";
import { alignDown, alignUp, isAligned } from "std/mem";

function main(): Result<void, i32> {
  if (gcd(18, 24) !== 6 || !isPowerOfTwo(16) || nextPowerOfTwo(9) !== 16) {
    return Err(1);
  }
  if (!isAligned(32, 16) || alignDown(29, 16) !== 16 || alignUp(29, 16) !== 32) {
    return Err(2);
  }
  return Ok();
}
"#,
    )
    .expect("write main.jolt");

    let run = Command::new(jolt_bin())
        .current_dir(&dir)
        .arg("run")
        .output()
        .expect("run freestanding math/mem helpers");
    assert!(
        run.status.success(),
        "freestanding math/mem helpers failed:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );

    let _ = fs::remove_dir_all(&dir);
}
