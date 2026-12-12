//! Dynamic OpenSSL TLS client for `https://` requests in `std/http`.
//! Loads `libssl` on demand via `dlopen` so binaries that do not use TLS
//! carry no OpenSSL link dependency.
// projects #the-standard-library

use std::ffi::{CString, c_char, c_int, c_long, c_void};
use std::net::TcpStream;
#[cfg(unix)]
use std::os::fd::AsRawFd;
use std::ptr;
use std::sync::OnceLock;

use crate::memory;
use crate::string::{self, JoltString, text};
use crate::task::io::{IoCleanup, new_done_task, submit_blocking};

const RTLD_LAZY: c_int = 1;
const SSL_VERIFY_NONE: c_int = 0;
const SSL_VERIFY_PEER: c_int = 1;
const SSL_CTRL_SET_TLSEXT_HOSTNAME: c_int = 55;
const TLSEXT_NAMETYPE_HOST_NAME: c_long = 0;

#[cfg(unix)]
unsafe extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

type FnTlsClientMethod = unsafe extern "C" fn() -> *const c_void;
type FnSslCtxNew = unsafe extern "C" fn(*const c_void) -> *mut c_void;
type FnSslCtxFree = unsafe extern "C" fn(*mut c_void);
type FnSslCtxSetDefaultVerifyPaths = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnSslCtxSetVerify = unsafe extern "C" fn(*mut c_void, c_int, *const c_void);
type FnSslNew = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type FnSslFree = unsafe extern "C" fn(*mut c_void);
type FnSslSetFd = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type FnSslCtrl = unsafe extern "C" fn(*mut c_void, c_int, c_long, *mut c_void) -> c_long;
type FnSslSet1Host = unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int;
type FnSslConnect = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnSslRead = unsafe extern "C" fn(*mut c_void, *mut c_void, c_int) -> c_int;
type FnSslWrite = unsafe extern "C" fn(*mut c_void, *const c_void, c_int) -> c_int;
type FnSslShutdown = unsafe extern "C" fn(*mut c_void) -> c_int;

struct OpenSsl {
    tls_client_method: FnTlsClientMethod,
    ctx_new: FnSslCtxNew,
    ctx_free: FnSslCtxFree,
    ctx_set_default_verify_paths: FnSslCtxSetDefaultVerifyPaths,
    ctx_set_verify: FnSslCtxSetVerify,
    ssl_new: FnSslNew,
    ssl_free: FnSslFree,
    ssl_set_fd: FnSslSetFd,
    ssl_ctrl: FnSslCtrl,
    ssl_set1_host: Option<FnSslSet1Host>,
    ssl_connect: FnSslConnect,
    ssl_read: FnSslRead,
    ssl_write: FnSslWrite,
    ssl_shutdown: FnSslShutdown,
}

// SAFETY: loaded OpenSSL function pointers are immutable process-wide symbols.
unsafe impl Send for OpenSsl {}
// SAFETY: loaded OpenSSL function pointers are immutable process-wide symbols.
unsafe impl Sync for OpenSsl {}

#[cfg(unix)]
unsafe fn load_sym<T>(lib: *mut c_void, name: &[u8]) -> Option<T> {
    // SAFETY: `name` is NUL-terminated and `lib` is a live `dlopen` handle.
    let ptr = unsafe { dlsym(lib, name.as_ptr().cast::<c_char>()) };
    if ptr.is_null() {
        None
    } else {
        // SAFETY: caller matches `T` to OpenSSL's documented C signature.
        Some(unsafe { std::mem::transmute_copy(&ptr) })
    }
}

