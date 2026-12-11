//! `console`: the lines a program prints and logs.
//!
//! The compiler turns one `console.log(a, b)` into
//! [`jolt_console_begin`], a call for each value with
//! [`jolt_console_log_space`] between them, and [`jolt_console_log_end`]
//! after the last. An object is put together first, as a [`Shown`]. Each
//! call takes the stream the line goes to: [`ERRORS`] for everything but
//! `console.log`, which goes to standard output.
//!
//! A log line has a level. One below the level that `JOLT_LOG` asks for
//! is not written: the calls that would write it do nothing.
//!
//! A line is put together on the thread that writes it, and written at
//! once at its end: lines of tasks on other cores are never mixed into
//! it. Nothing waits between the start of a line and its end.
// projects #the-program-entry

use std::cell::{Cell, RefCell};
use std::env;
use std::io::{self, Write};
use std::sync::OnceLock;

use crate::number;
use crate::show::{self, Shown};
use crate::string;

/// The stream number of standard error.
const ERRORS: u32 = 2;

/// What `console.log` and `console.error` are to [`jolt_console_begin`]:
/// lines that are always written, with nothing in front.
const PRINTED: u32 = 1;

/// The levels of the log lines, as [`jolt_console_begin`] takes them, and
/// the word each is written with. A higher number is a lower level.
const LEVELS: [(u32, &str); 4] = [(2, "warn"), (3, "info"), (4, "debug"), (5, "trace")];

/// The level log lines are written down to when `JOLT_LOG` names none.
const USUAL_LEVEL: u32 = 3;

thread_local! {
    /// Whether the line being written is a log line below the level that
    /// is asked for, so that nothing of it is written.
    static MUTED: Cell<bool> = const { Cell::new(false) };
    /// The line being put together, until it ends, and the stream it
    /// goes to.
    static LINE: RefCell<(u32, Vec<u8>)> = const { RefCell::new((0, Vec::new())) };
}

/// The lowest level that is written: what `JOLT_LOG` names, read once.
fn lowest_level() -> u32 {
    static LOWEST: OnceLock<u32> = OnceLock::new();
    *LOWEST.get_or_init(|| {
        let asked = env::var("JOLT_LOG").unwrap_or_default();
        let named = LEVELS.iter().find(|(_, word)| *word == asked);
        match (named, asked.as_str()) {
            (Some(&(level, _)), _) => level,
            (None, "off") => PRINTED,
            (None, _) => USUAL_LEVEL,
        }
    })
}

/// Starts a line. `level` is [`PRINTED`] or below for `console.log` and
/// `console.error`, and one of [`LEVELS`] for a log line, which starts
/// with its level, or is left unwritten when the level is not asked for.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_begin(level: u32) {
    let word = LEVELS.iter().find(|(known, _)| *known == level);
    let Some((_, word)) = word else {
        MUTED.with(|muted| muted.set(false));
        return;
    };
    let is_muted = level > lowest_level();
    MUTED.with(|muted| muted.set(is_muted));
    write(ERRORS, format!("[{word}] ").as_bytes());
}

/// Writes to standard output, or to standard error when `stream` is
/// [`ERRORS`]. A program whose output is closed keeps running, as it does
/// when it prints nothing.
fn write(stream: u32, bytes: &[u8]) {
    if MUTED.with(Cell::get) {
        return;
    }
    LINE.with_borrow_mut(|(to, line)| {
        *to = stream;
        line.extend_from_slice(bytes);
    });
}

/// Writes what was put together of the line on this thread, whole.
fn line_ended() {
    let (stream, line) = LINE.with_borrow_mut(std::mem::take);
    let _ = match stream {
        ERRORS => io::stderr().lock().write_all(&line),
        _ => io::stdout().lock().write_all(&line),
    };
}

/// Writes what was put together of a line that the program stops in the
/// middle of, and everything written before it.
pub(crate) fn stopping() {
    line_ended();
    let _ = io::stdout().flush();
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_number(stream: u32, value: f64) {
    write(stream, number::text(value).as_bytes());
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_f32(stream: u32, value: f32) {
    write(stream, number::f32_text(value).as_bytes());
}

/// Writes a signed integer of any size.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_integer(stream: u32, value: i64) {
    write(stream, value.to_string().as_bytes());
}

/// Writes an unsigned integer of any size.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_unsigned(stream: u32, value: u64) {
    write(stream, value.to_string().as_bytes());
}

/// `value` is 0 for `false` and 1 for `true`.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_boolean(stream: u32, value: u8) {
    write(stream, if value == 0 { b"false" } else { b"true" });
}

/// # Safety
///
/// `text` must be a live string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_console_log_string(stream: u32, text: *const u8, length: usize) {
    // SAFETY: the caller promises it is a live string of that length.
    write(stream, unsafe { string::bytes(text, length) });
}

/// Writes an object that was put together as a [`Shown`].
///
/// # Safety
///
/// `shown` must come from [`show::jolt_shown_new`] and not be finished
/// before, with every object in it closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_console_log_shown(stream: u32, shown: *mut Shown) {
    // SAFETY: the caller promises all of it.
    write(stream, unsafe { show::finish(shown) }.as_bytes());
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_space(stream: u32) {
    write(stream, b" ");
}

/// Ends the line that [`jolt_console_begin`] started.
#[unsafe(no_mangle)]
pub extern "C" fn jolt_console_log_end(stream: u32) {
    write(stream, b"\n");
    line_ended();
    MUTED.with(|muted| muted.set(false));
}
