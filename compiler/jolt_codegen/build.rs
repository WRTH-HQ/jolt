//! Builds the runtime into a static library that `src/link.rs` keeps inside
//! the `jolt` tool.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=../../runtime/src");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let rustc = env::var_os("RUSTC").expect("cargo sets RUSTC");
    let target = env::var("TARGET").expect("cargo sets TARGET");

    let output = Command::new(rustc)
        .args(["--edition", "2024", "--crate-name", "jolt_runtime"])
        .args(["--crate-type", "staticlib", "--target", &target])
        .args(["-C", "opt-level=3", "-C", "panic=unwind"])
        .args(["--print", "native-static-libs", "-o"])
        .arg(out_dir.join("libjolt_runtime.a"))
        .arg("../../runtime/src/lib.rs")
        .output()
        .expect("rustc can be run");
    let messages = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "the runtime does not compile:\n{messages}"
    );

    // rustc names the system libraries a program that links the static
    // library also has to link.
    let libraries = messages
        .lines()
        .find_map(|line| line.split_once("native-static-libs: "))
        .map_or("", |(_, libraries)| libraries.trim());
    fs::write(out_dir.join("runtime-libraries.txt"), libraries)
        .expect("the build directory can be written");
}
