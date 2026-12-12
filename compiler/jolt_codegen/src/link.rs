//! Turns an object file into a program.

use std::fs;
use std::path::Path;
use std::process::Command;

const RUNTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libjolt_runtime.a"));

const RUNTIME_LIBRARIES: &str = include_str!(concat!(env!("OUT_DIR"), "/runtime-libraries.txt"));

const TRIM_DEBUG: &[&str] = if cfg!(target_os = "macos") {
    &["-Wl,-dead_strip"]
} else {
    &["-Wl,--gc-sections"]
};

const TRIM_RELEASE: &[&str] = if cfg!(target_os = "macos") {
    &["-Wl,-dead_strip", "-Wl,-S"]
} else {
    &["-Wl,--gc-sections", "-Wl,--strip-debug"]
};

/// Links `object` with the runtime into the program at `output`.
/// `directory` is a folder the linker's other input can be written to.
pub fn link(
    object: &Path,
    directory: &Path,
    output: &Path,
    optimize: bool,
    extra_args: &[String],
    runtime_lib: Option<&Path>,
) -> Result<(), String> {
    let runtime = match runtime_lib {
        Some(custom) => custom.to_path_buf(),
        None => match std::env::var_os("JOLT_RUNTIME_LIB") {
            Some(env_path) if !env_path.is_empty() => std::path::PathBuf::from(env_path),
            _ => {
                let bundled = directory.join("libjolt_runtime.a");
                fs::write(&bundled, RUNTIME)
                    .map_err(|error| format!("cannot write `{}`: {error}", bundled.display()))?;
                bundled
            }
        },
    };
    let trim = if optimize { TRIM_RELEASE } else { TRIM_DEBUG };
    // TODO: link with LLVM's own linker, so that no C compiler has to be
    // installed. Needs `lld` built into the `jolt` tool.
    let mut command = Command::new("cc");
    command
        .arg(object)
        .arg(&runtime)
        .args(RUNTIME_LIBRARIES.split_whitespace())
        .args(extra_args)
        .args(trim)
        .arg("-o")
        .arg(output);
    let linked = command
        .output()
        .map_err(|error| format!("cannot run the linker `cc`: {error}"))?;
    if linked.status.success() {
        return Ok(());
    }
    let messages = String::from_utf8_lossy(&linked.stderr);
    Err(format!("the linker `cc` failed:\n{messages}"))
}

/// Links `object` without the Jolt runtime into the program at `output`.
pub fn link_freestanding(
    object: &Path,
    output: &Path,
    optimize: bool,
    extra_args: &[String],
) -> Result<(), String> {
    let trim = if optimize { TRIM_RELEASE } else { TRIM_DEBUG };
    let linked = Command::new("cc")
        .arg(object)
        .arg("-lm")
        .args(extra_args)
        .args(trim)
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
