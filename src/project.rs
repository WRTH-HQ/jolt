//! Reading project configuration from `jolt.json`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Which runtime a program is built with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RuntimeMode {
    #[default]
    Default,
    None,
}

/// Settings read from a project's `jolt.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub entry: Option<PathBuf>,
    pub runtime: RuntimeMode,
}

/// Searches from `start` up through parent directories for `jolt.json` and
/// parses it if found.
pub fn find(start: &Path) -> Result<Option<(PathBuf, Config)>, String> {
    let absolute = if start.is_absolute() {
        start.to_path_buf()
    } else {
        env::current_dir()
            .map_err(|error| format!("cannot read current directory: {error}"))?
            .join(start)
    };
    let mut dir = if absolute.is_dir() {
        absolute.as_path()
    } else {
        match absolute.parent() {
            Some(parent) => parent,
            None => return Ok(None),
        }
    };
    loop {
        let candidate = dir.join("jolt.json");
        if candidate.is_file() {
            let text = fs::read_to_string(&candidate)
                .map_err(|error| format!("cannot read `{}`: {error}", candidate.display()))?;
            let config = parse(&text, dir)
                .map_err(|reason| format!("invalid `{}`: {reason}", candidate.display()))?;
            return Ok(Some((candidate, config)));
        }
        let Some(parent) = dir.parent() else {
            return Ok(None);
        };
        dir = parent;
    }
}

/// Parses `jolt.json` text with relative paths resolved against `root`.
pub fn parse(text: &str, root: &Path) -> Result<Config, String> {
    let mut parser = JsonParser::new(text);
    let value = parser.value()?;
    parser.skip_whitespace();
    if !parser.is_eof() {
        return Err("unexpected trailing characters".to_owned());
    }
    let JsonValue::Object(entries) = value else {
        return Err("top level must be a JSON object".to_owned());
    };
    let mut config = Config::default();
    for (key, value) in entries {
        match key.as_str() {
            "entry" => match value {
                JsonValue::String(entry) => config.entry = Some(root.join(entry)),
                _ => return Err("`entry` must be a string".to_owned()),
            },
            "runtime" => match value {
                JsonValue::String(mode) if mode == "default" => {
                    config.runtime = RuntimeMode::Default;
                }
                JsonValue::String(mode) if mode == "none" => {
                    config.runtime = RuntimeMode::None;
                }
                _ => return Err("`runtime` must be `\"default\"` or `\"none\"`".to_owned()),
            },
            _ => {}
        }
    }
    Ok(config)
}

enum JsonValue {
    Null,
    Bool,
    Number,
    String(String),
    Array,
    Object(Vec<(String, JsonValue)>),
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), String> {
        self.skip_whitespace();
        match self.peek() {
            Some(found) if found == byte => {
                self.pos += 1;
                Ok(())
            }
            _ => Err(format!("expected `{}`", byte as char)),
        }
    }

    fn value(&mut self) -> Result<JsonValue, String> {
        self.skip_whitespace();
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string().map(JsonValue::String),
            Some(b't') => self.keyword(b"true").map(|()| JsonValue::Bool),
            Some(b'f') => self.keyword(b"false").map(|()| JsonValue::Bool),
            Some(b'n') => self.keyword(b"null").map(|()| JsonValue::Null),
            Some(b'-' | b'0'..=b'9') => self.number().map(|()| JsonValue::Number),
            Some(other) => Err(format!("unexpected character `{}`", other as char)),
            None => Err("unexpected end of input".to_owned()),
        }
    }

    fn object(&mut self) -> Result<JsonValue, String> {
        self.expect(b'{')?;
        let mut entries = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_whitespace();
            let key = self.string()?;
            self.expect(b':')?;
            let value = self.value()?;
            entries.push((key, value));
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                _ => return Err("expected `,` or `}` in object".to_owned()),
            }
        }
    }

    fn array(&mut self) -> Result<JsonValue, String> {
        self.expect(b'[')?;
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array);
        }
        loop {
            self.value()?;
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array);
                }
                _ => return Err("expected `,` or `]` in array".to_owned()),
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let Some(&escaped) = self.bytes.get(self.pos) else {
                        return Err("unterminated escape in string".to_owned());
                    };
                    self.pos += 1;
                    match escaped {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\x08'),
                        b'f' => out.push('\x0c'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = self
                                .bytes
                                .get(self.pos..self.pos + 4)
                                .ok_or_else(|| "short `\\u` escape in string".to_owned())?;
                            let text = std::str::from_utf8(hex)
                                .map_err(|_| "invalid `\\u` escape".to_owned())?;
                            let code = u32::from_str_radix(text, 16)
                                .map_err(|_| "invalid hex in `\\u` escape".to_owned())?;
                            let ch = char::from_u32(code)
                                .ok_or_else(|| "invalid unicode scalar in string".to_owned())?;
                            out.push(ch);
                            self.pos += 4;
                        }
                        _ => return Err(format!("unknown escape `\\{}`", escaped as char)),
                    }
                }
                _ if b < 0x20 => return Err("control character in string".to_owned()),
                _ => {
                    // Decode UTF-8 starting at this byte.
                    let start = self.pos - 1;
                    let rest = std::str::from_utf8(&self.bytes[start..])
                        .map_err(|_| "invalid UTF-8 in string".to_owned())?;
                    let ch = rest.chars().next().expect("non-empty UTF-8 slice");
                    out.push(ch);
                    self.pos = start + ch.len_utf8();
                }
            }
        }
        Err("unterminated string".to_owned())
    }

    fn keyword(&mut self, word: &[u8]) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(word) {
            self.pos += word.len();
            Ok(())
        } else {
            Err("unexpected token".to_owned())
        }
    }

    fn number(&mut self) -> Result<(), String> {
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err("invalid number".to_owned()),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err("invalid fraction in number".to_owned());
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err("invalid exponent in number".to_owned());
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Config, RuntimeMode, parse};

    #[test]
    fn parses_entry_and_runtime_none() {
        let config = parse(
            r#"{
                "name": "kernel",
                "version": "0.1.0",
                "edition": 1,
                "entry": "src/main.jolt",
                "runtime": "none",
                "unsafe": true,
                "dependencies": { "boot": { "allow": ["unsafe"] } }
            }"#,
            Path::new("/proj"),
        )
        .expect("valid config");
        assert_eq!(
            config,
            Config {
                entry: Some(Path::new("/proj/src/main.jolt").to_path_buf()),
                runtime: RuntimeMode::None,
            }
        );
    }

    #[test]
    fn rejects_unknown_runtime() {
        let error = parse(r#"{ "runtime": "custom" }"#, Path::new("/proj")).unwrap_err();
        assert!(error.contains("runtime"));
    }
}
