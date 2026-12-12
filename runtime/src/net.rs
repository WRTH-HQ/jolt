//! Non-blocking async TCP networking primitives for `std/net`.
// projects #the-standard-library

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
#[cfg(unix)]
use std::os::fd::AsRawFd;
use std::ptr;
use std::slice;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::array;
use crate::memory;
use crate::string::{self, JoltString, text};
use crate::task::io::{IoCleanup, POLLIN, POLLOUT, new_done_task, submit_blocking, submit_fd_op};

const OK: u8 = 0;
const REFUSED: u8 = 1;
const ADDR_IN_USE: u8 = 2;
const RESET: u8 = 3;
const TIMED_OUT: u8 = 4;
const OTHER: u8 = 5;

const MAX_READ_CAP: usize = 16 * 1024 * 1024;

struct NetListener {
    listener: Option<TcpListener>,
    last_error: Mutex<(u8, String)>,
}

struct NetStream {
    stream: Option<TcpStream>,
    read_timeout: Mutex<Option<Duration>>,
    write_timeout: Mutex<Option<Duration>>,
    last_error: Mutex<(u8, String)>,
}

impl NetListener {
    fn ok(listener: TcpListener) -> usize {
        memory::made();
        Arc::into_raw(Arc::new(Self {
            listener: Some(listener),
            last_error: Mutex::new((OK, String::new())),
        })) as usize
    }

    fn err(kind: u8, message: String) -> usize {
        memory::made();
        Arc::into_raw(Arc::new(Self {
            listener: None,
            last_error: Mutex::new((kind, message)),
        })) as usize
    }

    fn set_ok(&self) {
        let mut err = self.last_error.lock().unwrap_or_else(|p| p.into_inner());
        err.0 = OK;
        err.1.clear();
    }

    fn set_error(&self, kind: u8, message: String) {
        let mut err = self.last_error.lock().unwrap_or_else(|p| p.into_inner());
        err.0 = kind;
        err.1 = message;
    }
}

impl NetStream {
    fn ok(stream: TcpStream) -> usize {
        memory::made();
        Arc::into_raw(Arc::new(Self {
            stream: Some(stream),
            read_timeout: Mutex::new(None),
            write_timeout: Mutex::new(None),
            last_error: Mutex::new((OK, String::new())),
        })) as usize
    }

    fn err(kind: u8, message: String) -> usize {
        memory::made();
        Arc::into_raw(Arc::new(Self {
            stream: None,
            read_timeout: Mutex::new(None),
            write_timeout: Mutex::new(None),
            last_error: Mutex::new((kind, message)),
        })) as usize
    }

    fn set_ok(&self) {
        let mut err = self.last_error.lock().unwrap_or_else(|p| p.into_inner());
        err.0 = OK;
        err.1.clear();
    }

    fn set_error(&self, kind: u8, message: String) {
        let mut err = self.last_error.lock().unwrap_or_else(|p| p.into_inner());
        err.0 = kind;
        err.1 = message;
    }

    fn read_deadline(&self) -> Option<Instant> {
        let guard = self.read_timeout.lock().unwrap_or_else(|p| p.into_inner());
        guard.map(|d| Instant::now() + d)
    }

    fn write_deadline(&self) -> Option<Instant> {
        let guard = self.write_timeout.lock().unwrap_or_else(|p| p.into_inner());
        guard.map(|d| Instant::now() + d)
    }
}

fn error_kind(error: &io::Error) -> u8 {
    match error.kind() {
        io::ErrorKind::ConnectionRefused => REFUSED,
        io::ErrorKind::AddrInUse => ADDR_IN_USE,
        io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::BrokenPipe
        | io::ErrorKind::UnexpectedEof => RESET,
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => TIMED_OUT,
        _ => OTHER,
    }
}

