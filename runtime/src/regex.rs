//! Linear-time Thompson NFA / Pike VM regular expression engine for `std/regex`.
// projects #the-standard-library

use std::cell::RefCell;

use crate::memory;
use crate::string::{self, JoltString, text};

thread_local! {
    static ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn set_error(message: &str) {
    ERROR.with(|last| message.clone_into(&mut last.borrow_mut()));
}

#[derive(Clone)]
enum CharMatcher {
    Literal(char),
    Any,
    Class {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
}

impl CharMatcher {
    fn matches(&self, ch: char) -> bool {
        match self {
            Self::Literal(c) => ch == *c,
            Self::Any => ch != '\n',
            Self::Class { negated, ranges } => {
                let hit = ranges.iter().any(|&(lo, hi)| ch >= lo && ch <= hi);
                if *negated { !hit } else { hit }
            }
        }
    }
}

#[derive(Clone)]
enum Ast {
    Empty,
    Char(CharMatcher),
    AnchorStart,
    AnchorEnd,
    WordBoundary {
        negated: bool,
    },
    Concat(Vec<Ast>),
    Alt(Vec<Ast>),
    Repeat {
        inner: Box<Ast>,
        min: usize,
        max: Option<usize>,
        greedy: bool,
    },
    Group {
        index: Option<usize>,
        inner: Box<Ast>,
    },
}

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    groups: usize,
    _src: &'a str,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            chars: src.chars().collect(),
            pos: 0,
            groups: 0,
            _src: src,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn parse(mut self) -> Result<(Ast, usize), String> {
        let ast = self.parse_alt()?;
        if let Some(ch) = self.peek() {
            return Err(format!("unexpected `{ch}` in regular expression"));
        }
        Ok((ast, self.groups))
    }

    fn parse_alt(&mut self) -> Result<Ast, String> {
        let mut branches = vec![self.parse_concat()?];
        while self.peek() == Some('|') {
            self.bump();
            branches.push(self.parse_concat()?);
        }
        Ok(if branches.len() == 1 {
            branches.pop().expect("one branch")
        } else {
            Ast::Alt(branches)
        })
    }

    fn parse_concat(&mut self) -> Result<Ast, String> {
        let mut items = Vec::new();
        while let Some(ch) = self.peek() {
            if ch == ')' || ch == '|' {
                break;
            }
            items.push(self.parse_quantified()?);
        }
        Ok(match items.len() {
            0 => Ast::Empty,
            1 => items.pop().expect("one item"),
            _ => Ast::Concat(items),
        })
    }

    fn parse_quantified(&mut self) -> Result<Ast, String> {
        let mut atom = self.parse_atom()?;
        while let Some(ch) = self.peek() {
            let (min, max) = match ch {
                '*' => {
                    self.bump();
                    (0, None)
                }
                '+' => {
                    self.bump();
                    (1, None)
                }
                '?' => {
                    self.bump();
                    (0, Some(1))
                }
                '{' => match self.try_parse_brace_quantifier()? {
                    Some(bounds) => bounds,
                    None => break,
                },
                _ => break,
            };
            let greedy = if self.peek() == Some('?') {
                self.bump();
                false
            } else {
                true
            };
            atom = Ast::Repeat {
                inner: Box::new(atom),
                min,
                max,
                greedy,
            };
        }
        Ok(atom)
    }

    fn try_parse_brace_quantifier(&mut self) -> Result<Option<(usize, Option<usize>)>, String> {
        let saved = self.pos;
        self.bump(); // '{'
        let Some(min) = self.parse_number() else {
            self.pos = saved;
            return Ok(None);
        };
        let max = match self.peek() {
            Some('}') => {
                self.bump();
                Some(min)
            }
            Some(',') => {
                self.bump();
                if self.peek() == Some('}') {
                    self.bump();
                    None
                } else {
                    let Some(hi) = self.parse_number() else {
                        self.pos = saved;
                        return Ok(None);
                    };
                    if self.peek() != Some('}') {
                        self.pos = saved;
                        return Ok(None);
                    }
                    self.bump();
                    if hi < min {
                        return Err("invalid quantifier range: max is less than min".to_owned());
                    }
                    Some(hi)
                }
            }
            _ => {
                self.pos = saved;
                return Ok(None);
            }
        };
        if min > 1000 || max.is_some_and(|m| m > 1000) {
            return Err("quantifier count exceeds maximum limit (1000)".to_owned());
        }
        Ok(Some((min, max)))
    }

    fn parse_number(&mut self) -> Option<usize> {
        let start = self.pos;
        let mut value: usize = 0;
        while let Some(ch) = self.peek() {
            if let Some(d) = ch.to_digit(10) {
                self.bump();
                value = value.saturating_mul(10).saturating_add(d as usize);
            } else {
                break;
            }
        }
        if self.pos == start { None } else { Some(value) }
    }

    fn parse_atom(&mut self) -> Result<Ast, String> {
        let ch = self.bump().ok_or("unexpected end of pattern")?;
        match ch {
            '.' => Ok(Ast::Char(CharMatcher::Any)),
            '^' => Ok(Ast::AnchorStart),
            '$' => Ok(Ast::AnchorEnd),
            '*' | '+' | '?' => Err(format!("nothing to repeat before `{ch}`")),
            '(' => {
                let index =
                    if self.peek() == Some('?') && self.chars.get(self.pos + 1) == Some(&':') {
                        self.pos += 2;
                        None
                    } else {
                        self.groups += 1;
                        Some(self.groups)
                    };
                let inner = self.parse_alt()?;
                if self.bump() != Some(')') {
                    return Err("unclosed `(` in regular expression".to_owned());
                }
                Ok(Ast::Group {
                    index,
                    inner: Box::new(inner),
                })
            }
            '[' => self.parse_class(),
            '\\' => self.parse_escape(),
            other => Ok(Ast::Char(CharMatcher::Literal(other))),
        }
    }

    fn parse_escape(&mut self) -> Result<Ast, String> {
        let ch = self
            .bump()
            .ok_or("trailing backslash in regular expression")?;
        Ok(match ch {
            'd' => Ast::Char(CharMatcher::Class {
                negated: false,
                ranges: vec![('0', '9')],
            }),
            'D' => Ast::Char(CharMatcher::Class {
                negated: true,
                ranges: vec![('0', '9')],
            }),
            'w' => Ast::Char(CharMatcher::Class {
                negated: false,
                ranges: word_ranges(),
            }),
            'W' => Ast::Char(CharMatcher::Class {
                negated: true,
                ranges: word_ranges(),
            }),
            's' => Ast::Char(CharMatcher::Class {
                negated: false,
                ranges: space_ranges(),
            }),
            'S' => Ast::Char(CharMatcher::Class {
                negated: true,
                ranges: space_ranges(),
            }),
            'b' => Ast::WordBoundary { negated: false },
            'B' => Ast::WordBoundary { negated: true },
            'n' => Ast::Char(CharMatcher::Literal('\n')),
            'r' => Ast::Char(CharMatcher::Literal('\r')),
            't' => Ast::Char(CharMatcher::Literal('\t')),
            other => Ast::Char(CharMatcher::Literal(other)),
        })
    }

    fn parse_class(&mut self) -> Result<Ast, String> {
        let negated = if self.peek() == Some('^') {
            self.bump();
            true
        } else {
            false
        };
        let mut ranges = Vec::new();
        let mut first = true;
        while let Some(ch) = self.peek() {
            if ch == ']' && !first {
                self.bump();
                return Ok(Ast::Char(CharMatcher::Class { negated, ranges }));
            }
            first = false;
            if ch == '\\' {
                self.bump();
                let esc = self
                    .bump()
                    .ok_or("unclosed character class in regular expression")?;
                match esc {
                    'd' => ranges.push(('0', '9')),
                    'w' => ranges.extend(word_ranges()),
                    's' => ranges.extend(space_ranges()),
                    'n' => self.push_class_char('\n', &mut ranges)?,
                    'r' => self.push_class_char('\r', &mut ranges)?,
                    't' => self.push_class_char('\t', &mut ranges)?,
                    other => self.push_class_char(other, &mut ranges)?,
                }
            } else {
                self.bump();
                self.push_class_char(ch, &mut ranges)?;
            }
        }
        Err("unclosed `[` in regular expression".to_owned())
    }

    fn push_class_char(
        &mut self,
        start: char,
        ranges: &mut Vec<(char, char)>,
    ) -> Result<(), String> {
        if self.peek() == Some('-') && self.chars.get(self.pos + 1).is_some_and(|&c| c != ']') {
            self.bump(); // '-'
            let end = match self.bump() {
                Some('\\') => match self.bump() {
                    Some('n') => '\n',
                    Some('r') => '\r',
                    Some('t') => '\t',
                    Some(other) => other,
                    None => return Err("unclosed character class".to_owned()),
                },
                Some(c) => c,
                None => return Err("unclosed character class".to_owned()),
            };
            if end < start {
                return Err(format!("invalid character range `{start}-{end}`"));
            }
            ranges.push((start, end));
        } else {
            ranges.push((start, start));
        }
        Ok(())
    }
}

fn word_ranges() -> Vec<(char, char)> {
    vec![('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')]
}

fn space_ranges() -> Vec<(char, char)> {
    vec![(' ', ' '), ('\t', '\r')]
}

fn is_word_char(ch: Option<char>) -> bool {
    ch.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[derive(Clone)]
enum Inst {
    Char(CharMatcher),
    AnchorStart,
    AnchorEnd,
    WordBoundary { negated: bool },
    Jump(usize),
    Split(usize, usize),
    Save(usize),
    Match,
}

struct CompiledRegex {
    code: Vec<Inst>,
    groups: usize,
}

impl CompiledRegex {
    fn compile(pattern: &str) -> Result<Self, String> {
        let (ast, groups) = Parser::new(pattern).parse()?;
        let mut code = Vec::new();
        code.push(Inst::Save(0));
        emit(&ast, &mut code);
        code.push(Inst::Save(1));
        code.push(Inst::Match);
        Ok(Self { code, groups })
    }

    /// Finds the leftmost-first match starting at or after `start_byte`.
    fn find_at(&self, input: &str, start_byte: usize) -> Option<Vec<Option<usize>>> {
        let slot_count = (self.groups + 1) * 2;
        let mut chars: Vec<(usize, char)> = input[start_byte..]
            .char_indices()
            .map(|(i, c)| (start_byte + i, c))
            .collect();
        let end_byte = input.len();
        let mut current: Vec<(usize, Vec<Option<usize>>)> = Vec::new();
        let mut next: Vec<(usize, Vec<Option<usize>>)> = Vec::new();
        let mut best: Option<Vec<Option<usize>>> = None;

        // Prepend the start position with an implicit loop for unanchored search:
        // we spawn a fresh thread at every character position until a match is found.
        let mut visited = vec![0u32; self.code.len()];
        let mut gen_id: u32 = 1;

        let total_steps = chars.len();
        for step in 0..=total_steps {
            let byte_pos = if step < total_steps {
                chars[step].0
            } else {
                end_byte
            };
            let prev_ch = if step > 0 {
                Some(chars[step - 1].1)
            } else if start_byte > 0 {
                input[..start_byte].chars().next_back()
            } else {
                None
            };
            let cur_ch = if step < total_steps {
                Some(chars[step].1)
            } else {
                None
            };

            if best.is_none() {
                let mut slots = vec![None; slot_count];
                gen_id = gen_id.wrapping_add(1);
                if gen_id == 0 {
                    visited.fill(0);
                    gen_id = 1;
                }
                add_thread(
                    &self.code,
                    &mut current,
                    0,
                    &mut slots,
                    byte_pos,
                    prev_ch,
                    cur_ch,
                    end_byte,
                    &mut visited,
                    gen_id,
                );
            }

            next.clear();
            gen_id = gen_id.wrapping_add(1);
            if gen_id == 0 {
                visited.fill(0);
                gen_id = 1;
            }
            for (pc, mut slots) in current.drain(..) {
                match &self.code[pc] {
                    Inst::Match => {
                        best = Some(slots);
                        // Leftmost-first priority: drop lower-priority threads.
                        break;
                    }
                    Inst::Char(matcher) => {
                        if let Some(ch) = cur_ch
                            && matcher.matches(ch)
                        {
                            let next_byte = if step + 1 < total_steps {
                                chars[step + 1].0
                            } else {
                                end_byte
                            };
                            let next_ch = if step + 1 < total_steps {
                                Some(chars[step + 1].1)
                            } else {
                                None
                            };
                            add_thread(
                                &self.code,
                                &mut next,
                                pc + 1,
                                &mut slots,
                                next_byte,
                                Some(ch),
                                next_ch,
                                end_byte,
                                &mut visited,
                                gen_id,
                            );
                        }
                    }
                    _ => {}
                }
            }
            std::mem::swap(&mut current, &mut next);
            if current.is_empty() && best.is_some() {
                break;
            }
        }
        chars.clear();
        best
    }
}

#[allow(clippy::too_many_arguments)]
fn add_thread(
    code: &[Inst],
    list: &mut Vec<(usize, Vec<Option<usize>>)>,
    pc: usize,
    slots: &mut [Option<usize>],
    byte_pos: usize,
    prev_ch: Option<char>,
    cur_ch: Option<char>,
    end_byte: usize,
    visited: &mut [u32],
    gen_id: u32,
) {
    if visited[pc] == gen_id {
        return;
    }
    visited[pc] = gen_id;
    match &code[pc] {
        Inst::Jump(target) => {
            add_thread(
                code, list, *target, slots, byte_pos, prev_ch, cur_ch, end_byte, visited, gen_id,
            );
        }
        Inst::Split(a, b) => {
            add_thread(
                code, list, *a, slots, byte_pos, prev_ch, cur_ch, end_byte, visited, gen_id,
            );
            add_thread(
                code, list, *b, slots, byte_pos, prev_ch, cur_ch, end_byte, visited, gen_id,
            );
        }
        Inst::Save(slot) => {
            let old = slots[*slot];
            slots[*slot] = Some(byte_pos);
            add_thread(
                code,
                list,
                pc + 1,
                slots,
                byte_pos,
                prev_ch,
                cur_ch,
                end_byte,
                visited,
                gen_id,
            );
            slots[*slot] = old;
        }
        Inst::AnchorStart => {
            if byte_pos == 0 {
                add_thread(
                    code,
                    list,
                    pc + 1,
                    slots,
                    byte_pos,
                    prev_ch,
                    cur_ch,
                    end_byte,
                    visited,
                    gen_id,
                );
            }
        }
        Inst::AnchorEnd => {
            if byte_pos == end_byte {
                add_thread(
                    code,
                    list,
                    pc + 1,
                    slots,
                    byte_pos,
                    prev_ch,
                    cur_ch,
                    end_byte,
                    visited,
                    gen_id,
                );
            }
        }
        Inst::WordBoundary { negated } => {
            let is_boundary = is_word_char(prev_ch) != is_word_char(cur_ch);
            if is_boundary != *negated {
                add_thread(
                    code,
                    list,
                    pc + 1,
                    slots,
                    byte_pos,
                    prev_ch,
                    cur_ch,
                    end_byte,
                    visited,
                    gen_id,
                );
            }
        }
        Inst::Char(_) | Inst::Match => {
            list.push((pc, slots.to_vec()));
        }
    }
}

fn emit(ast: &Ast, code: &mut Vec<Inst>) {
    match ast {
        Ast::Empty => {}
        Ast::Char(matcher) => code.push(Inst::Char(matcher.clone())),
        Ast::AnchorStart => code.push(Inst::AnchorStart),
        Ast::AnchorEnd => code.push(Inst::AnchorEnd),
        Ast::WordBoundary { negated } => code.push(Inst::WordBoundary { negated: *negated }),
        Ast::Concat(items) => {
            for item in items {
                emit(item, code);
            }
        }
        Ast::Alt(branches) => {
            let mut jump_ends = Vec::new();
            for (i, branch) in branches.iter().enumerate() {
                if i + 1 < branches.len() {
                    let split_pc = code.len();
                    code.push(Inst::Split(split_pc + 1, 0));
                    emit(branch, code);
                    let jump_pc = code.len();
                    code.push(Inst::Jump(0));
                    jump_ends.push(jump_pc);
                    let next_pc = code.len();
                    code[split_pc] = Inst::Split(split_pc + 1, next_pc);
                } else {
                    emit(branch, code);
                }
            }
            let end_pc = code.len();
            for jump_pc in jump_ends {
                code[jump_pc] = Inst::Jump(end_pc);
            }
        }
        Ast::Repeat {
            inner,
            min,
            max,
            greedy,
        } => {
            for _ in 0..*min {
                emit(inner, code);
            }
            match *max {
                None => {
                    let split_pc = code.len();
                    code.push(Inst::Split(0, 0));
                    let body_pc = code.len();
                    emit(inner, code);
                    code.push(Inst::Jump(split_pc));
                    let end_pc = code.len();
                    code[split_pc] = if *greedy {
                        Inst::Split(body_pc, end_pc)
                    } else {
                        Inst::Split(end_pc, body_pc)
                    };
                }
                Some(hi) => {
                    for _ in *min..hi {
                        let split_pc = code.len();
                        code.push(Inst::Split(0, 0));
                        let body_pc = code.len();
                        emit(inner, code);
                        let end_pc = code.len();
                        code[split_pc] = if *greedy {
                            Inst::Split(body_pc, end_pc)
                        } else {
                            Inst::Split(end_pc, body_pc)
                        };
                    }
                }
            }
        }
        Ast::Group { index, inner } => {
            if let Some(idx) = index {
                code.push(Inst::Save(idx * 2));
                emit(inner, code);
                code.push(Inst::Save(idx * 2 + 1));
            } else {
                emit(inner, code);
            }
        }
    }
}

struct MatchResult {
    text: String,
    start: usize,
    end: usize,
    groups: Vec<String>,
}

struct FindAllResult {
    items: Vec<String>,
}

fn expand_replacement(replacement: &str, input: &str, slots: &[Option<usize>]) -> String {
    let mut out = String::with_capacity(replacement.len());
    let bytes = replacement.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            if next == b'$' {
                out.push('$');
                i += 2;
                continue;
            }
            if next == b'&' {
                if let (Some(s), Some(e)) = (slots[0], slots[1]) {
                    out.push_str(&input[s..e]);
                }
                i += 2;
                continue;
            }
            if next.is_ascii_digit() {
                let idx = (next - b'0') as usize;
                if idx * 2 + 1 < slots.len()
                    && let (Some(s), Some(e)) = (slots[idx * 2], slots[idx * 2 + 1])
                {
                    out.push_str(&input[s..e]);
                }
                i += 2;
                continue;
            }
        }
        let ch = replacement[i..].chars().next().expect("valid UTF-8");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// # Safety
/// `pattern..pattern+length` must be readable UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_compile(pattern: *const u8, length: usize) -> usize {
    // SAFETY: caller guarantees readable UTF-8 slice.
    let pat = unsafe { text(pattern, length) };
    match CompiledRegex::compile(pat) {
        Ok(compiled) => {
            memory::made();
            Box::into_raw(Box::new(compiled)) as usize
        }
        Err(message) => {
            set_error(&message);
            0
        }
    }
}

/// # Safety
/// `handle` must be 0 or a live handle returned by `jolt_regex_compile`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_free(handle: usize) {
    if handle != 0 {
        // SAFETY: caller transfers ownership of live compiled regex handle.
        let _ = unsafe { Box::from_raw(handle as *mut CompiledRegex) };
        memory::freed();
    }
}

