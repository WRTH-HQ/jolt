//! Turns source text into tokens.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::source::{SourceFile, Span};
use crate::token::{Keyword, PUNCTUATION, Punct, TemplatePart, Token, TokenKind};

pub(crate) struct Lexed {
    /// Ends with one `Eof` token.
    pub tokens: Vec<Token>,
    pub comments: Vec<Span>,
    pub diagnostics: Vec<Diagnostic>,
}

pub(crate) fn lex(source: &SourceFile) -> Lexed {
    let mut lexer = Lexer {
        text: source.text(),
        offset: 0,
        newline_before: false,
        open_templates: Vec::new(),
        lexed: Lexed {
            tokens: Vec::new(),
            comments: Vec::new(),
            diagnostics: Vec::new(),
        },
    };
    lexer.run();
    lexer.lexed
}

struct Lexer<'s> {
    text: &'s str,
    offset: usize,
    newline_before: bool,
    /// One entry per `${` that is still open: the number of `{` opened inside
    /// it and not yet closed.
    open_templates: Vec<u32>,
    lexed: Lexed,
}

impl Lexer<'_> {
    fn run(&mut self) {
        loop {
            self.skip_blanks_and_comments();
            let start = self.offset;
            let Some(character) = self.peek() else {
                self.push(TokenKind::Eof, start);
                return;
            };
            match character {
                '"' | '\'' => self.string(character),
                '`' => {
                    self.offset += 1;
                    self.template_text(start, true);
                }
                '}' if self.open_templates.last() == Some(&0) => {
                    self.open_templates.pop();
                    self.offset += 1;
                    self.template_text(start, false);
                }
                '0'..='9' => self.number(),
                '.' if self.byte_at(1).is_some_and(|byte| byte.is_ascii_digit()) => self.number(),
                _ if is_identifier_start(character) => self.word(),
                _ => self.punctuation(character),
            }
        }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.offset..].chars().next()
    }

    fn byte_at(&self, ahead: usize) -> Option<u8> {
        self.text.as_bytes().get(self.offset + ahead).copied()
    }

    fn rest(&self) -> &str {
        &self.text[self.offset..]
    }

    fn span_from(&self, start: usize) -> Span {
        Span::new(start as u32, self.offset as u32)
    }

    fn push(&mut self, kind: TokenKind, start: usize) {
        let token = Token {
            kind,
            span: self.span_from(start),
            newline_before: self.newline_before,
        };
        self.lexed.tokens.push(token);
        self.newline_before = false;
    }

    fn error(&mut self, name: ErrorName, message: &str, span: Span, label: &str) {
        let diagnostic = Diagnostic::new(name, message.to_owned(), span, label.to_owned());
        self.lexed.diagnostics.push(diagnostic);
    }

    fn skip_blanks_and_comments(&mut self) {
        loop {
            let start = self.offset;
            if self.rest().starts_with("//") {
                let length = self.rest().find('\n').unwrap_or(self.rest().len());
                self.offset += length;
                self.lexed.comments.push(self.span_from(start));
            } else if self.rest().starts_with("/*") {
                match self.rest().find("*/") {
                    Some(end) => self.offset += end + 2,
                    None => {
                        self.offset = self.text.len();
                        self.error(
                            ErrorName::UnterminatedComment,
                            "this comment is never closed",
                            Span::new(start as u32, start as u32 + 2),
                            "the comment starts here",
                        );
                    }
                }
                let comment = self.span_from(start);
                if self.text[start..self.offset].contains('\n') {
                    self.newline_before = true;
                }
                self.lexed.comments.push(comment);
            } else {
                match self.peek() {
                    Some('\n') => {
                        self.newline_before = true;
                        self.offset += 1;
                    }
                    Some(character) if character.is_whitespace() => {
                        self.offset += character.len_utf8();
                    }
                    _ => return,
                }
            }
        }
    }

    fn word(&mut self) {
        let start = self.offset;
        let length = self
            .rest()
            .find(|c| !is_identifier_part(c))
            .unwrap_or(self.rest().len());
        self.offset += length;
        let kind = match Keyword::from_text(&self.text[start..self.offset]) {
            Some(keyword) => TokenKind::Keyword(keyword),
            None => TokenKind::Ident,
        };
        self.push(kind, start);
    }

    fn number(&mut self) {
        let start = self.offset;
        let radix_digits: Option<fn(char) -> bool> = match self.rest().get(..2) {
            Some("0x" | "0X") => Some(|c| c.is_ascii_hexdigit()),
            Some("0b" | "0B") => Some(|c| c == '0' || c == '1'),
            Some("0o" | "0O") => Some(|c| ('0'..='7').contains(&c)),
            _ => None,
        };
        let mut valid = true;
        if let Some(is_digit) = radix_digits {
            self.offset += 2;
            valid = self.digits(is_digit);
        } else {
            if self.peek() != Some('.') {
                valid &= self.digits(|c| c.is_ascii_digit());
            }
            // A `.` belongs to the number only when a digit follows, so that
            // `5.div(2)` is a method call on `5`.
            if self.peek() == Some('.') && self.byte_at(1).is_some_and(|b| b.is_ascii_digit()) {
                self.offset += 1;
                valid &= self.digits(|c| c.is_ascii_digit());
            }
            if matches!(self.peek(), Some('e' | 'E')) {
                self.offset += 1;
                if matches!(self.peek(), Some('+' | '-')) {
                    self.offset += 1;
                }
                valid &= self.digits(|c| c.is_ascii_digit());
            }
        }
        if self.peek().is_some_and(is_identifier_part) {
            let length = self
                .rest()
                .find(|c| !is_identifier_part(c))
                .unwrap_or(self.rest().len());
            self.offset += length;
            valid = false;
        }
        if !valid {
            self.error(
                ErrorName::InvalidNumber,
                "this is not a number",
                self.span_from(start),
                "digits, with `_` only between digits",
            );
        }
        self.push(TokenKind::Number, start);
    }

    /// Reads digits and `_` separators. Returns whether there was at least
    /// one digit and every `_` sat between two digits.
    fn digits(&mut self, is_digit: fn(char) -> bool) -> bool {
        let start = self.offset;
        let length = self
            .rest()
            .find(|c| !(is_digit(c) || c == '_'))
            .unwrap_or(self.rest().len());
        self.offset += length;
        let digits = &self.text[start..self.offset];
        !digits.is_empty()
            && !digits.starts_with('_')
            && !digits.ends_with('_')
            && !digits.contains("__")
    }

    fn string(&mut self, quote: char) {
        let start = self.offset;
        self.offset += 1;
        loop {
            match self.peek() {
                Some(character) if character == quote => {
                    self.offset += 1;
                    break;
                }
                Some('\\') => {
                    self.offset += 1;
                    if self.rest().starts_with("\r\n") {
                        self.offset += 2;
                    } else if let Some(escaped) = self.peek() {
                        self.offset += escaped.len_utf8();
                    }
                }
                Some(character) if !matches!(character, '\n' | '\r') => {
                    self.offset += character.len_utf8();
                }
                _ => {
                    self.error(
                        ErrorName::UnterminatedString,
                        "this string is never closed",
                        self.span_from(start),
                        &format!("add a closing `{quote}`"),
                    );
                    break;
                }
            }
        }
        self.push(TokenKind::String, start);
    }

    /// Reads template text up to the closing backtick or the next `${`.
    /// `start` is the offset of the backtick or `}` that opened this piece.
    fn template_text(&mut self, start: usize, starts_template: bool) {
        let ends_template = loop {
            match self.peek() {
                Some('`') => {
                    self.offset += 1;
                    break true;
                }
                Some('$') if self.byte_at(1) == Some(b'{') => {
                    self.offset += 2;
                    self.open_templates.push(0);
                    break false;
                }
                Some('\\') => {
                    self.offset += 1;
                    if let Some(escaped) = self.peek() {
                        self.offset += escaped.len_utf8();
                    }
                }
                Some(character) => self.offset += character.len_utf8(),
                None => {
                    self.error(
                        ErrorName::UnterminatedTemplate,
                        "this template string is never closed",
                        Span::new(start as u32, start as u32 + 1),
                        "add a closing backtick",
                    );
                    break true;
                }
            }
        };
        let part = match (starts_template, ends_template) {
            (true, true) => TemplatePart::Whole,
            (true, false) => TemplatePart::Head,
            (false, false) => TemplatePart::Middle,
            (false, true) => TemplatePart::Tail,
        };
        self.push(TokenKind::Template(part), start);
    }

    fn punctuation(&mut self, character: char) {
        let start = self.offset;
        let found = PUNCTUATION
            .iter()
            .find(|(text, _)| self.rest().starts_with(text));
        let Some(&(text, mut punct)) = found else {
            self.offset += character.len_utf8();
            self.error(
                ErrorName::InvalidCharacter,
                &format!("`{character}` cannot appear here"),
                self.span_from(start),
                "not part of any Jolt token",
            );
            return;
        };
        let mut length = text.len();
        // `a ?.5 : b` is a conditional with `.5`, as in JavaScript.
        if punct == Punct::QuestionDot && self.byte_at(2).is_some_and(|b| b.is_ascii_digit()) {
            punct = Punct::Question;
            length = 1;
        }
        self.offset += length;
        if let Some(depth) = self.open_templates.last_mut() {
            match punct {
                Punct::LBrace => *depth += 1,
                Punct::RBrace => *depth -= 1,
                _ => {}
            }
        }
        self.push(TokenKind::Punct(punct), start);
    }
}

fn is_identifier_start(character: char) -> bool {
    character.is_alphabetic() || character == '_' || character == '$'
}

fn is_identifier_part(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}