fn valid_port(port: f64) -> Result<u16, String> {
    if !port.is_finite() || port.fract() != 0.0 || !(0.0..=65535.0).contains(&port) {
        return Err("port must be a whole number from 0 to 65535".to_owned());
    }
    Ok(port as u16)
}

fn clamp_read_cap(max_bytes: f64) -> usize {
    if !max_bytes.is_finite() || max_bytes <= 0.0 {
        0
    } else {
        (max_bytes as usize).min(MAX_READ_CAP)
    }
}

/// # Safety
/// `handle` must be a live handle returned by `jolt_net_listen_async`.
unsafe fn clone_listener(handle: usize) -> Arc<NetListener> {
    let ptr = handle as *const NetListener;
    // SAFETY: caller guarantees `handle` is live; incrementing count before cloning preserves the handle.
    unsafe {
        Arc::increment_strong_count(ptr);
        Arc::from_raw(ptr)
    }
}

/// # Safety
/// `handle` must be a live handle returned by `jolt_net_connect_async` or `jolt_net_accept_async`.
unsafe fn clone_stream(handle: usize) -> Arc<NetStream> {
    let ptr = handle as *const NetStream;
    // SAFETY: caller guarantees `handle` is live; incrementing count before cloning preserves the handle.
    unsafe {
        Arc::increment_strong_count(ptr);
        Arc::from_raw(ptr)
    }
}

/// # Safety
/// `host` must be a live UTF-8 string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_listen_async(
    host: *const u8,
    length: usize,
    port: f64,
) -> *mut u8 {
    let port = match valid_port(port) {
        Ok(p) => p,
        Err(msg) => {
            return new_done_task(IoCleanup::ListenerHandle, NetListener::err(OTHER, msg));
        }
    };
    // SAFETY: caller guarantees readable UTF-8 slice.
    let host = unsafe { text(host, length) };
    let handle = match TcpListener::bind((host, port)) {
        Ok(listener) => match listener.set_nonblocking(true) {
            Ok(()) => NetListener::ok(listener),
            Err(error) => NetListener::err(error_kind(&error), error.to_string()),
        },
        Err(error) => NetListener::err(error_kind(&error), error.to_string()),
    };
    new_done_task(IoCleanup::ListenerHandle, handle)
}

/// # Safety
/// `handle` must be 0 or a live listener handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_listener_ok(handle: usize) -> u8 {
    if handle == 0 {
        return 0;
    }
    // SAFETY: caller guarantees live listener handle.
    u8::from(
        unsafe { &*(handle as *const NetListener) }
            .listener
            .is_some(),
    )
}