/// # Safety
/// `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_error(out: *mut JoltString) {
    let message = ERROR.with(|last| string::new(last.borrow().as_bytes()));
    // SAFETY: `out` is promised writable.
    unsafe { out.write(message) };
}

/// # Safety
/// `handle` must be 0 or a live regex handle, and `input..input+length` readable UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_test(handle: usize, input: *const u8, length: usize) -> u8 {
    if handle == 0 {
        return 0;
    }
    // SAFETY: caller guarantees live regex handle and readable UTF-8 slice.
    let re = unsafe { &*(handle as *const CompiledRegex) };
    let haystack = unsafe { text(input, length) };
    u8::from(re.find_at(haystack, 0).is_some())
}

/// # Safety
/// `handle` must be 0 or a live regex handle, and `input..input+length` readable UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_match(handle: usize, input: *const u8, length: usize) -> usize {
    if handle == 0 {
        return 0;
    }
    // SAFETY: caller guarantees live regex handle and readable UTF-8 slice.
    let re = unsafe { &*(handle as *const CompiledRegex) };
    let haystack = unsafe { text(input, length) };
    let Some(slots) = re.find_at(haystack, 0) else {
        return 0;
    };
    let start = slots[0].unwrap_or(0);
    let end = slots[1].unwrap_or(start);
    let mut groups = Vec::with_capacity(re.groups);
    for g in 1..=re.groups {
        match (slots[g * 2], slots[g * 2 + 1]) {
            (Some(s), Some(e)) => groups.push(haystack[s..e].to_owned()),
            _ => groups.push(String::new()),
        }
    }
    let result = MatchResult {
        text: haystack[start..end].to_owned(),
        start,
        end,
        groups,
    };
    memory::made();
    Box::into_raw(Box::new(result)) as usize
}