fn openssl() -> Result<&'static OpenSsl, &'static str> {
    static LIB: OnceLock<Result<OpenSsl, &'static str>> = OnceLock::new();
    LIB.get_or_init(|| {
        #[cfg(unix)]
        {
            const CANDIDATES: &[&[u8]] = &[
                b"libssl.so.3\0",
                b"libssl.so.1.1\0",
                b"libssl.so\0",
                b"libssl.dylib\0",
            ];
            let mut handle = ptr::null_mut();
            for candidate in CANDIDATES {
                // SAFETY: `candidate` is a NUL-terminated library name.
                handle = unsafe { dlopen(candidate.as_ptr().cast::<c_char>(), RTLD_LAZY) };
                if !handle.is_null() {
                    break;
                }
            }
            if handle.is_null() {
                return Err("TLS library (libssl) not found on this system");
            }
            // SAFETY: `handle` is a valid `dlopen` handle to OpenSSL `libssl`.
            unsafe {
                let Some(tls_client_method) = load_sym(handle, b"TLS_client_method\0") else {
                    return Err("OpenSSL symbol TLS_client_method not found");
                };
                let Some(ctx_new) = load_sym(handle, b"SSL_CTX_new\0") else {
                    return Err("OpenSSL symbol SSL_CTX_new not found");
                };
                let Some(ctx_free) = load_sym(handle, b"SSL_CTX_free\0") else {
                    return Err("OpenSSL symbol SSL_CTX_free not found");
                };
                let Some(ctx_set_default_verify_paths) =
                    load_sym(handle, b"SSL_CTX_set_default_verify_paths\0")
                else {
                    return Err("OpenSSL symbol SSL_CTX_set_default_verify_paths not found");
                };
                let Some(ctx_set_verify) = load_sym(handle, b"SSL_CTX_set_verify\0") else {
                    return Err("OpenSSL symbol SSL_CTX_set_verify not found");
                };
                let Some(ssl_new) = load_sym(handle, b"SSL_new\0") else {
                    return Err("OpenSSL symbol SSL_new not found");
                };
                let Some(ssl_free) = load_sym(handle, b"SSL_free\0") else {
                    return Err("OpenSSL symbol SSL_free not found");
                };
                let Some(ssl_set_fd) = load_sym(handle, b"SSL_set_fd\0") else {
                    return Err("OpenSSL symbol SSL_set_fd not found");
                };
                let Some(ssl_ctrl) = load_sym(handle, b"SSL_ctrl\0") else {
                    return Err("OpenSSL symbol SSL_ctrl not found");
                };
                let ssl_set1_host = load_sym(handle, b"SSL_set1_host\0");
                let Some(ssl_connect) = load_sym(handle, b"SSL_connect\0") else {
                    return Err("OpenSSL symbol SSL_connect not found");
                };
                let Some(ssl_read) = load_sym(handle, b"SSL_read\0") else {
                    return Err("OpenSSL symbol SSL_read not found");
                };
                let Some(ssl_write) = load_sym(handle, b"SSL_write\0") else {
                    return Err("OpenSSL symbol SSL_write not found");
                };
                let Some(ssl_shutdown) = load_sym(handle, b"SSL_shutdown\0") else {
                    return Err("OpenSSL symbol SSL_shutdown not found");
                };
                Ok(OpenSsl {
                    tls_client_method,
                    ctx_new,
                    ctx_free,
                    ctx_set_default_verify_paths,
                    ctx_set_verify,
                    ssl_new,
                    ssl_free,
                    ssl_set_fd,
                    ssl_ctrl,
                    ssl_set1_host,
                    ssl_connect,
                    ssl_read,
                    ssl_write,
                    ssl_shutdown,
                })
            }
        }
        #[cfg(not(unix))]
        {
            Err("TLS is not supported on this platform")
        }
    })
    .as_ref()
    .map_err(|&e| e)
}

struct TlsResult {
    ok: bool,
    payload: String,
}

impl TlsResult {
    fn ok(response: String) -> usize {
        memory::made();
        Box::into_raw(Box::new(Self {
            ok: true,
            payload: response,
        })) as usize
    }

    fn err(message: String) -> usize {
        memory::made();
        Box::into_raw(Box::new(Self {
            ok: false,
            payload: message,
        })) as usize
    }
}

