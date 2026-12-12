//! TCP networking primitives for `std/net`.
// projects #the-standard-library

use std::cell::{Cell, RefCell};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::ptr;
use std::slice;
use std::time::Duration;

use crate::array;
use crate::memory;
use crate::string::{self, JoltString, text};

const OK: u8 = 0;
const REFUSED: u8 = 1;
const ADDR_IN_USE: u8 = 2;
const RESET: u8 = 3;
const TIMED_OUT: u8 = 4;
const OTHER: u8 = 5;

thread_local! {
    static ERROR: RefCell<String> = const { RefCell::new(String::new()) };
    static KIND: Cell<u8> = const { Cell::new(OK) };
}

fn succeed() {
    KIND.set(OK);
}

fn fail(kind: u8, message: &str) {
    KIND.set(kind);
    ERROR.with(|last| message.clone_into(&mut last.borrow_mut()));
}

fn fail_with(error: &io::Error) {
    let kind = match error.kind() {
        io::ErrorKind::ConnectionRefused => REFUSED,
        io::ErrorKind::AddrInUse => ADDR_IN_USE,
        io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::BrokenPipe
        | io::ErrorKind::UnexpectedEof => RESET,
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => TIMED_OUT,
        _ => OTHER,
    };
    fail(kind, &error.to_string());
}

fn valid_port(port: f64) -> Option<u16> {
    if !port.is_finite() || port.fract() != 0.0 || !(0.0..=65535.0).contains(&port) {
        fail(OTHER, "port must be a whole number from 0 to 65535");
        return None;
    }
    Some(port as u16)
}

