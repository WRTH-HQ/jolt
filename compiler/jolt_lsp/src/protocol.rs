//! LSP stdio framing (`Content-Length`), UTF-8/UTF-16 position conversion, and
//! `file://` URI helpers.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use jolt_syntax::source::Span;

use crate::json::{self, Json};

pub(crate) fn read_message(reader: &mut impl BufRead) -> io::Result<Option<Json>> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':')
            && name.eq_ignore_ascii_case("Content-Length")
        {
            content_length = value.trim().parse::<usize>().ok();
        }
    }
    let Some(length) = content_length else {
        return Ok(None);
    };
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let text =
        String::from_utf8(body).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    Ok(json::parse(&text))
}

pub(crate) fn write_message(writer: &mut impl Write, message: &Json) -> io::Result<()> {
    let body = message.stringify();
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    writer.flush()
}

/// Converts a UTF-8 byte offset in `text` to an LSP 0-based `(line, utf16_col)`.
pub(crate) fn offset_to_position(text: &str, offset: u32) -> (u32, u32) {
    let target = (offset as usize).min(text.len());
    let mut line: u32 = 0;
    let mut line_start: usize = 0;
    for (idx, ch) in text.char_indices() {
        if idx >= target {
            break;
        }
        if ch == '\n' {
            line += 1;
            line_start = idx + 1;
        }
    }
    let col: u32 = text[line_start..target]
        .chars()
        .map(|c| c.len_utf16() as u32)
        .sum();
    (line, col)
}

/// Converts an LSP 0-based `(line, utf16_col)` to a UTF-8 byte offset in `text`.
pub(crate) fn position_to_offset(text: &str, target_line: u32, target_col: u32) -> u32 {
    let mut line: u32 = 0;
    let mut idx: usize = 0;
    for segment in text.split_inclusive('\n') {
        if line == target_line {
            let mut col: u32 = 0;
            for (rel, ch) in segment.char_indices() {
                if ch == '\n' || ch == '\r' || col >= target_col {
                    return (idx + rel) as u32;
                }
                col += ch.len_utf16() as u32;
            }
            return (idx + segment.trim_end_matches(['\r', '\n']).len()) as u32;
        }
        idx += segment.len();
        line += 1;
    }
    text.len() as u32
}

pub(crate) fn span_to_range(text: &str, span: Span) -> Json {
    let (start_line, start_char) = offset_to_position(text, span.start);
    let end = span.end.max(span.start);
    let (end_line, end_char) = offset_to_position(text, end);
    Json::obj(vec![
        (
            "start",
            Json::obj(vec![
                ("line", Json::Number(f64::from(start_line))),
                ("character", Json::Number(f64::from(start_char))),
            ]),
        ),
        (
            "end",
            Json::obj(vec![
                ("line", Json::Number(f64::from(end_line))),
                ("character", Json::Number(f64::from(end_char))),
            ]),
        ),
    ])
}

pub(crate) fn uri_to_path(uri: &str) -> PathBuf {
    let stripped = uri.strip_prefix("file://").unwrap_or(uri);
    let decoded = percent_decode(stripped);
    PathBuf::from(decoded)
}

pub(crate) fn path_to_uri(path: &Path) -> String {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let text = abs.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                out.push(byte as char)
            }
            other => {
                use std::fmt::Write as _;
                let _ = write!(&mut out, "%{other:02X}");
            }
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
