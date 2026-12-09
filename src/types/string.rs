//! The rules for strings: their literals, template strings, and joining
//! with `+`.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::literal::{self, EscapeKind, InvalidEscape};
use crate::source::Span;
use crate::syntax::{Expr, ExprId, Name};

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
    // projects #the-program-entry
    pub(super) fn no_format_in_log(&mut self, first: ExprId) {
        let pieces: Vec<(Span, &str, Result<String, InvalidEscape>)> = match self.tree.expr(first) {
            Expr::String(symbol) => {
                let written = self.tree.text(*symbol);
                vec![(
                    self.tree.expr_span(first),
                    written,
                    literal::string(written),
                )]
            }
            Expr::Template { strings, .. } => {
                let piece = |piece: &Name| {
                    let written = self.tree.text(piece.symbol);
                    (piece.span, written, literal::template_piece(written))
                };
                strings.iter().map(piece).collect()
            }
            _ => return,
        };
        for (span, written, text) in pieces {
            let text = text.unwrap_or_default();
            let Some(format) = format_in(&text) else {
                continue;
            };
            let (span, label) = match written.find(format) {
                Some(at) => {
                    let start = span.start + at as u32;
                    (Span::new(start, start + 2), "written as it is")
                }
                None => (span, "this text holds it"),
            };
            let help = if format == "%%" {
                "write one `%`: `console.log` writes each `%` of the text"
            } else {
                "put the value in the text with `${}`, between backticks: `${count} items`"
            };
            let diagnostic = Diagnostic::new(
                ErrorName::FormatInLog,
                format!(
                    "`console.log` writes `{format}` as it is, and no argument takes its place"
                ),
                span,
                label.to_owned(),
            );
            self.diagnostics.push(diagnostic.with_help(help.to_owned()));
            return;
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

/// The first `%d` or the like in `text`: a `%` and a letter that says how
/// the next argument is written, or `%%`.
fn format_in(text: &str) -> Option<&str> {
    let is_format = |at: &usize| {
        let after = text.as_bytes().get(at + 1);
        after.is_some_and(|after| b"sdifjoOc%".contains(after))
    };
    let at = text.match_indices('%').map(|(at, _)| at).find(is_format)?;
    Some(&text[at..at + 2])
}