/// # Safety
/// `handle` must be a live match handle, and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_match_text(handle: usize, out: *mut JoltString) {
    // SAFETY: caller guarantees live match handle and writable `out`.
    let m = unsafe { &*(handle as *const MatchResult) };
    unsafe { out.write(string::new(m.text.as_bytes())) };
}

/// # Safety
/// `handle` must be a live match handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_match_start(handle: usize) -> f64 {
    // SAFETY: caller guarantees live match handle.
    unsafe { &*(handle as *const MatchResult) }.start as f64
}

/// # Safety
/// `handle` must be a live match handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_match_end(handle: usize) -> f64 {
    // SAFETY: caller guarantees live match handle.
    unsafe { &*(handle as *const MatchResult) }.end as f64
}

/// # Safety
/// `handle` must be a live match handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_match_group_count(handle: usize) -> f64 {
    // SAFETY: caller guarantees live match handle.
    unsafe { &*(handle as *const MatchResult) }.groups.len() as f64
}

/// # Safety
/// `handle` must be a live match handle, and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_match_group(handle: usize, index: f64, out: *mut JoltString) {
    // SAFETY: caller guarantees live match handle and writable `out`.
    let m = unsafe { &*(handle as *const MatchResult) };
    let idx = index as usize;
    let bytes = m.groups.get(idx).map_or(&[][..], String::as_bytes);
    unsafe { out.write(string::new(bytes)) };
}

