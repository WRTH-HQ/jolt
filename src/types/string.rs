//! The rules for strings: their literals, template strings, joining
//! with `+`, and their methods.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::literal::{self, EscapeKind, InvalidEscape};
use crate::source::Span;
use crate::syntax::{Argument, BinaryOp, Expr, ExprId, Name};

use super::checker::{Body, Checker};
use super::expression::Side;
use super::ty::Type;

impl Checker<'_> {
    // types #strings
    pub(super) fn string_literal(&mut self, span: Span, literal: &str) -> Type {
        match literal::string(literal) {
            Ok(_) => Type::String,
            Err(escape) => self.invalid_escape(span, &escape),
        }
    }

    // types #strings
    pub(super) fn template(
        &mut self,
        body: &mut Body,
        strings: &[Name],
        values: &[ExprId],
    ) -> Type {
        let mut ty = Type::String;
        for piece in strings {
            if let Err(escape) = literal::template_piece(self.tree.text(piece.symbol)) {
                ty = self.invalid_escape(piece.span, &escape);
            }
        }
        let values: Vec<Side> = values
            .iter()
            .map(|&value| (value, self.value(body, value)))
            .collect();
        if self.joined("a `${}`", &values) == Type::Error {
            ty = Type::Error;
        }
        ty
    }

    /// Reports a `%d` or the like in text written as the first of several
    /// arguments of `console.log`: it is written as it is, and the same
    /// call written for Node would put the next argument in its place.
    /// The text may be joined from pieces written in the call, or chosen
    /// from them with `? :`.
    // projects #the-program-entry
    pub(super) fn no_format_in_log(&mut self, method: &str, first: ExprId) {
        let Some(Format {
            span,
            label,
            format,
        }) = self.written_text(first, FORMATS).format
        else {
            return;
        };
        let help = if format == "%%" {
            format!("write one `%`: `console.{method}` writes each `%` of the text")
        } else {
            "put the value in the text with `${}`, between backticks: `${count} items`".to_owned()
        };
        let diagnostic = Diagnostic::new(
            ErrorName::FormatInLog,
            format!(
                "`console.{method}` writes `{format}` as it is, and no argument takes its place"
            ),
            span,
            label.to_owned(),
        );
        self.diagnostics.push(diagnostic.with_help(help));
    }

    /// Reports a `$&` or the like in the text written as what `replace`
    /// or `replaceAll` puts in: it is put in as it is, and the same call
    /// written for Node would put a part of the string in its place. The
    /// text may be joined from pieces written in the call, or chosen from
    /// them with `? :`.
    // types #strings
    fn no_pattern_in_replacement(&mut self, method: &str, replacement: ExprId) {
        let Some(Format {
            span,
            label,
            format,
        }) = self.written_text(replacement, PATTERNS).format
        else {
            return;
        };
        let help = if format == "$$" {
            format!("write one `$`: `{method}` puts in each `$` of the text")
        } else {
            "join the text you mean into the replacement with `${}`, between backticks".to_owned()
        };
        let diagnostic = Diagnostic::new(
            ErrorName::PatternInReplacement,
            format!("`{method}` puts in `{format}` as it is, and no text takes its place"),
            span,
            label.to_owned(),
        );
        self.diagnostics.push(diagnostic.with_help(help));
    }

    /// Whether `id`, a value of the type `found`, is a string where its
    /// characters are gone through or a method of strings is called on
    /// it. One of a fixed set of strings is used as the string it is.
    pub(super) fn used_as_string(&mut self, id: ExprId, found: Type) -> bool {
        match self.resolve(found) {
            Type::String => true,
            Type::StringSet(_) => {
                self.conversions.insert(id, Type::String);
                true
            }
            _ => false,
        }
    }

    /// The type of `object.name` where `object` is a string: its size in
    /// bytes.
    // types #strings
    pub(super) fn string_member(&mut self, name: Name) -> Type {
        let text = self.tree.text(name.symbol);
        match text {
            "byteLength" => Type::Number,
            "length" => {
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::UnknownMember,
                        "a string has no `length`".to_owned(),
                        name.span,
                        "not a field of a string".to_owned(),
                    )
                    .with_help(
                        "`byteLength` is the number of bytes; to count the characters, go \
                         through them with `for...of`"
                            .to_owned(),
                    ),
                );
                Type::Error
            }
            "start" | "end" => Type::StringPos,
            _ => {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("a string has no field `{text}`"),
                    name.span,
                    "a string has `byteLength` and its methods".to_owned(),
                ));
                Type::Error
            }
        }
    }

    /// The type of the call `id` of `object.name(args)` where `object` is
    /// a string. `None` when `object` is no string, with it checked.
    // types #strings
    pub(super) fn string_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (object, name): (ExprId, Name),
        args: &[Argument],
    ) -> Option<Type> {
        let found = self.exprs.get(&object).copied()?;
        if !self.used_as_string(object, found) {
            return None;
        }
        let text = self.tree.text(name.symbol);
        let (string, number, position) = (Type::String, Type::Number, Type::StringPos);
        // What the method takes, how many of the last of those may be
        // left out, and what it gives.
        let (params, optional, result): (&[Type], usize, Type) = match text {
            "includes" | "startsWith" | "endsWith" => (&[string], 0, Type::Boolean),
            "trim" | "trimStart" | "trimEnd" | "toUpperCase" | "toLowerCase" => (&[], 0, string),
            "repeat" | "first" | "last" => (&[number], 0, string),
            "padStart" | "padEnd" => (&[number, string], 1, string),
            "replace" | "replaceAll" => (&[string, string], 0, string),
            "split" => (&[string], 0, self.array_of(string)),
            "indexOf" => (&[string, position], 1, self.optional(position)),
            "lastIndexOf" => (&[string], 0, self.optional(position)),
            "slice" => (&[position, position], 1, string),
            "charAt" => (&[position], 0, string),
            "next" | "prev" => (&[position], 0, position),
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                return Some(self.no_string_method(name));
            }
        };
        self.library_arguments(body, id, name, params, optional, args);
        if let ("replace" | "replaceAll", [_, replacement]) = (text, args) {
            self.no_pattern_in_replacement(text, replacement.value);
        }
        Some(result)
    }

    /// Reports a call of `name` on a string, which has no such method
    /// yet or at all.
    fn no_string_method(&mut self, name: Name) -> Type {
        let text = self.tree.text(name.symbol);
        let mut diagnostic = Diagnostic::new(
            ErrorName::UnknownMember,
            format!("a string has no method `{text}`"),
            name.span,
            "not a method of a string".to_owned(),
        );
        if let "substring" | "substr" = text {
            let help = "`slice` gives a part of a string, between two positions in it";
            diagnostic = diagnostic.with_help(help.to_owned());
        }
        self.diagnostics.push(diagnostic);
        Type::Error
    }

    /// What the text that `id` joins or chooses can be, as far as
    /// `marks` go.
    fn written_text(&self, id: ExprId, marks: Marks) -> WrittenText {
        let tree = self.tree;
        match tree.expr(id) {
            Expr::String(symbol) => {
                let written = tree.text(*symbol);
                let text = literal::string(written).unwrap_or_default();
                WrittenText::piece(tree.expr_span(id), written, &text, marks)
            }
            Expr::Template { strings, values } => {
                let mut joined = WrittenText::piece(tree.expr_span(id), "", "", marks);
                for (index, piece) in strings.iter().enumerate() {
                    let written = tree.text(piece.symbol);
                    let text = literal::template_piece(written).unwrap_or_default();
                    joined = joined.then(WrittenText::piece(piece.span, written, &text, marks));
                    if let Some(&value) = values.get(index) {
                        joined = joined.then(self.written_text(value, marks));
                    }
                }
                joined
            }
            Expr::Binary {
                op: BinaryOp::Add,
                left,
                right,
            } => self
                .written_text(*left, marks)
                .then(self.written_text(*right, marks)),
            Expr::Conditional {
                then, otherwise, ..
            } => self
                .written_text(*then, marks)
                .or(self.written_text(*otherwise, marks)),
            _ => WrittenText::not_written(marks),
        }
    }

    /// Reports an escape that stands for no character. `literal` is where
    /// the literal or the template piece with the escape is written.
    pub(super) fn invalid_escape(&mut self, literal: Span, escape: &InvalidEscape) -> Type {
        let InvalidEscape { range, kind } = escape;
        let escape = Span::new(
            literal.start + range.start as u32,
            literal.start + range.end as u32,
        );
        let (label, help) = match kind {
            EscapeKind::Code => (
                "not a character",
                "after `\\x` come two hex digits, and after `\\u` four, or a code point \
                 inside `{}`; write `\\\\` for a `\\` itself",
            ),
            EscapeKind::HalfPair => (
                "one half of a character",
                "write both halves, as in `\\uD83D\\uDE00`, or the whole character, as in \
                 `\\u{1F600}`",
            ),
            EscapeKind::Digit => (
                "a digit cannot follow `\\`",
                "only `\\0` starts with a digit, and no digit comes after it; write a \
                 character by its number as in `\\x07`, and `\\\\` for a `\\` itself",
            ),
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::InvalidEscape,
                "this escape stands for no character".to_owned(),
                escape,
                label.to_owned(),
            )
            .with_help(help.to_owned()),
        );
        Type::Error
    }

    /// Whether `+` between these two types joins them into a string.
    // types #strings
    pub(super) fn joins(both: (Type, Type)) -> bool {
        let is_text = |ty| matches!(ty, Type::String | Type::StringSet(_));
        is_text(both.0) || is_text(both.1)
    }

    /// The type of the string that `parts` are joined into, with an error
    /// for each part that has no text. `place` is what joins them, as a
    /// message names it.
    // types #strings
    pub(super) fn joined(&mut self, place: &str, parts: &[Side]) -> Type {
        let mut ty = Type::String;
        for &(id, part) in parts {
            let part = self.resolve(part);
            let has_text = !matches!(
                part,
                Type::Object(_)
                    | Type::Optional(_)
                    | Type::Null
                    | Type::StringPos
                    | Type::Channel(_)
                    | Type::Shared(_)
                    | Type::Weak(_)
            );
            if has_text && !self.holds_object(part) {
                continue;
            }
            let described = self.described(part);
            let mut diagnostic = Diagnostic::new(
                ErrorName::InvalidOperand,
                format!("{place} takes a string, a number or a `boolean`, and this is {described}"),
                self.tree.expr_span(id),
                format!("this is {described}"),
            );
            // types #optional
            if let Type::Optional(_) = part {
                let help =
                    "`??` gives a value to use in place of `null`, as in `name ?? \"nobody\"`";
                diagnostic = diagnostic.with_help(help.to_owned());
            }
            // concurrency #starting-tasks
            if let Type::Promise(_) = part {
                diagnostic = diagnostic.with_help("`await` gives what its task gives".to_owned());
            }
            // types #union-types
            if !self.is_union_of_objects(part) {
                diagnostic = self.with_typeof_help(diagnostic, id, part, Type::String);
            }
            self.diagnostics.push(diagnostic);
            ty = Type::Error;
        }
        ty
    }

    /// Reports `target += value` where the two are joined into a string
    /// that `target` cannot hold.
    // types #strings
    pub(super) fn joined_into_other_type(&mut self, target: Side) {
        let described = self.described(target.1);
        self.diagnostics.push(Diagnostic::new(
            ErrorName::TypeMismatch,
            format!("`+=` joins the two into a `string`, and this is {described}"),
            self.tree.expr_span(target.0),
            format!("{described} cannot hold the result"),
        ));
    }
}