/// # Safety
/// `handle` must be 0 or a live listener handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_listener_port(handle: usize) -> f64 {
    if handle == 0 {
        return 0.0;
    }
    // SAFETY: caller guarantees live listener handle.
    let holder = unsafe { &*(handle as *const NetListener) };
    let Some(listener) = holder.listener.as_ref() else {
        return 0.0;
    };
    match listener.local_addr() {
        Ok(addr) => f64::from(addr.port()),
        Err(error) => {
            holder.set_error(error_kind(&error), error.to_string());
            0.0
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live listener handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_accept_async(handle: usize) -> *mut u8 {
    if handle == 0 {
        return new_done_task(IoCleanup::StreamHandle, 0usize);
    }
    // SAFETY: caller guarantees live listener handle.
    let holder = unsafe { clone_listener(handle) };
    let Some(listener) = holder.listener.as_ref() else {
        holder.set_error(OTHER, "listener is closed".to_owned());
        return new_done_task(IoCleanup::StreamHandle, 0usize);
    };
    match listener.accept() {
        Ok((stream, _)) => match stream.set_nonblocking(true) {
            Ok(()) => {
                holder.set_ok();
                return new_done_task(IoCleanup::StreamHandle, NetStream::ok(stream));
            }
            Err(error) => {
                holder.set_error(error_kind(&error), error.to_string());
                return new_done_task(IoCleanup::StreamHandle, 0usize);
            }
        },
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
        Err(error) => {
            holder.set_error(error_kind(&error), error.to_string());
            return new_done_task(IoCleanup::StreamHandle, 0usize);
        }
    }
    #[cfg(unix)]
    {
        let fd = listener.as_raw_fd();
        submit_fd_op(
            fd,
            POLLIN,
            None,
            IoCleanup::StreamHandle,
            size_of::<usize>(),
            Box::new(move |out, _timed_out| {
                let Some(listener) = holder.listener.as_ref() else {
                    holder.set_error(OTHER, "listener is closed".to_owned());
                    // SAFETY: `out` points to a writable `usize` task result slot.
                    unsafe { out.cast::<usize>().write(0) };
                    return true;
                };
                match listener.accept() {
                    Ok((stream, _)) => {
                        let stream_handle = match stream.set_nonblocking(true) {
                            Ok(()) => {
                                holder.set_ok();
                                NetStream::ok(stream)
                            }
                            Err(error) => {
                                holder.set_error(error_kind(&error), error.to_string());
                                0
                            }
                        };
                        // SAFETY: `out` points to a writable `usize` task result slot.
                        unsafe { out.cast::<usize>().write(stream_handle) };
                        true
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
                    Err(error) => {
                        holder.set_error(error_kind(&error), error.to_string());
                        // SAFETY: `out` points to a writable `usize` task result slot.
                        unsafe { out.cast::<usize>().write(0) };
                        true
                    }
                }
            }),
        )
    }
}

/// # Safety
/// `handle` must be 0 or a live listener handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_listener_close(handle: usize) {
    if handle != 0 {
        // SAFETY: caller transfers ownership of live listener handle.
        let _ = unsafe { Arc::from_raw(handle as *const NetListener) };
        memory::freed();
    }
}

/// # Safety
/// `handle` must be 0 or a live listener handle, and `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_listener_error(handle: usize, out: *mut JoltString) {
    let message = if handle == 0 {
        string::new(b"listener is closed")
    } else {
        // SAFETY: caller guarantees live listener handle.
        let holder = unsafe { &*(handle as *const NetListener) };
        let err = holder.last_error.lock().unwrap_or_else(|p| p.into_inner());
        string::new(err.1.as_bytes())
    };
    // SAFETY: `out` is promised writable.
    unsafe { out.write(message) };
}

/// # Safety
/// `handle` must be 0 or a live listener handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_listener_error_kind(handle: usize) -> f64 {
    if handle == 0 {
        return f64::from(OTHER);
    }
    // SAFETY: caller guarantees live listener handle.
    let holder = unsafe { &*(handle as *const NetListener) };
    let err = holder.last_error.lock().unwrap_or_else(|p| p.into_inner());
    f64::from(err.0)
}

/// # Safety
/// `host` must be a live UTF-8 string of `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_connect_async(
    host: *const u8,
    length: usize,
    port: f64,
) -> *mut u8 {
    let port = match valid_port(port) {
        Ok(p) => p,
        Err(msg) => {
            return new_done_task(IoCleanup::StreamHandle, NetStream::err(OTHER, msg));
        }
    };
    // SAFETY: caller guarantees readable UTF-8 slice.
    let host = unsafe { text(host, length) }.to_owned();
    submit_blocking(IoCleanup::StreamHandle, move || {
        match TcpStream::connect((host.as_str(), port)) {
            Ok(stream) => match stream.set_nonblocking(true) {
                Ok(()) => NetStream::ok(stream),
                Err(error) => NetStream::err(error_kind(&error), error.to_string()),
            },
            Err(error) => NetStream::err(error_kind(&error), error.to_string()),
        }
    })
}

/// # Safety
/// `handle` must be 0 or a live stream handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_stream_ok(handle: usize) -> u8 {
    if handle == 0 {
        return 0;
    }
    // SAFETY: caller guarantees live stream handle.
    u8::from(unsafe { &*(handle as *const NetStream) }.stream.is_some())
}

