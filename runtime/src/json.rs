//! JSON parsing and serialization primitives used by `std/json` and
//! compiler-generated `parse<T>` / `stringify`.
// projects #the-standard-library

use std::fmt::Write as _;
use std::slice;

use crate::memory;
use crate::number;
use crate::string::{self, JoltString};

struct JsonWriter {
    buf: Vec<u8>,
}

struct JsonReader {
    input: Vec<u8>,
    pos: usize,
    error: Option<(String, usize)>,
}

impl JsonReader {
    fn skip_ws(&mut self) {
        while self.pos < self.input.len() {
            match self.input[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn fail(&mut self, message: impl Into<String>) {
        if self.error.is_none() {
            self.error = Some((message.into(), self.pos));
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.input.get(self.pos).copied()
    }

    fn read_jolt_string(&mut self) -> Option<JoltString> {
        self.skip_ws();
        if self.input.get(self.pos) != Some(&b'"') {
            self.fail("expected a JSON string");
            return None;
        }
        let start = self.pos + 1;
        let mut cursor = start;
        let bytes = &self.input;
        while cursor < bytes.len() {
            let b = bytes[cursor];
            if b == b'"' {
                if std::str::from_utf8(&bytes[start..cursor]).is_err() {
                    self.pos = cursor;
                    self.fail("invalid UTF-8 in JSON string");
                    return None;
                }
                self.pos = cursor + 1;
                return Some(string::new(&bytes[start..cursor]));
            }
            if b == b'\\' || b < 0x20 {
                return self.read_string_inner().map(|s| string::new(s.as_bytes()));
            }
            cursor += 1;
        }
        self.pos = bytes.len();
        self.fail("unterminated JSON string");
        None
    }

    /// Reads a JSON string returning a non-owning view into `self.input` when
    /// unescaped. Caller must not let the returned string outlive `self`.
    unsafe fn read_jolt_string_borrowed(&mut self) -> Option<JoltString> {
        self.skip_ws();
        if self.input.get(self.pos) != Some(&b'"') {
            self.fail("expected a JSON string");
            return None;
        }
        let start = self.pos + 1;
        let mut cursor = start;
        let bytes = &self.input;
        while cursor < bytes.len() {
            let b = bytes[cursor];
            if b == b'"' {
                if std::str::from_utf8(&bytes[start..cursor]).is_err() {
                    self.pos = cursor;
                    self.fail("invalid UTF-8 in JSON string");
                    return None;
                }
                self.pos = cursor + 1;
                // SAFETY: caller guarantees the returned key is only inspected before
                // `self` is freed or mutated.
                return Some(unsafe { string::borrowed_static(&bytes[start..cursor]) });
            }
            if b == b'\\' || b < 0x20 {
                return self.read_string_inner().map(|s| string::new(s.as_bytes()));
            }
            cursor += 1;
        }
        self.pos = bytes.len();
        self.fail("unterminated JSON string");
        None
    }

    fn read_string_inner(&mut self) -> Option<String> {
        self.skip_ws();
        if self.input.get(self.pos) != Some(&b'"') {
            self.fail("expected a JSON string");
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.input.len() {
            let b = self.input[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Some(out),
                b'\\' => {
                    let Some(&esc) = self.input.get(self.pos) else {
                        self.fail("unterminated escape sequence in JSON string");
                        return None;
                    };
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.read_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.input.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    self.fail("unpaired UTF-16 high surrogate in JSON string");
                                    return None;
                                }
                                self.pos += 2;
                                let low = self.read_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    self.fail("invalid UTF-16 low surrogate in JSON string");
                                    return None;
                                }
                                let combined = 0x10000
                                    + (((u32::from(code) - 0xD800) << 10)
                                        | (u32::from(low) - 0xDC00));
                                let Some(ch) = char::from_u32(combined) else {
                                    self.fail("invalid Unicode scalar value in JSON string");
                                    return None;
                                };
                                out.push(ch);
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                self.fail("unexpected UTF-16 low surrogate in JSON string");
                                return None;
                            } else if let Some(ch) = char::from_u32(u32::from(code)) {
                                out.push(ch);
                            } else {
                                self.fail("invalid Unicode escape in JSON string");
                                return None;
                            }
                        }
                        _ => {
                            self.fail("invalid escape sequence in JSON string");
                            return None;
                        }
                    }
                }
                0x00..=0x1F => {
                    self.fail("unescaped control character in JSON string");
                    return None;
                }
                _ => {
                    let start = self.pos - 1;
                    while self.pos < self.input.len()
                        && self.input[self.pos] >= 0x20
                        && self.input[self.pos] != b'"'
                        && self.input[self.pos] != b'\\'
                    {
                        self.pos += 1;
                    }
                    match std::str::from_utf8(&self.input[start..self.pos]) {
                        Ok(chunk) => out.push_str(chunk),
                        Err(_) => {
                            self.fail("invalid UTF-8 in JSON string");
                            return None;
                        }
                    }
                }
            }
        }
        self.fail("unterminated JSON string");
        None
    }