fn run_https_exchange(
    host: &str,
    port: u16,
    request: &[u8],
    verify_cert: bool,
) -> Result<String, String> {
    let ssl_lib = openssl().map_err(str::to_owned)?;
    let host_cstr = CString::new(host).map_err(|_| "hostname contains NUL byte".to_owned())?;
    let stream = TcpStream::connect((host, port)).map_err(|e| e.to_string())?;

    // SAFETY: all OpenSSL calls operate on valid `ctx`/`ssl` handles freed before return.
    unsafe {
        let method = (ssl_lib.tls_client_method)();
        if method.is_null() {
            return Err("failed to initialize TLS client method".to_owned());
        }
        let ctx = (ssl_lib.ctx_new)(method);
        if ctx.is_null() {
            return Err("failed to create TLS context".to_owned());
        }
        if verify_cert {
            (ssl_lib.ctx_set_default_verify_paths)(ctx);
            (ssl_lib.ctx_set_verify)(ctx, SSL_VERIFY_PEER, ptr::null());
        } else {
            (ssl_lib.ctx_set_verify)(ctx, SSL_VERIFY_NONE, ptr::null());
        }

        let ssl = (ssl_lib.ssl_new)(ctx);
        if ssl.is_null() {
            (ssl_lib.ctx_free)(ctx);
            return Err("failed to create TLS session".to_owned());
        }

        let cleanup = |ssl: *mut c_void, ctx: *mut c_void| {
            (ssl_lib.ssl_shutdown)(ssl);
            (ssl_lib.ssl_free)(ssl);
            (ssl_lib.ctx_free)(ctx);
        };

        #[cfg(unix)]
        let fd = stream.as_raw_fd();
        if (ssl_lib.ssl_set_fd)(ssl, fd) != 1 {
            cleanup(ssl, ctx);
            return Err("failed to attach socket to TLS session".to_owned());
        }
        (ssl_lib.ssl_ctrl)(
            ssl,
            SSL_CTRL_SET_TLSEXT_HOSTNAME,
            TLSEXT_NAMETYPE_HOST_NAME,
            host_cstr.as_ptr().cast_mut().cast::<c_void>(),
        );
        if verify_cert && let Some(set_host) = ssl_lib.ssl_set1_host {
            set_host(ssl, host_cstr.as_ptr());
        }

        if (ssl_lib.ssl_connect)(ssl) != 1 {
            cleanup(ssl, ctx);
            return Err(format!("TLS handshake failed with {host}:{port}"));
        }

        let mut sent = 0;
        while sent < request.len() {
            let chunk = (request.len() - sent).min(c_int::MAX as usize) as c_int;
            let n = (ssl_lib.ssl_write)(ssl, request[sent..].as_ptr().cast::<c_void>(), chunk);
            if n <= 0 {
                cleanup(ssl, ctx);
                return Err("TLS write failed".to_owned());
            }
            sent += n as usize;
        }

        let mut response = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let n = (ssl_lib.ssl_read)(ssl, buf.as_mut_ptr().cast::<c_void>(), buf.len() as c_int);
            if n > 0 {
                response.extend_from_slice(&buf[..n as usize]);
            } else {
                break;
            }
        }

        cleanup(ssl, ctx);
        drop(stream);

        String::from_utf8(response)
            .map_err(|_| "HTTPS response bytes are not valid UTF-8".to_owned())
    }
}

/// Performs an async HTTPS request over TLS and resolves to a `TlsResult` handle.
///
/// # Safety
/// `host..host+host_len` and `req..req+req_len` must be readable UTF-8 slices.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_tls_exchange_async(
    host: *const u8,
    host_len: usize,
    port: f64,
    req: *const u8,
    req_len: usize,
    verify_cert: u8,
) -> *mut u8 {
    if !port.is_finite() || port.fract() != 0.0 || !(1.0..=65535.0).contains(&port) {
        return new_done_task(
            IoCleanup::TlsHandle,
            TlsResult::err("invalid TLS port".to_owned()),
        );
    }
    let port = port as u16;
    // SAFETY: caller guarantees readable UTF-8 slices.
    let host = unsafe { text(host, host_len) }.to_owned();
    let request = unsafe { text(req, req_len) }.as_bytes().to_vec();
    let verify = verify_cert != 0;
    submit_blocking(IoCleanup::TlsHandle, move || {
        match run_https_exchange(&host, port, &request, verify) {
            Ok(raw) => TlsResult::ok(raw),
            Err(msg) => TlsResult::err(msg),
        }
    })
}

/// # Safety
/// `handle` must be 0 or a live handle from `jolt_tls_exchange_async`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_tls_ok(handle: usize) -> u8 {
    if handle == 0 {
        return 0;
    }
    // SAFETY: caller guarantees live `TlsResult` handle.
    u8::from(unsafe { &*(handle as *const TlsResult) }.ok)
}

/// # Safety
/// `handle` must be 0 or a live handle from `jolt_tls_exchange_async`, and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_tls_payload(handle: usize, out: *mut JoltString) {
    let text = if handle == 0 {
        string::new(&[])
    } else {
        // SAFETY: caller guarantees live `TlsResult` handle.
        let res = unsafe { &*(handle as *const TlsResult) };
        string::new(res.payload.as_bytes())
    };
    // SAFETY: `out` is promised writable.
    unsafe { out.write(text) };
}

/// # Safety
/// `handle` must be 0 or a live handle from `jolt_tls_exchange_async`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_tls_close(handle: usize) {
    if handle != 0 {
        // SAFETY: caller transfers ownership of live `TlsResult` handle.
        let _ = unsafe { Box::from_raw(handle as *mut TlsResult) };
        memory::freed();
    }
}