fn finish_read_utf8(holder: &NetStream, buf: &[u8]) -> JoltString {
    match std::str::from_utf8(buf) {
        Ok(chunk) => {
            holder.set_ok();
            string::new(chunk.as_bytes())
        }
        Err(_) => {
            holder.set_error(OTHER, "received bytes are not valid UTF-8".to_owned());
            JoltString::null()
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live stream handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_read_async(handle: usize, max_bytes: f64) -> *mut u8 {
    if handle == 0 {
        return new_done_task(IoCleanup::StringOpt, JoltString::null());
    }
    // SAFETY: caller guarantees live stream handle.
    let holder = unsafe { clone_stream(handle) };
    let cap = clamp_read_cap(max_bytes);
    if cap == 0 {
        holder.set_ok();
        return new_done_task(IoCleanup::StringOpt, string::new(&[]));
    }
    let Some(stream) = holder.stream.as_ref() else {
        holder.set_error(OTHER, "stream is closed".to_owned());
        return new_done_task(IoCleanup::StringOpt, JoltString::null());
    };
    let mut buf = vec![0u8; cap];
    match (&*stream).read(&mut buf) {
        Ok(n) => {
            let text = finish_read_utf8(&holder, &buf[..n]);
            return new_done_task(IoCleanup::StringOpt, text);
        }
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
        Err(error) => {
            holder.set_error(error_kind(&error), error.to_string());
            return new_done_task(IoCleanup::StringOpt, JoltString::null());
        }
    }
    #[cfg(unix)]
    {
        let fd = stream.as_raw_fd();
        let deadline = holder.read_deadline();
        submit_fd_op(
            fd,
            POLLIN,
            deadline,
            IoCleanup::StringOpt,
            size_of::<JoltString>(),
            Box::new(move |out, timed_out| {
                let Some(stream) = holder.stream.as_ref() else {
                    holder.set_error(OTHER, "stream is closed".to_owned());
                    // SAFETY: `out` points to a writable `JoltString` result slot.
                    unsafe { out.cast::<JoltString>().write(JoltString::null()) };
                    return true;
                };
                match (&*stream).read(&mut buf) {
                    Ok(n) => {
                        let text = finish_read_utf8(&holder, &buf[..n]);
                        // SAFETY: `out` points to a writable `JoltString` result slot.
                        unsafe { out.cast::<JoltString>().write(text) };
                        true
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        if timed_out {
                            holder.set_error(TIMED_OUT, "read timed out".to_owned());
                            // SAFETY: `out` points to a writable `JoltString` result slot.
                            unsafe { out.cast::<JoltString>().write(JoltString::null()) };
                            true
                        } else {
                            false
                        }
                    }
                    Err(error) => {
                        holder.set_error(error_kind(&error), error.to_string());
                        // SAFETY: `out` points to a writable `JoltString` result slot.
                        unsafe { out.cast::<JoltString>().write(JoltString::null()) };
                        true
                    }
                }
            }),
        )
    }
}

fn write_slice_async(holder: Arc<NetStream>, data: &[u8]) -> *mut u8 {
    let Some(stream) = holder.stream.as_ref() else {
        holder.set_error(OTHER, "stream is closed".to_owned());
        return new_done_task(IoCleanup::None, -1.0f64);
    };
    if data.is_empty() {
        holder.set_ok();
        return new_done_task(IoCleanup::None, 0.0f64);
    }
    match (&*stream).write(data) {
        Ok(n) => {
            holder.set_ok();
            return new_done_task(IoCleanup::None, n as f64);
        }
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
        Err(error) => {
            holder.set_error(error_kind(&error), error.to_string());
            return new_done_task(IoCleanup::None, -1.0f64);
        }
    }
    #[cfg(unix)]
    {
        let fd = stream.as_raw_fd();
        let deadline = holder.write_deadline();
        let owned = data.to_vec();
        submit_fd_op(
            fd,
            POLLOUT,
            deadline,
            IoCleanup::None,
            size_of::<f64>(),
            Box::new(move |out, timed_out| {
                let Some(stream) = holder.stream.as_ref() else {
                    holder.set_error(OTHER, "stream is closed".to_owned());
                    // SAFETY: `out` points to a writable `f64` result slot.
                    unsafe { out.cast::<f64>().write(-1.0) };
                    return true;
                };
                match (&*stream).write(&owned) {
                    Ok(n) => {
                        holder.set_ok();
                        // SAFETY: `out` points to a writable `f64` result slot.
                        unsafe { out.cast::<f64>().write(n as f64) };
                        true
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        if timed_out {
                            holder.set_error(TIMED_OUT, "write timed out".to_owned());
                            // SAFETY: `out` points to a writable `f64` result slot.
                            unsafe { out.cast::<f64>().write(-1.0) };
                            true
                        } else {
                            false
                        }
                    }
                    Err(error) => {
                        holder.set_error(error_kind(&error), error.to_string());
                        // SAFETY: `out` points to a writable `f64` result slot.
                        unsafe { out.cast::<f64>().write(-1.0) };
                        true
                    }
                }
            }),
        )
    }
}

/// # Safety
/// `handle` must be 0 or a live stream handle, and `data..data+length` must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_write_async(
    handle: usize,
    data: *const u8,
    length: usize,
) -> *mut u8 {
    if handle == 0 {
        return new_done_task(IoCleanup::None, -1.0f64);
    }
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees readable slice.
        unsafe { slice::from_raw_parts(data, length) }
    };
    // SAFETY: caller guarantees live stream handle.
    let holder = unsafe { clone_stream(handle) };
    write_slice_async(holder, bytes)
}

/// # Safety
/// `handle` must be 0 or a live stream handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_read_bytes_async(handle: usize, max_bytes: f64) -> *mut u8 {
    if handle == 0 {
        return new_done_task(IoCleanup::Bytes, ptr::null_mut::<u8>());
    }
    // SAFETY: caller guarantees live stream handle.
    let holder = unsafe { clone_stream(handle) };
    let cap = clamp_read_cap(max_bytes);
    if cap == 0 {
        holder.set_ok();
        return new_done_task(IoCleanup::Bytes, ptr::null_mut::<u8>());
    }
    let Some(stream) = holder.stream.as_ref() else {
        holder.set_error(OTHER, "stream is closed".to_owned());
        return new_done_task(IoCleanup::Bytes, ptr::null_mut::<u8>());
    };
    let mut buf = vec![0u8; cap];
    match (&*stream).read(&mut buf) {
        Ok(n) => {
            holder.set_ok();
            return new_done_task(IoCleanup::Bytes, array::from_bytes(&buf[..n]));
        }
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
        Err(error) => {
            holder.set_error(error_kind(&error), error.to_string());
            return new_done_task(IoCleanup::Bytes, ptr::null_mut::<u8>());
        }
    }
    #[cfg(unix)]
    {
        let fd = stream.as_raw_fd();
        let deadline = holder.read_deadline();
        submit_fd_op(
            fd,
            POLLIN,
            deadline,
            IoCleanup::Bytes,
            size_of::<*mut u8>(),
            Box::new(move |out, timed_out| {
                let Some(stream) = holder.stream.as_ref() else {
                    holder.set_error(OTHER, "stream is closed".to_owned());
                    // SAFETY: `out` points to a writable `*mut u8` result slot.
                    unsafe { out.cast::<*mut u8>().write(ptr::null_mut()) };
                    return true;
                };
                match (&*stream).read(&mut buf) {
                    Ok(n) => {
                        holder.set_ok();
                        // SAFETY: `out` points to a writable `*mut u8` result slot.
                        unsafe { out.cast::<*mut u8>().write(array::from_bytes(&buf[..n])) };
                        true
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        if timed_out {
                            holder.set_error(TIMED_OUT, "read timed out".to_owned());
                            // SAFETY: `out` points to a writable `*mut u8` result slot.
                            unsafe { out.cast::<*mut u8>().write(ptr::null_mut()) };
                            true
                        } else {
                            false
                        }
                    }
                    Err(error) => {
                        holder.set_error(error_kind(&error), error.to_string());
                        // SAFETY: `out` points to a writable `*mut u8` result slot.
                        unsafe { out.cast::<*mut u8>().write(ptr::null_mut()) };
                        true
                    }
                }
            }),
        )
    }
}