/// # Safety
/// `host` must be a live UTF-8 string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_listen(host: *const u8, length: usize, port: f64) -> usize {
    let Some(port) = valid_port(port) else {
        return 0;
    };
    // SAFETY: caller guarantees readable UTF-8 slice.
    let host = unsafe { text(host, length) };
    match TcpListener::bind((host, port)) {
        Ok(listener) => {
            memory::made();
            Box::into_raw(Box::new(listener)) as usize
        }
        Err(error) => {
            fail_with(&error);
            0
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live handle returned by `jolt_net_listen`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_listener_port(handle: usize) -> f64 {
    if handle == 0 {
        return 0.0;
    }
    // SAFETY: caller guarantees live listener handle.
    let listener = unsafe { &*(handle as *const TcpListener) };
    match listener.local_addr() {
        Ok(addr) => f64::from(addr.port()),
        Err(error) => {
            fail_with(&error);
            0.0
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live handle returned by `jolt_net_listen`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_accept(handle: usize) -> usize {
    if handle == 0 {
        fail(OTHER, "listener is closed");
        return 0;
    }
    // SAFETY: caller guarantees live listener handle.
    let listener = unsafe { &*(handle as *const TcpListener) };
    match listener.accept() {
        Ok((stream, _)) => {
            memory::made();
            Box::into_raw(Box::new(stream)) as usize
        }
        Err(error) => {
            fail_with(&error);
            0
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live handle returned by `jolt_net_listen`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_listener_close(handle: usize) {
    if handle != 0 {
        // SAFETY: caller transfers ownership of live listener handle.
        let _ = unsafe { Box::from_raw(handle as *mut TcpListener) };
        memory::freed();
    }
}

/// # Safety
/// `host` must be a live UTF-8 string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_connect(host: *const u8, length: usize, port: f64) -> usize {
    let Some(port) = valid_port(port) else {
        return 0;
    };
    // SAFETY: caller guarantees readable UTF-8 slice.
    let host = unsafe { text(host, length) };
    match TcpStream::connect((host, port)) {
        Ok(stream) => {
            memory::made();
            Box::into_raw(Box::new(stream)) as usize
        }
        Err(error) => {
            fail_with(&error);
            0
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live handle returned by `jolt_net_connect` or `jolt_net_accept`,
/// and `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_read(handle: usize, max_bytes: f64, out: *mut JoltString) {
    if handle == 0 {
        fail(OTHER, "stream is closed");
        // SAFETY: `out` is promised writable.
        unsafe { out.write(JoltString::null()) };
        return;
    }
    let cap = if !max_bytes.is_finite() || max_bytes <= 0.0 {
        0
    } else {
        (max_bytes as usize).min(16 * 1024 * 1024)
    };
    if cap == 0 {
        // SAFETY: `out` is promised writable.
        unsafe { out.write(string::new(&[])) };
        return;
    }
    // SAFETY: caller guarantees live stream handle.
    let stream = unsafe { &mut *(handle as *mut TcpStream) };
    let mut buf = vec![0u8; cap];
    match stream.read(&mut buf) {
        Ok(n) => match std::str::from_utf8(&buf[..n]) {
            Ok(chunk) => {
                let text = string::new(chunk.as_bytes());
                // SAFETY: `out` is promised writable.
                unsafe { out.write(text) };
            }
            Err(_) => {
                fail(OTHER, "received bytes are not valid UTF-8");
                // SAFETY: `out` is promised writable.
                unsafe { out.write(JoltString::null()) };
            }
        },
        Err(error) => {
            fail_with(&error);
            // SAFETY: `out` is promised writable.
            unsafe { out.write(JoltString::null()) };
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live stream handle, and `data..data+length` must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_write(handle: usize, data: *const u8, length: usize) -> f64 {
    if handle == 0 {
        fail(OTHER, "stream is closed");
        return -1.0;
    }
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees readable slice.
        unsafe { slice::from_raw_parts(data, length) }
    };
    // SAFETY: caller guarantees live stream handle.
    let stream = unsafe { &mut *(handle as *mut TcpStream) };
    match stream.write(bytes) {
        Ok(n) => n as f64,
        Err(error) => {
            fail_with(&error);
            -1.0
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live stream handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_set_read_timeout(handle: usize, ms: f64) -> u8 {
    if handle == 0 {
        fail(OTHER, "stream is closed");
        return 0;
    }
    let timeout = if ms.is_finite() && ms > 0.0 {
        Some(Duration::from_millis(ms as u64))
    } else {
        None
    };
    // SAFETY: caller guarantees live stream handle.
    let stream = unsafe { &*(handle as *const TcpStream) };
    match stream.set_read_timeout(timeout) {
        Ok(()) => 1,
        Err(error) => {
            fail_with(&error);
            0
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live stream handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_set_write_timeout(handle: usize, ms: f64) -> u8 {
    if handle == 0 {
        fail(OTHER, "stream is closed");
        return 0;
    }
    let timeout = if ms.is_finite() && ms > 0.0 {
        Some(Duration::from_millis(ms as u64))
    } else {
        None
    };
    // SAFETY: caller guarantees live stream handle.
    let stream = unsafe { &*(handle as *const TcpStream) };
    match stream.set_write_timeout(timeout) {
        Ok(()) => 1,
        Err(error) => {
            fail_with(&error);
            0
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live stream handle, and `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_peer_addr(handle: usize, out: *mut JoltString) {
    let text = if handle == 0 {
        string::new(&[])
    } else {
        // SAFETY: caller guarantees live stream handle.
        let stream = unsafe { &*(handle as *const TcpStream) };
        match stream.peer_addr() {
            Ok(addr) => string::new(addr.to_string().as_bytes()),
            Err(_) => string::new(&[]),
        }
    };
    // SAFETY: `out` is promised writable.
    unsafe { out.write(text) };
}

/// # Safety
/// `handle` must be 0 or a live stream handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_stream_close(handle: usize) {
    if handle != 0 {
        // SAFETY: caller transfers ownership of live stream handle.
        let _ = unsafe { Box::from_raw(handle as *mut TcpStream) };
        memory::freed();
    }
}

/// # Safety
/// `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_error(out: *mut JoltString) {
    let error = ERROR.with(|last| string::new(last.borrow().as_bytes()));
    // SAFETY: `out` is promised writable.
    unsafe { out.write(error) };
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_net_error_kind() -> f64 {
    f64::from(KIND.get())
}

/// Reads up to `max_bytes` raw bytes from `handle` into a `Bytes` array block.
/// Check `jolt_net_error_kind() !== 0` to detect failure.
///
/// # Safety
/// `handle` must be 0 or a live stream handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_read_bytes(handle: usize, max_bytes: f64) -> *mut u8 {
    if handle == 0 {
        fail(OTHER, "stream is closed");
        return ptr::null_mut();
    }
    let cap = if !max_bytes.is_finite() || max_bytes <= 0.0 {
        0
    } else {
        (max_bytes as usize).min(16 * 1024 * 1024)
    };
    if cap == 0 {
        succeed();
        return ptr::null_mut();
    }
    // SAFETY: caller guarantees live stream handle.
    let stream = unsafe { &mut *(handle as *mut TcpStream) };
    let mut buf = vec![0u8; cap];
    match stream.read(&mut buf) {
        Ok(n) => {
            succeed();
            array::from_bytes(&buf[..n])
        }
        Err(error) => {
            fail_with(&error);
            ptr::null_mut()
        }
    }
}

/// Writes `bytes` (`Bytes` array block) to `handle`, returning bytes written or -1 on error.
///
/// # Safety
/// `handle` must be 0 or a live stream handle, and `bytes` null or a live `Bytes` block.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_write_bytes(handle: usize, bytes: *mut u8) -> f64 {
    if handle == 0 {
        fail(OTHER, "stream is closed");
        return -1.0;
    }
    // SAFETY: caller promises live `Bytes` block and stream handle.
    let data = unsafe { array::as_bytes(bytes) };
    let stream = unsafe { &mut *(handle as *mut TcpStream) };
    match stream.write(data) {
        Ok(n) => {
            succeed();
            n as f64
        }
        Err(error) => {
            fail_with(&error);
            -1.0
        }
    }
}
