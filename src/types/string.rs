//! The rules for strings: their literals, template strings, and joining
//! with `+`.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::literal::{self, EscapeKind, InvalidEscape};
use crate::source::Span;
use crate::syntax::{BinaryOp, Expr, ExprId, Name};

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
        }) = self.written_text(first).format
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

    /// What the text that `id` joins or chooses can be.
    fn written_text(&self, id: ExprId) -> WrittenText {
        let tree = self.tree;
        match tree.expr(id) {
            Expr::String(symbol) => {
                let written = tree.text(*symbol);
                let text = literal::string(written).unwrap_or_default();
                WrittenText::piece(tree.expr_span(id), written, &text)
            }
            Expr::Template { strings, values } => {
                let mut joined = WrittenText::piece(tree.expr_span(id), "", "");
                for (index, piece) in strings.iter().enumerate() {
                    let written = tree.text(piece.symbol);
                    let text = literal::template_piece(written).unwrap_or_default();
                    joined = joined.then(WrittenText::piece(piece.span, written, &text));
                    if let Some(&value) = values.get(index) {
                        joined = joined.then(self.written_text(value));
                    }
                }
                joined
            }
            Expr::Binary {
                op: BinaryOp::Add,
                left,
                right,
            } => self.written_text(*left).then(self.written_text(*right)),
            Expr::Conditional {
                then, otherwise, ..
            } => self.written_text(*then).or(self.written_text(*otherwise)),
            _ => WrittenText::default(),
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
            let has_text = !matches!(part, Type::Object(_) | Type::Optional(_) | Type::Null);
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
/// goes. The default is a value that is not written out.
#[derive(Default)]
struct WrittenText {
    /// The first `%d` or the like in it.
    format: Option<Format>,
    /// The second characters of a `%d` or the like that the text can start
    /// with, each with the piece that has it.
    starts: Vec<(char, Span)>,
    /// The pieces the text can end in, where that piece ends with a `%`.
    percents: Vec<Span>,
    can_be_empty: bool,
}

impl WrittenText {
    /// One piece at `span`: `written` as the code has it, with its
    /// escapes, and the `text` it stands for.
    fn piece(span: Span, written: &str, text: &str) -> Self {
        let format = format_at(text).map(|at| {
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
        let start = text.chars().next().filter(|start| LETTERS.contains(*start));
        Self {
            format,
            starts: start.map(|start| (start, span)).into_iter().collect(),
            percents: text.ends_with('%').then_some(span).into_iter().collect(),
            can_be_empty: text.is_empty(),
        }
    }

    /// This text with `next` joined to its end.
    fn then(mut self, mut next: Self) -> Self {
        let across = || {
            let (&percent, &(letter, start)) = (self.percents.first()?, next.starts.first()?);
            Some(Format {
                span: Span::new(percent.start, start.end),
                label: "joined, this text holds it",
                format: format!("%{letter}"),
            })
        };
        let format = self.format.take().or_else(across).or(next.format.take());
        if self.can_be_empty {
            self.starts.append(&mut next.starts);
        }
        if next.can_be_empty {
            next.percents.append(&mut self.percents);
        }
        Self {
            format,
            starts: self.starts,
            percents: next.percents,
            can_be_empty: self.can_be_empty && next.can_be_empty,
        }
    }

    /// This text or `other`, whichever a `? :` chooses.
    fn or(mut self, mut other: Self) -> Self {
        self.starts.append(&mut other.starts);
        self.percents.append(&mut other.percents);
        Self {
            format: self.format.or(other.format),
            starts: self.starts,
            percents: self.percents,
            can_be_empty: self.can_be_empty || other.can_be_empty,
        }
    }
}

/// The characters that make a `%` say how the next argument is written,
/// and the `%` of `%%`.
const LETTERS: &str = "sdifjoOc%";

/// Where the first `%d` or the like starts in `text`: a `%` and a letter
/// that says how the next argument is written, or `%%`.
fn format_at(text: &str) -> Option<usize> {
    let is_format = |at: &usize| {
        let after = text[at + 1..].chars().next();
        after.is_some_and(|after| LETTERS.contains(after))
    };
    text.match_indices('%').map(|(at, _)| at).find(is_format)
}