/// # Safety
/// `handle` must be 0 or a live match handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_match_free(handle: usize) {
    if handle != 0 {
        // SAFETY: caller transfers ownership of live match handle.
        let _ = unsafe { Box::from_raw(handle as *mut MatchResult) };
        memory::freed();
    }
}

/// # Safety
/// `handle` must be 0 or a live regex handle, and `input..input+length` readable UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_find_all_open(
    handle: usize,
    input: *const u8,
    length: usize,
) -> usize {
    let mut items = Vec::new();
    if handle != 0 {
        // SAFETY: caller guarantees live regex handle and readable UTF-8 slice.
        let re = unsafe { &*(handle as *const CompiledRegex) };
        let haystack = unsafe { text(input, length) };
        let mut pos = 0;
        while pos <= haystack.len() {
            let Some(slots) = re.find_at(haystack, pos) else {
                break;
            };
            let start = slots[0].unwrap_or(pos);
            let end = slots[1].unwrap_or(start);
            items.push(haystack[start..end].to_owned());
            if end > pos {
                pos = end;
            } else if pos < haystack.len() {
                let ch = haystack[pos..].chars().next().expect("valid UTF-8");
                pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }
    memory::made();
    Box::into_raw(Box::new(FindAllResult { items })) as usize
}

/// # Safety
/// `handle` must be a live find-all handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_find_all_len(handle: usize) -> f64 {
    // SAFETY: caller guarantees live find-all handle.
    unsafe { &*(handle as *const FindAllResult) }.items.len() as f64
}

/// # Safety
/// `handle` must be a live find-all handle, and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_find_all_get(handle: usize, index: f64, out: *mut JoltString) {
    // SAFETY: caller guarantees live find-all handle and writable `out`.
    let list = unsafe { &*(handle as *const FindAllResult) };
    let idx = index as usize;
    let bytes = list.items.get(idx).map_or(&[][..], String::as_bytes);
    unsafe { out.write(string::new(bytes)) };
}