/// # Safety
/// `handle` must be 0 or a live stream handle, and `bytes` null or a live `Bytes` block.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_write_bytes_async(handle: usize, bytes: *mut u8) -> *mut u8 {
    if handle == 0 {
        return new_done_task(IoCleanup::None, -1.0f64);
    }
    // SAFETY: caller promises live `Bytes` block and stream handle.
    let data = unsafe { array::as_bytes(bytes) };
    let holder = unsafe { clone_stream(handle) };
    write_slice_async(holder, data)
}

/// # Safety
/// `handle` must be 0 or a live stream handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_set_read_timeout(handle: usize, ms: f64) -> u8 {
    if handle == 0 {
        return 0;
    }
    let timeout = if ms.is_finite() && ms > 0.0 {
        Some(Duration::from_millis(ms as u64))
    } else {
        None
    };
    // SAFETY: caller guarantees live stream handle.
    let holder = unsafe { &*(handle as *const NetStream) };
    *holder
        .read_timeout
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = timeout;
    1
}

/// # Safety
/// `handle` must be 0 or a live stream handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_set_write_timeout(handle: usize, ms: f64) -> u8 {
    if handle == 0 {
        return 0;
    }
    let timeout = if ms.is_finite() && ms > 0.0 {
        Some(Duration::from_millis(ms as u64))
    } else {
        None
    };
    // SAFETY: caller guarantees live stream handle.
    let holder = unsafe { &*(handle as *const NetStream) };
    *holder
        .write_timeout
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = timeout;
    1
}

