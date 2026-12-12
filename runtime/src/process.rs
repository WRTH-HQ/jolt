//! Process environment, exit, and child process execution (`std/os` and `std/process`).
// projects #the-program-entry, projects #the-standard-library

use std::cell::{Cell, RefCell};
use std::env;
use std::io;
use std::process::{self, Command};

use crate::memory;
use crate::string::{self, JoltString, text};

const OK: u8 = 0;
const NOT_FOUND: u8 = 1;
const DENIED: u8 = 2;
const OTHER: u8 = 3;

thread_local! {
    static ERROR: RefCell<String> = const { RefCell::new(String::new()) };
    static KIND: Cell<u8> = const { Cell::new(OK) };
}

fn succeed() {
    KIND.set(OK);
}

fn fail_with(error: &io::Error) {
    let kind = match error.kind() {
        io::ErrorKind::NotFound => NOT_FOUND,
        io::ErrorKind::PermissionDenied => DENIED,
        _ => OTHER,
    };
    KIND.set(kind);
    ERROR.with(|last| error.to_string().clone_into(&mut last.borrow_mut()));
}

fn fail(message: &str) {
    KIND.set(OTHER);
    ERROR.with(|last| message.clone_into(&mut last.borrow_mut()));
}

/// Writes what the program was started with under the number `index` to
/// `result`: the path of the program for 0, and its arguments from 1 on.
/// Writes `null` where there is none.
///
/// # Safety
///
/// `result` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_os_argument(index: f64, result: *mut JoltString) {
    let given = env::args_os().nth(index as usize);
    let given = given.map(|given| string::new(given.to_string_lossy().as_bytes()));
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(given.unwrap_or_else(JoltString::null)) };
}

/// Writes the value of the variable of the environment called `name` to
/// `result`, or `null` where there is no such variable.
///
/// # Safety
///
/// `name` must be a live string of `length` bytes, and `result` must be
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_os_variable(name: *const u8, length: usize, result: *mut JoltString) {
    // SAFETY: the caller promises a live string of that length.
    let name = unsafe { text(name, length) };
    // A name the system cannot look up names no variable.
    let is_name = !name.is_empty() && !name.contains(['=', '\0']);
    let value = is_name.then(|| env::var_os(name)).flatten();
    let value = value.map(|value| string::new(value.to_string_lossy().as_bytes()));
    // SAFETY: the caller promises `result` is writable.
    unsafe { result.write(value.unwrap_or_else(JoltString::null)) };
}

/// Ends the program at once with `code` as its exit code.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_os_exit(code: f64) -> ! {
    crate::console::stopping();
    let code = if code.is_nan() { 0 } else { code as i32 };
    process::exit(code)
}

struct ChildCmd {
    program: String,
    args: Vec<String>,
    envs: Vec<(String, String)>,
    cwd: Option<String>,
    status: i32,
    stdout: String,
    stderr: String,
}

/// # Safety
/// `program` must be a live UTF-8 string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_proc_new(program: *const u8, length: usize) -> usize {
    // SAFETY: caller guarantees readable UTF-8 slice.
    let program = unsafe { text(program, length) }.to_owned();
    memory::made();
    Box::into_raw(Box::new(ChildCmd {
        program,
        args: Vec::new(),
        envs: Vec::new(),
        cwd: None,
        status: -1,
        stdout: String::new(),
        stderr: String::new(),
    })) as usize
}

/// # Safety
/// `handle` must be a live command handle and `arg` a live UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_proc_arg(handle: usize, arg: *const u8, length: usize) {
    if handle == 0 {
        return;
    }
    // SAFETY: caller guarantees live handle and UTF-8 slice.
    let cmd = unsafe { &mut *(handle as *mut ChildCmd) };
    let arg = unsafe { text(arg, length) };
    cmd.args.push(arg.to_owned());
}