    fn read_hex4(&mut self) -> Option<u16> {
        if self.pos + 4 > self.input.len() {
            self.fail("incomplete \\uXXXX escape in JSON string");
            return None;
        }
        let slice = &self.input[self.pos..self.pos + 4];
        self.pos += 4;
        let Ok(hex) = std::str::from_utf8(slice) else {
            self.fail("invalid hex escape in JSON string");
            return None;
        };
        match u16::from_str_radix(hex, 16) {
            Ok(v) => Some(v),
            Err(_) => {
                self.fail("invalid hex escape in JSON string");
                None
            }
        }
    }

    fn scan_number(&mut self) -> Option<(usize, usize)> {
        self.skip_ws();
        let start = self.pos;
        if self.input.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        match self.input.get(self.pos) {
            Some(&b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.input.get(self.pos), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => {
                self.fail("expected a JSON number");
                return None;
            }
        }
        if self.input.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            if !matches!(self.input.get(self.pos), Some(b'0'..=b'9')) {
                self.fail("expected digit after decimal point in JSON number");
                return None;
            }
            while matches!(self.input.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.input.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.input.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.input.get(self.pos), Some(b'0'..=b'9')) {
                self.fail("expected exponent digits in JSON number");
                return None;
            }
            while matches!(self.input.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        Some((start, self.pos))
    }

    fn skip_value(&mut self, depth: u32) -> bool {
        if depth > 256 {
            self.fail("JSON nesting depth limit exceeded");
            return false;
        }
        let Some(ch) = self.peek() else {
            self.fail("unexpected end of JSON input");
            return false;
        };
        match ch {
            b'n' => {
                if self.input.get(self.pos..self.pos + 4) == Some(b"null") {
                    self.pos += 4;
                    true
                } else {
                    self.fail("expected `null`");
                    false
                }
            }
            b't' => {
                if self.input.get(self.pos..self.pos + 4) == Some(b"true") {
                    self.pos += 4;
                    true
                } else {
                    self.fail("expected `true`");
                    false
                }
            }
            b'f' => {
                if self.input.get(self.pos..self.pos + 5) == Some(b"false") {
                    self.pos += 5;
                    true
                } else {
                    self.fail("expected `false`");
                    false
                }
            }
            b'"' => self.read_string_inner().is_some(),
            b'-' | b'0'..=b'9' => self.scan_number().is_some(),
            b'[' => {
                self.pos += 1;
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return true;
                }
                loop {
                    if !self.skip_value(depth + 1) {
                        return false;
                    }
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            return true;
                        }
                        _ => {
                            self.fail("expected `,` or `]` in JSON array");
                            return false;
                        }
                    }
                }
            }
            b'{' => {
                self.pos += 1;
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return true;
                }
                loop {
                    if self.read_string_inner().is_none() {
                        return false;
                    }
                    if self.peek() != Some(b':') {
                        self.fail("expected `:` after JSON object key");
                        return false;
                    }
                    self.pos += 1;
                    if !self.skip_value(depth + 1) {
                        return false;
                    }
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b'}') => {
                            self.pos += 1;
                            return true;
                        }
                        _ => {
                            self.fail("expected `,` or `}` in JSON object");
                            return false;
                        }
                    }
                }
            }
            _ => {
                self.fail("unexpected character in JSON");
                false
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_json_writer_new() -> *mut u8 {
    memory::made();
    Box::into_raw(Box::new(JsonWriter {
        buf: Vec::with_capacity(256),
    }))
    .cast()
}

/// # Safety
/// `writer` must be a live pointer from `jolt_json_writer_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_write_null(writer: *mut u8) {
    // SAFETY: caller guarantees live writer pointer.
    let writer = unsafe { &mut *writer.cast::<JsonWriter>() };
    writer.buf.extend_from_slice(b"null");
}

