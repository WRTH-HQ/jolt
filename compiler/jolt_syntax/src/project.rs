//! Reading project configuration, dependencies, and capability permissions from `jolt.json`.
// projects #what-a-dependency-is-allowed-to-do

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

/// A capability a dependency package may be granted in `jolt.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    Fs,
    Net,
    Os,
    Io,
    Unsafe,
}

impl Permission {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "fs" => Some(Self::Fs),
            "net" => Some(Self::Net),
            "os" => Some(Self::Os),
            "io" => Some(Self::Io),
            "unsafe" => Some(Self::Unsafe),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Fs => "fs",
            Self::Net => "net",
            Self::Os => "os",
            Self::Io => "io",
            Self::Unsafe => "unsafe",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Fs => "the filesystem",
            Self::Net => "the network",
            Self::Os => "the operating system",
            Self::Io => "standard I/O",
            Self::Unsafe => "unsafe memory operations",
        }
    }
}

/// Where a dependency's source files come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepSource {
    Path(PathBuf),
    Git { url: String, rev: Option<String> },
}

/// One entry in `jolt.json`'s `"dependencies"` object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub name: String,
    pub version: Option<String>,
    pub source: Option<DepSource>,
    pub allow: Vec<Permission>,
}

impl Dependency {
    /// Directory containing this dependency's source tree, resolved relative to `project_root`.
    pub fn package_dir(&self, project_root: &Path) -> PathBuf {
        match &self.source {
            Some(DepSource::Path(path)) => {
                if path.is_absolute() {
                    path.clone()
                } else {
                    project_root.join(path)
                }
            }
            Some(DepSource::Git { .. }) | None => {
                project_root.join(".jolt").join("packages").join(&self.name)
            }
        }
    }
}

/// Settings read from a project's `jolt.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub name: Option<String>,
    pub version: Option<String>,
    pub entry: Option<PathBuf>,
    pub runtime: RuntimeMode,
    pub allow_unsafe: bool,
    pub link: Vec<String>,
    pub dependencies: Vec<Dependency>,
}

/// Whether a permission list grants `required` (`Permission::Unsafe` grants all).
pub fn grants(allow: &[Permission], required: Permission) -> bool {
    allow.contains(&Permission::Unsafe) || allow.contains(&required)
}

/// Intersects two permission sets, respecting that `Unsafe` grants every permission.
pub fn intersect_permissions(parent: &[Permission], child: &[Permission]) -> Vec<Permission> {
    const ALL: &[Permission] = &[
        Permission::Fs,
        Permission::Net,
        Permission::Os,
        Permission::Io,
        Permission::Unsafe,
    ];
    let mut out = Vec::new();
    for &perm in ALL {
        if grants(parent, perm) && grants(child, perm) {
            out.push(perm);
        }
    }
    out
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
            "name" => match value {
                JsonValue::String(name) => config.name = Some(name),
                _ => return Err("`name` must be a string".to_owned()),
            },
            "version" => match value {
                JsonValue::String(version) => config.version = Some(version),
                _ => return Err("`version` must be a string".to_owned()),
            },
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
            "unsafe" => match value {
                JsonValue::Bool(flag) => config.allow_unsafe = flag,
                _ => return Err("`unsafe` must be a boolean".to_owned()),
            },
            "link" => match value {
                JsonValue::Array(items) => {
                    for item in items {
                        let JsonValue::String(flag) = item else {
                            return Err("`link` entries must be strings".to_owned());
                        };
                        config.link.push(flag);
                    }
                }
                _ => return Err("`link` must be an array of strings".to_owned()),
            },
            "dependencies" => match value {
                JsonValue::Object(deps) => {
                    for (dep_name, dep_val) in deps {
                        config
                            .dependencies
                            .push(parse_dependency(dep_name, dep_val, root)?);
                    }
                }
                _ => return Err("`dependencies` must be an object".to_owned()),
            },
            _ => {}
        }
    }
    Ok(config)
}