/// A `%d` or the like in text written in the code.
struct Format {
    span: Span,
    label: &'static str,
    /// The two characters, as in `%d`.
    format: String,
}

/// What text written in the code can be, as far as a `%d` or the like
/// goes.
struct WrittenText {
    /// The first `%d` or the like in it.
    format: Option<Format>,
    /// The first character of a `%d` or the like.
    mark: char,
    /// The second characters of a `%d` or the like that the text can start
    /// with, each with the piece that has it.
    starts: Vec<(char, Span)>,
    /// The pieces the text can end in, where that piece ends with the
    /// mark.
    marks: Vec<Span>,
    can_be_empty: bool,
}

impl WrittenText {
    /// A value that is not written out.
    fn not_written(marks: Marks) -> Self {
        Self {
            format: None,
            mark: marks.mark,
            starts: Vec::new(),
            marks: Vec::new(),
            can_be_empty: false,
        }
    }

    /// One piece at `span`: `written` as the code has it, with its
    /// escapes, and the `text` it stands for.
    fn piece(span: Span, written: &str, text: &str, marks: Marks) -> Self {
        let format = marks.first_in(text).map(|at| {
            let format = &text[at..at + 2];
            let (span, label) = match written.find(format) {
                Some(found) => {
                    let start = span.start + found as u32;
                    (Span::new(start, start + 2), "written as it is")
                }
                None => (span, "this text holds it"),
            };
            Format {
                span,
                label,
                format: format.to_owned(),
            }
        });
        let start = text.chars().next();
        let start = start.filter(|start| marks.after.contains(*start));
        Self {
            format,
            mark: marks.mark,
            starts: start.map(|start| (start, span)).into_iter().collect(),
            marks: text
                .ends_with(marks.mark)
                .then_some(span)
                .into_iter()
                .collect(),
            can_be_empty: text.is_empty(),
        }
    }