/// # Safety
/// `writer` must be a live pointer from `jolt_json_writer_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_write_bool(writer: *mut u8, value: u8) {
    // SAFETY: caller guarantees live writer pointer.
    let writer = unsafe { &mut *writer.cast::<JsonWriter>() };
    if value != 0 {
        writer.buf.extend_from_slice(b"true");
    } else {
        writer.buf.extend_from_slice(b"false");
    }
}

/// # Safety
/// `writer` must be a live pointer from `jolt_json_writer_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_write_number(writer: *mut u8, value: f64) {
    // SAFETY: caller guarantees live writer pointer.
    let writer = unsafe { &mut *writer.cast::<JsonWriter>() };
    if value.is_finite() {
        number::push_f64(&mut writer.buf, value);
    } else {
        writer.buf.extend_from_slice(b"null");
    }
}

/// # Safety
/// `writer` must be a live pointer from `jolt_json_writer_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_write_i64(writer: *mut u8, value: i64) {
    // SAFETY: caller guarantees live writer pointer.
    let writer = unsafe { &mut *writer.cast::<JsonWriter>() };
    number::push_i64(&mut writer.buf, value);
}

/// # Safety
/// `writer` must be a live pointer from `jolt_json_writer_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_write_u64(writer: *mut u8, value: u64) {
    // SAFETY: caller guarantees live writer pointer.
    let writer = unsafe { &mut *writer.cast::<JsonWriter>() };
    number::push_u64(&mut writer.buf, value);
}

/// # Safety
/// `writer` must be live and `start..start+length` must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_write_raw(writer: *mut u8, start: *const u8, length: usize) {
    // SAFETY: caller guarantees live writer and readable slice.
    let writer = unsafe { &mut *writer.cast::<JsonWriter>() };
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: non-empty slice promised readable by caller.
        unsafe { slice::from_raw_parts(start, length) }
    };
    writer.buf.extend_from_slice(bytes);
}

/// # Safety
/// `writer` must be live and `start..start+length` must be readable UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_write_string(writer: *mut u8, start: *const u8, length: usize) {
    // SAFETY: caller guarantees live writer and readable slice.
    let writer = unsafe { &mut *writer.cast::<JsonWriter>() };
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: non-empty slice promised readable by caller.
        unsafe { slice::from_raw_parts(start, length) }
    };
    writer.buf.reserve(bytes.len() + 2);
    writer.buf.push(b'"');
    let mut chunk_start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if b >= 0x20 && b != b'"' && b != b'\\' {
            continue;
        }
        if chunk_start < i {
            writer.buf.extend_from_slice(&bytes[chunk_start..i]);
        }
        match b {
            b'"' => writer.buf.extend_from_slice(b"\\\""),
            b'\\' => writer.buf.extend_from_slice(b"\\\\"),
            0x08 => writer.buf.extend_from_slice(b"\\b"),
            0x0C => writer.buf.extend_from_slice(b"\\f"),
            b'\n' => writer.buf.extend_from_slice(b"\\n"),
            b'\r' => writer.buf.extend_from_slice(b"\\r"),
            b'\t' => writer.buf.extend_from_slice(b"\\t"),
            _ => {
                let mut esc = String::new();
                let _ = write!(&mut esc, "\\u{b:04x}");
                writer.buf.extend_from_slice(esc.as_bytes());
            }
        }
        chunk_start = i + 1;
    }
    if chunk_start < bytes.len() {
        writer.buf.extend_from_slice(&bytes[chunk_start..]);
    }
    writer.buf.push(b'"');
}