fn parse_dependency(name: String, value: JsonValue, root: &Path) -> Result<Dependency, String> {
    let JsonValue::Object(fields) = value else {
        return Err(format!("dependency `{name}` must be a JSON object"));
    };
    let mut path: Option<PathBuf> = None;
    let mut git: Option<String> = None;
    let mut rev: Option<String> = None;
    let mut version: Option<String> = None;
    let mut allow = Vec::new();
    for (k, v) in fields {
        match k.as_str() {
            "path" => match v {
                JsonValue::String(p) => path = Some(root.join(p)),
                _ => return Err(format!("dependency `{name}` `path` must be a string")),
            },
            "git" => match v {
                JsonValue::String(url) => git = Some(url),
                _ => return Err(format!("dependency `{name}` `git` must be a string")),
            },
            "rev" | "tag" | "branch" => match v {
                JsonValue::String(r) => rev = Some(r),
                _ => return Err(format!("dependency `{name}` `{k}` must be a string")),
            },
            "version" => match v {
                JsonValue::String(ver) => version = Some(ver),
                _ => return Err(format!("dependency `{name}` `version` must be a string")),
            },
            "allow" => match v {
                JsonValue::Array(items) => {
                    for item in items {
                        let JsonValue::String(perm_name) = item else {
                            return Err(format!(
                                "dependency `{name}` `allow` entries must be strings"
                            ));
                        };
                        let Some(perm) = Permission::parse(&perm_name) else {
                            return Err(format!(
                                "unknown permission `{perm_name}` for dependency `{name}` \
                                 (expected one of: fs, net, os, io, unsafe)"
                            ));
                        };
                        if !allow.contains(&perm) {
                            allow.push(perm);
                        }
                    }
                }
                _ => return Err(format!("dependency `{name}` `allow` must be an array")),
            },
            _ => {}
        }
    }
    let source = match (path, git) {
        (Some(_), Some(_)) => {
            return Err(format!(
                "dependency `{name}` cannot set both `path` and `git`"
            ));
        }
        (Some(p), None) => Some(DepSource::Path(p)),
        (None, Some(url)) => Some(DepSource::Git { url, rev }),
        (None, None) => None,
    };
    Ok(Dependency {
        name,
        version,
        source,
        allow,
    })
}

enum JsonValue {
    Null,
    Bool(bool),
    Number,
    String(String),
    Array(Vec<JsonValue>),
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
            Some(b't') => self.keyword(b"true").map(|()| JsonValue::Bool(true)),
            Some(b'f') => self.keyword(b"false").map(|()| JsonValue::Bool(false)),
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
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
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

    use super::{Config, DepSource, Dependency, Permission, RuntimeMode, parse};

    #[test]
    fn parses_entry_and_runtime_none() {
        let config = parse(
            r#"{
                "name": "kernel",
                "version": "0.1.0",
                "edition": 1,
                "entry": "src/main.jt",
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
                name: Some("kernel".to_owned()),
                version: Some("0.1.0".to_owned()),
                entry: Some(Path::new("/proj/src/main.jt").to_path_buf()),
                runtime: RuntimeMode::None,
                allow_unsafe: true,
                link: Vec::new(),
                dependencies: vec![Dependency {
                    name: "boot".to_owned(),
                    version: None,
                    source: None,
                    allow: vec![Permission::Unsafe],
                }],
            }
        );
    }

    #[test]
    fn parses_path_and_git_dependencies() {
        let config = parse(
            r#"{
                "dependencies": {
                    "util": { "path": "../util", "allow": ["fs"] },
                    "http": { "git": "https://example.com/http.git", "tag": "v1.0.0", "allow": ["net"] }
                }
            }"#,
            Path::new("/proj"),
        )
        .expect("valid dependencies");
        assert_eq!(config.dependencies.len(), 2);
        assert_eq!(
            config.dependencies[0].source,
            Some(DepSource::Path(Path::new("/proj/../util").to_path_buf()))
        );
        assert_eq!(config.dependencies[0].allow, vec![Permission::Fs]);
        assert_eq!(
            config.dependencies[1].source,
            Some(DepSource::Git {
                url: "https://example.com/http.git".to_owned(),
                rev: Some("v1.0.0".to_owned()),
            })
        );
        assert_eq!(config.dependencies[1].allow, vec![Permission::Net]);
    }

    #[test]
    fn rejects_unknown_runtime() {
        let error = parse(r#"{ "runtime": "custom" }"#, Path::new("/proj")).unwrap_err();
        assert!(error.contains("runtime"));
    }

    #[test]
    fn rejects_unknown_permission() {
        let error = parse(
            r#"{ "dependencies": { "a": { "allow": ["root"] } } }"#,
            Path::new("/proj"),
        )
        .unwrap_err();
        assert!(error.contains("permission"));
    }
}