/// # Safety
/// `handle` must be 0 or a live stream handle, and `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_peer_addr(handle: usize, out: *mut JoltString) {
    let text = if handle == 0 {
        string::new(&[])
    } else {
        // SAFETY: caller guarantees live stream handle.
        let holder = unsafe { &*(handle as *const NetStream) };
        match holder.stream.as_ref().and_then(|s| s.peer_addr().ok()) {
            Some(addr) => string::new(addr.to_string().as_bytes()),
            None => string::new(&[]),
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
        let _ = unsafe { Arc::from_raw(handle as *const NetStream) };
        memory::freed();
    }
}

/// # Safety
/// `handle` must be 0 or a live stream handle, and `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_stream_error(handle: usize, out: *mut JoltString) {
    let message = if handle == 0 {
        string::new(b"stream is closed")
    } else {
        // SAFETY: caller guarantees live stream handle.
        let holder = unsafe { &*(handle as *const NetStream) };
        let err = holder.last_error.lock().unwrap_or_else(|p| p.into_inner());
        string::new(err.1.as_bytes())
    };
    // SAFETY: `out` is promised writable.
    unsafe { out.write(message) };
}

/// # Safety
/// `handle` must be 0 or a live stream handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_net_stream_error_kind(handle: usize) -> f64 {
    if handle == 0 {
        return f64::from(OTHER);
    }
    // SAFETY: caller guarantees live stream handle.
    let holder = unsafe { &*(handle as *const NetStream) };
    let err = holder.last_error.lock().unwrap_or_else(|p| p.into_inner());
    f64::from(err.0)
}