/// # Safety
/// `writer` must be live and `out` must be writable. Consumes `writer`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_writer_finish(writer: *mut u8, out: *mut JoltString) {
    // SAFETY: caller transfers ownership of live writer and writable out.
    let writer = unsafe { Box::from_raw(writer.cast::<JsonWriter>()) };
    memory::freed();
    let result = string::new(&writer.buf);
    // SAFETY: `out` is promised writable.
    unsafe { out.write(result) };
}

/// # Safety
/// `start..start+length` must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_reader_new(start: *const u8, length: usize) -> *mut u8 {
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: caller promises readable slice.
        unsafe { slice::from_raw_parts(start, length) }
    };
    memory::made();
    Box::into_raw(Box::new(JsonReader {
        input: bytes.to_vec(),
        pos: 0,
        error: None,
    }))
    .cast()
}

/// # Safety
/// `reader` must be a live pointer from `jolt_json_reader_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_reader_free(reader: *mut u8) {
    if !reader.is_null() {
        // SAFETY: caller transfers ownership of live reader.
        let _ = unsafe { Box::from_raw(reader.cast::<JsonReader>()) };
        memory::freed();
    }
}

/// # Safety
/// `reader` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_reader_eof(reader: *mut u8) -> u8 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    reader.skip_ws();
    if reader.pos == reader.input.len() && reader.error.is_none() {
        1
    } else {
        reader.fail("unexpected trailing characters in JSON");
        0
    }
}

/// # Safety
/// `reader` must be live and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_reader_error(reader: *mut u8, out: *mut JoltString) {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &*reader.cast::<JsonReader>() };
    let msg = reader
        .error
        .as_ref()
        .map_or("invalid JSON", |(m, _)| m.as_str());
    let text = string::new(msg.as_bytes());
    // SAFETY: caller promises `out` is writable.
    unsafe { out.write(text) };
}

/// # Safety
/// `reader` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_reader_error_offset(reader: *mut u8) -> f64 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &*reader.cast::<JsonReader>() };
    reader.error.as_ref().map_or(reader.pos, |(_, p)| *p) as f64
}

/// # Safety
/// `reader` must be live and `start..start+length` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_set_error(reader: *mut u8, start: *const u8, length: usize) {
    // SAFETY: caller guarantees live reader and readable slice.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: non-empty slice promised readable.
        unsafe { slice::from_raw_parts(start, length) }
    };
    let text = String::from_utf8_lossy(bytes).into_owned();
    reader.fail(text);
}

/// Returns kind: 0=null, 1=bool, 2=number, 3=string, 4=array, 5=object, -1=error.
///
/// # Safety
/// `reader` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_peek_kind(reader: *mut u8) -> f64 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    let kind: i32 = match reader.peek() {
        Some(b'n') => 0,
        Some(b't' | b'f') => 1,
        Some(b'-' | b'0'..=b'9') => 2,
        Some(b'"') => 3,
        Some(b'[') => 4,
        Some(b'{') => 5,
        None => {
            reader.fail("unexpected end of JSON input");
            -1
        }
        Some(_) => {
            reader.fail("unexpected character in JSON");
            -1
        }
    };
    f64::from(kind)
}