/// # Safety
/// `handle` must be 0 or a live find-all handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_find_all_free(handle: usize) {
    if handle != 0 {
        // SAFETY: caller transfers ownership of live find-all handle.
        let _ = unsafe { Box::from_raw(handle as *mut FindAllResult) };
        memory::freed();
    }
}

/// # Safety
/// `handle` must be 0 or a live regex handle; `input` and `repl` must be readable UTF-8; `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_regex_replace(
    handle: usize,
    input: *const u8,
    input_len: usize,
    repl: *const u8,
    repl_len: usize,
    all: u8,
    out: *mut JoltString,
) {
    // SAFETY: caller guarantees readable UTF-8 slices.
    let haystack = unsafe { text(input, input_len) };
    let replacement = unsafe { text(repl, repl_len) };
    if handle == 0 {
        // SAFETY: `out` is promised writable.
        unsafe { out.write(string::new(haystack.as_bytes())) };
        return;
    }
    // SAFETY: caller guarantees live regex handle.
    let re = unsafe { &*(handle as *const CompiledRegex) };
    let mut result = String::with_capacity(haystack.len());
    let mut last_end = 0;
    let mut pos = 0;
    while pos <= haystack.len() {
        let Some(slots) = re.find_at(haystack, pos) else {
            break;
        };
        let start = slots[0].unwrap_or(pos);
        let end = slots[1].unwrap_or(start);
        result.push_str(&haystack[last_end..start]);
        result.push_str(&expand_replacement(replacement, haystack, &slots));
        last_end = end;
        if all == 0 {
            break;
        }
        if end > pos {
            pos = end;
        } else if pos < haystack.len() {
            let ch = haystack[pos..].chars().next().expect("valid UTF-8");
            result.push(ch);
            pos += ch.len_utf8();
            last_end = pos;
        } else {
            break;
        }
    }
    result.push_str(&haystack[last_end..]);
    // SAFETY: `out` is promised writable.
    unsafe { out.write(string::new(result.as_bytes())) };
}