/// # Safety
/// `handle` must be live and `key`/`val` live UTF-8 strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_proc_env(
    handle: usize,
    key: *const u8,
    key_len: usize,
    val: *const u8,
    val_len: usize,
) {
    if handle == 0 {
        return;
    }
    // SAFETY: caller guarantees live handle and UTF-8 slices.
    let cmd = unsafe { &mut *(handle as *mut ChildCmd) };
    let key = unsafe { text(key, key_len) };
    let val = unsafe { text(val, val_len) };
    cmd.envs.push((key.to_owned(), val.to_owned()));
}

/// # Safety
/// `handle` must be live and `dir` a live UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_proc_cwd(handle: usize, dir: *const u8, length: usize) {
    if handle == 0 {
        return;
    }
    // SAFETY: caller guarantees live handle and UTF-8 slice.
    let cmd = unsafe { &mut *(handle as *mut ChildCmd) };
    let dir = unsafe { text(dir, length) };
    cmd.cwd = Some(dir.to_owned());
}

/// # Safety
/// `handle` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_proc_run(handle: usize) -> u8 {
    if handle == 0 {
        fail("command handle is closed");
        return 0;
    }
    // SAFETY: caller guarantees live handle.
    let cmd = unsafe { &mut *(handle as *mut ChildCmd) };
    let mut proc = Command::new(&cmd.program);
    proc.args(&cmd.args);
    for (k, v) in &cmd.envs {
        proc.env(k, v);
    }
    if let Some(dir) = &cmd.cwd {
        proc.current_dir(dir);
    }
    match proc.output() {
        Ok(out) => {
            succeed();
            cmd.status = out.status.code().unwrap_or(-1);
            cmd.stdout = String::from_utf8_lossy(&out.stdout).into_owned();
            cmd.stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            1
        }
        Err(error) => {
            fail_with(&error);
            0
        }
    }
}

/// # Safety
/// `handle` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_proc_status(handle: usize) -> f64 {
    if handle == 0 {
        return -1.0;
    }
    // SAFETY: caller guarantees live handle.
    let cmd = unsafe { &*(handle as *const ChildCmd) };
    f64::from(cmd.status)
}

/// # Safety
/// `handle` must be live and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_proc_stdout(handle: usize, out: *mut JoltString) {
    let text = if handle == 0 {
        string::new(&[])
    } else {
        // SAFETY: caller guarantees live handle.
        let cmd = unsafe { &*(handle as *const ChildCmd) };
        string::new(cmd.stdout.as_bytes())
    };
    // SAFETY: `out` is writable.
    unsafe { out.write(text) };
}

/// # Safety
/// `handle` must be live and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_proc_stderr(handle: usize, out: *mut JoltString) {
    let text = if handle == 0 {
        string::new(&[])
    } else {
        // SAFETY: caller guarantees live handle.
        let cmd = unsafe { &*(handle as *const ChildCmd) };
        string::new(cmd.stderr.as_bytes())
    };
    // SAFETY: `out` is writable.
    unsafe { out.write(text) };
}

/// # Safety
/// `handle` must be 0 or a live handle from `jolt_proc_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_proc_free(handle: usize) {
    if handle != 0 {
        // SAFETY: caller transfers ownership.
        let _ = unsafe { Box::from_raw(handle as *mut ChildCmd) };
        memory::freed();
    }
}

/// Writes the current working directory to `out`, or `null` on error.
///
/// # Safety
/// `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_proc_current_dir(out: *mut JoltString) {
    let value = match env::current_dir() {
        Ok(dir) => {
            succeed();
            Some(string::new(dir.to_string_lossy().as_bytes()))
        }
        Err(error) => {
            fail_with(&error);
            None
        }
    };
    // SAFETY: `out` is writable.
    unsafe { out.write(value.unwrap_or_else(JoltString::null)) };
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_proc_pid() -> f64 {
    f64::from(process::id())
}

/// # Safety
/// `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_proc_error(out: *mut JoltString) {
    let text = ERROR.with(|last| string::new(last.borrow().as_bytes()));
    // SAFETY: `out` is writable.
    unsafe { out.write(text) };
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_proc_error_kind() -> f64 {
    f64::from(KIND.get())
}