/// # Safety
/// `reader` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_read_null(reader: *mut u8) -> u8 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    reader.skip_ws();
    if reader.input.get(reader.pos..reader.pos + 4) == Some(b"null") {
        reader.pos += 4;
        1
    } else {
        reader.fail("expected `null`");
        0
    }
}

/// # Safety
/// `reader` must be live and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_read_bool(reader: *mut u8, out: *mut u8) -> u8 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    reader.skip_ws();
    if reader.input.get(reader.pos..reader.pos + 4) == Some(b"true") {
        reader.pos += 4;
        // SAFETY: `out` is writable.
        unsafe { out.write(1) };
        1
    } else if reader.input.get(reader.pos..reader.pos + 5) == Some(b"false") {
        reader.pos += 5;
        // SAFETY: `out` is writable.
        unsafe { out.write(0) };
        1
    } else {
        reader.fail("expected a JSON boolean");
        0
    }
}

/// # Safety
/// `reader` must be live. Returns 0/1 for boolean, -1 on error (for Jolt helper calls).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_read_bool_val(reader: *mut u8) -> f64 {
    let mut b: u8 = 0;
    // SAFETY: `reader` is live and `b` is writable.
    if unsafe { jolt_json_read_bool(reader, &raw mut b) } != 0 {
        f64::from(b)
    } else {
        -1.0
    }
}

/// # Safety
/// `reader` must be live and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_read_number(reader: *mut u8, out: *mut f64) -> u8 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    let Some((start, end)) = reader.scan_number() else {
        return 0;
    };
    let Ok(text) = std::str::from_utf8(&reader.input[start..end]) else {
        reader.fail("invalid JSON number");
        return 0;
    };
    match text.parse::<f64>() {
        Ok(value) if value.is_finite() => {
            // SAFETY: `out` is writable.
            unsafe { out.write(value) };
            1
        }
        _ => {
            reader.fail("JSON number out of range");
            0
        }
    }
}

/// # Safety
/// `reader` must be live. Returns NaN on error (for Jolt helper calls).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_read_number_val(reader: *mut u8) -> f64 {
    let mut v: f64 = 0.0;
    // SAFETY: `reader` is live and `v` is writable.
    if unsafe { jolt_json_read_number(reader, &raw mut v) } != 0 {
        v
    } else {
        f64::NAN
    }
}

/// # Safety
/// `reader` must be live and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_read_i64(reader: *mut u8, out: *mut i64) -> u8 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    let Some((start, end)) = reader.scan_number() else {
        return 0;
    };
    let Ok(text) = std::str::from_utf8(&reader.input[start..end]) else {
        reader.fail("invalid JSON integer");
        return 0;
    };
    if let Ok(value) = text.parse::<i64>() {
        // SAFETY: `out` is writable.
        unsafe { out.write(value) };
        return 1;
    }
    reader.fail("expected a whole number fitting the integer type");
    0
}

/// # Safety
/// `reader` must be live and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_read_u64(reader: *mut u8, out: *mut u64) -> u8 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    let Some((start, end)) = reader.scan_number() else {
        return 0;
    };
    let Ok(text) = std::str::from_utf8(&reader.input[start..end]) else {
        reader.fail("invalid JSON unsigned integer");
        return 0;
    };
    if let Ok(value) = text.parse::<u64>() {
        // SAFETY: `out` is writable.
        unsafe { out.write(value) };
        return 1;
    }
    reader.fail("expected a non-negative integer");
    0
}

/// # Safety
/// `reader` must be live and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_read_string(reader: *mut u8, out: *mut JoltString) -> u8 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    let Some(made) = reader.read_jolt_string() else {
        return 0;
    };
    // SAFETY: `out` is writable.
    unsafe { out.write(made) };
    1
}

/// # Safety
/// `reader` must be live and `out` writable (`string?` layout: null on error).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_read_string_opt(reader: *mut u8, out: *mut JoltString) {
    // SAFETY: caller guarantees live reader and writable `out`.
    if unsafe { jolt_json_read_string(reader, out) } == 0 {
        unsafe { out.write(JoltString::null()) };
    }
}

