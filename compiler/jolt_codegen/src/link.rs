//! Turns an object file into a program.

use std::fs;
use std::path::Path;
use std::process::Command;

const RUNTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libjolt_runtime.a"));

const RUNTIME_LIBRARIES: &str = include_str!(concat!(env!("OUT_DIR"), "/runtime-libraries.txt"));

const TRIM: &[&str] = if cfg!(target_os = "macos") {
    &["-Wl,-dead_strip", "-Wl,-S"]
} else {
    &["-Wl,--gc-sections", "-Wl,--strip-debug"]
};

/// Links `object` with the runtime into the program at `output`.
/// `directory` is a folder the linker's other input can be written to.
pub fn link(object: &Path, directory: &Path, output: &Path) -> Result<(), String> {
    let runtime = directory.join("libjolt_runtime.a");
    fs::write(&runtime, RUNTIME)
        .map_err(|error| format!("cannot write `{}`: {error}", runtime.display()))?;
    // TODO: link with LLVM's own linker, so that no C compiler has to be
    // installed. Needs `lld` built into the `jolt` tool.
    let linked = Command::new("cc")
        .arg(object)
        .arg(&runtime)
        .args(RUNTIME_LIBRARIES.split_whitespace())
        .args(TRIM)
        .arg("-o")
        .arg(output)
        .output()
        .map_err(|error| format!("cannot run the linker `cc`: {error}"))?;
    if linked.status.success() {
        return Ok(());
    }
    let messages = String::from_utf8_lossy(&linked.stderr);
    Err(format!("the linker `cc` failed:\n{messages}"))
}

/// Links `object` without the Jolt runtime into the program at `output`.
pub fn link_freestanding(object: &Path, output: &Path) -> Result<(), String> {
    let linked = Command::new("cc")
        .arg(object)
        .arg("-lm")
        .args(TRIM)
        .arg("-o")
        .arg(output)
        .output()
        .map_err(|error| format!("cannot run the linker `cc`: {error}"))?;
    if linked.status.success() {
        return Ok(());
    }
    let messages = String::from_utf8_lossy(&linked.stderr);
    Err(format!("the linker `cc` failed:\n{messages}"))
}
