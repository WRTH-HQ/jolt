//! Verifies DWARF debug metadata in compiled binaries.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_dir(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = env::temp_dir().join(format!("jolt-dwarf-{name}-{}-{id}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn jolt_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_jolt"))
}

fn dump_dwarf(binary: &Path) -> Option<String> {
    for tool in ["llvm-dwarfdump-18", "llvm-dwarfdump", "dwarfdump"] {
        if let Ok(out) = Command::new(tool)
            .args(["--debug-info", "--debug-line"])
            .arg(binary)
            .output()
            && out.status.success()
        {
            return Some(String::from_utf8_lossy(&out.stdout).into_owned());
        }
    }
    if let Ok(out) = Command::new("readelf")
        .args(["--debug-dump=info,decodedline"])
        .arg(binary)
        .output()
        && out.status.success()
    {
        return Some(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    None
}

#[test]
fn debug_build_emits_dwarf_for_files_functions_lines_and_locals() {
    let dir = temp_dir("basic");
    let helper = dir.join("helper.jt");
    let main = dir.join("main.jt");
    let debug_bin = dir.join("app-debug");
    let release_bin = dir.join("app-release");

    fs::write(
        &helper,
        "\
export function compute(x: i32, y: i32): i32 {
  const total: i32 = x + y;
  return total * 2;
}
",
    )
    .expect("write helper.jt");

    fs::write(
        &main,
        "\
import { compute } from \"./helper\";

function main() {
  const answer: i32 = compute(10, 11);
  console.log(answer);
}
",
    )
    .expect("write main.jt");

    let built = Command::new(jolt_bin())
        .args(["build"])
        .arg(&main)
        .args(["-o"])
        .arg(&debug_bin)
        .output()
        .expect("run jolt build");
    assert!(
        built.status.success(),
        "debug build failed:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let ran = Command::new(&debug_bin).output().expect("run debug binary");
    assert!(ran.status.success());
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "42");

    let dump = dump_dwarf(&debug_bin).expect("a DWARF dumper is installed");
    assert!(
        dump.contains("DW_TAG_compile_unit"),
        "missing DW_TAG_compile_unit in DWARF:\n{dump}"
    );
    assert!(
        dump.contains("\"jolt\""),
        "missing jolt producer in DWARF:\n{dump}"
    );
    assert!(
        dump.contains("main.jt"),
        "missing main.jt in DWARF:\n{dump}"
    );
    assert!(
        dump.contains("helper.jt"),
        "missing helper.jt in DWARF:\n{dump}"
    );
    assert!(
        dump.contains("DW_TAG_subprogram"),
        "missing DW_TAG_subprogram in DWARF:\n{dump}"
    );
    assert!(
        dump.contains("\"compute\""),
        "missing compute subprogram in DWARF:\n{dump}"
    );
    assert!(
        dump.contains("\"total\""),
        "missing local variable total in DWARF:\n{dump}"
    );
    assert!(
        dump.contains("\"answer\""),
        "missing local variable answer in DWARF:\n{dump}"
    );

    let released = Command::new(jolt_bin())
        .args(["build", "--release"])
        .arg(&main)
        .args(["-o"])
        .arg(&release_bin)
        .output()
        .expect("run jolt build --release");
    assert!(
        released.status.success(),
        "release build failed:\n{}",
        String::from_utf8_lossy(&released.stderr)
    );
    let ran_release = Command::new(&release_bin)
        .output()
        .expect("run release binary");
    assert!(ran_release.status.success());
    assert_eq!(String::from_utf8_lossy(&ran_release.stdout).trim(), "42");

    let _ = fs::remove_dir_all(&dir);
}