    /// This text with `next` joined to its end.
    fn then(mut self, mut next: Self) -> Self {
        let across = || {
            let (&mark, &(letter, start)) = (self.marks.first()?, next.starts.first()?);
            Some(Format {
                span: Span::new(mark.start, start.end),
                label: "joined, this text holds it",
                format: format!("{}{letter}", self.mark),
            })
        };
        let format = self.format.take().or_else(across).or(next.format.take());
        if self.can_be_empty {
            self.starts.append(&mut next.starts);
        }
        if next.can_be_empty {
            next.marks.append(&mut self.marks);
        }
        Self {
            format,
            mark: self.mark,
            starts: self.starts,
            marks: next.marks,
            can_be_empty: self.can_be_empty && next.can_be_empty,
        }
    }

    /// This text or `other`, whichever a `? :` chooses.
    fn or(mut self, mut other: Self) -> Self {
        self.starts.append(&mut other.starts);
        self.marks.append(&mut other.marks);
        Self {
            format: self.format.or(other.format),
            mark: self.mark,
            starts: self.starts,
            marks: self.marks,
            can_be_empty: self.can_be_empty || other.can_be_empty,
        }
    }
}

/// Two characters that stand for something else in text that JavaScript
/// is handed: a mark, and one of the characters that give it a meaning.
#[derive(Clone, Copy)]
struct Marks {
    mark: char,
    after: &'static str,
}

/// A `%` and a letter that says how the next argument of `console.log` is
/// written, or `%%`.
const FORMATS: Marks = Marks {
    mark: '%',
    after: "sdifjoOc%",
};

/// A `$` and what makes it stand for a part of the string that `replace`
/// is called on, or `$$`.
const PATTERNS: Marks = Marks {
    mark: '$',
    after: "$&`'",
};

impl Marks {
    /// Where the first of them starts in `text`.
    fn first_in(self, text: &str) -> Option<usize> {
        let is_one = |at: &usize| {
            let after = text[at + 1..].chars().next();
            after.is_some_and(|after| self.after.contains(after))
        };
        text.match_indices(self.mark).map(|(at, _)| at).find(is_one)
    }
}