#[cfg(test)]
mod tests {
    use super::CompiledRegex;

    #[test]
    fn matches_groups_classes_and_quantifiers() {
        let re = CompiledRegex::compile(r"([a-z]+)=([0-9]{1,3})").unwrap();
        let slots = re.find_at("x=1, id=42!", 0).unwrap();
        assert_eq!((slots[0], slots[1]), (Some(0), Some(3)));
        let slots2 = re.find_at("id=42!", 0).unwrap();
        assert_eq!(&"id=42!"[slots2[2].unwrap()..slots2[3].unwrap()], "id");
        assert_eq!(&"id=42!"[slots2[4].unwrap()..slots2[5].unwrap()], "42");
    }

    #[test]
    fn handles_non_greedy_and_anchors() {
        let re = CompiledRegex::compile(r"^<(.+?)>$").unwrap();
        let slots = re.find_at("<hi>", 0).unwrap();
        assert_eq!(&"<hi>"[slots[2].unwrap()..slots[3].unwrap()], "hi");
        assert!(re.find_at("a<hi>", 0).is_none());
    }

    #[test]
    fn rejects_malformed_patterns() {
        assert!(CompiledRegex::compile("(abc").is_err());
        assert!(CompiledRegex::compile("[a-z").is_err());
        assert!(CompiledRegex::compile("*abc").is_err());
    }
}