/// # Safety
/// `reader` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_begin_array(reader: *mut u8) -> u8 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    if reader.peek() == Some(b'[') {
        reader.pos += 1;
        1
    } else {
        reader.fail("expected `[` to start JSON array");
        0
    }
}

/// Returns 1 if another element follows, 0 if `]` closed the array, -1 on error.
/// `first` is 1 before the first element and 0 after an element has been read.
///
/// # Safety
/// `reader` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_next_element(reader: *mut u8, first: u8) -> f64 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    match reader.peek() {
        Some(b']') => {
            reader.pos += 1;
            0.0
        }
        Some(b',') if first == 0 => {
            reader.pos += 1;
            if reader.peek() == Some(b']') {
                reader.fail("trailing comma in JSON array");
                return -1.0;
            }
            1.0
        }
        Some(_) if first != 0 => 1.0,
        _ => {
            reader.fail("expected `,` or `]` in JSON array");
            -1.0
        }
    }
}

/// # Safety
/// `reader` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_begin_object(reader: *mut u8) -> u8 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    if reader.peek() == Some(b'{') {
        reader.pos += 1;
        1
    } else {
        reader.fail("expected `{` to start JSON object");
        0
    }
}

unsafe fn next_key_inner(
    reader: *mut u8,
    first: u8,
    key_out: *mut JoltString,
    borrow: bool,
) -> f64 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    match reader.peek() {
        Some(b'}') => {
            reader.pos += 1;
            return 0.0;
        }
        Some(b',') if first == 0 => {
            reader.pos += 1;
            if reader.peek() == Some(b'}') {
                reader.fail("trailing comma in JSON object");
                return -1.0;
            }
        }
        Some(b'"') if first != 0 => {}
        _ => {
            reader.fail("expected a JSON object key or `}`");
            return -1.0;
        }
    }
    let made = if borrow {
        // SAFETY: `jolt_json_next_key` callers compare and immediately release the key.
        unsafe { reader.read_jolt_string_borrowed() }
    } else {
        reader.read_jolt_string()
    };
    let Some(made) = made else {
        return -1.0;
    };
    if reader.peek() != Some(b':') {
        made.release();
        reader.fail("expected `:` after JSON object key");
        return -1.0;
    }
    reader.pos += 1;
    // SAFETY: `key_out` is writable.
    unsafe { key_out.write(made) };
    1.0
}

/// Returns 1 if a key was read into `key_out` (and `:` consumed), 0 if `}`
/// closed the object, -1 on error.
///
/// # Safety
/// `reader` must be live, `key_out` writable, and the caller must not keep the
/// key string alive past `reader`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_next_key(
    reader: *mut u8,
    first: u8,
    key_out: *mut JoltString,
) -> f64 {
    // SAFETY: caller meets `next_key_inner` preconditions.
    unsafe { next_key_inner(reader, first, key_out, true) }
}

/// Variant for Jolt code: returns an owned `string?` (`null` on end or error;
/// check `has_error` to distinguish).
///
/// # Safety
/// `reader` must be live and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_next_key_opt(reader: *mut u8, first: u8, out: *mut JoltString) {
    // SAFETY: caller guarantees live reader and writable `out`.
    let status = unsafe { next_key_inner(reader, first, out, false) };
    if status <= 0.0 {
        unsafe { out.write(JoltString::null()) };
    }
}

/// # Safety
/// `reader` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_has_error(reader: *mut u8) -> u8 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &*reader.cast::<JsonReader>() };
    u8::from(reader.error.is_some())
}

/// # Safety
/// `reader` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_json_skip_value(reader: *mut u8) -> u8 {
    // SAFETY: caller guarantees live reader.
    let reader = unsafe { &mut *reader.cast::<JsonReader>() };
    u8::from(reader.skip_value(0))
}
