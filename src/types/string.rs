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
    /// The text may be joined from pieces written in the call, and each
    /// result of a `? :` is looked at as the first argument would be.
    // projects #the-program-entry
    pub(super) fn no_format_in_log(&mut self, method: &str, first: ExprId) {
        let mut pieces = Vec::new();
        self.written_text(method, first, &mut pieces);
        let mut run: Vec<WrittenText> = Vec::new();
        for piece in pieces.into_iter().chain([None]) {
            match piece {
                Some(piece) => run.push(piece),
                None => {
                    if self.format_in_run(method, &run) {
                        return;
                    }
                    run.clear();
                }
            }
        }
    }

    /// The pieces of text that `id` joins, in order, with `None` where a
    /// value that is not written out comes between them.
    fn written_text(&mut self, method: &str, id: ExprId, pieces: &mut Vec<Option<WrittenText>>) {
        match self.tree.expr(id) {
            Expr::String(symbol) => {
                let written = self.tree.text(*symbol).to_owned();
                let text = literal::string(&written).unwrap_or_default();
                let span = self.tree.expr_span(id);
                pieces.push(Some(WrittenText {
                    span,
                    written,
                    text,
                }));
            }
            Expr::Template { strings, values } => {
                let (strings, values) = (strings.clone(), values.clone());
                for (index, piece) in strings.iter().enumerate() {
                    let written = self.tree.text(piece.symbol).to_owned();
                    let text = literal::template_piece(&written).unwrap_or_default();
                    pieces.push(Some(WrittenText {
                        span: piece.span,
                        written,
                        text,
                    }));
                    if let Some(&value) = values.get(index) {
                        self.written_text(method, value, pieces);
                    }
                }
            }
            Expr::Binary {
                op: BinaryOp::Add,
                left,
                right,
            } => {
                let (left, right) = (*left, *right);
                self.written_text(method, left, pieces);
                self.written_text(method, right, pieces);
            }
            Expr::Conditional {
                then, otherwise, ..
            } => {
                let (then, otherwise) = (*then, *otherwise);
                self.no_format_in_log(method, then);
                self.no_format_in_log(method, otherwise);
                pieces.push(None);
            }
            _ => pieces.push(None),
        }
    }

    /// Reports the first `%d` or the like in the text that `run` joins.
    /// Returns whether there is one.
    fn format_in_run(&mut self, method: &str, run: &[WrittenText]) -> bool {
        let joined: String = run.iter().map(|piece| piece.text.as_str()).collect();
        let Some(at) = format_at(&joined) else {
            return false;
        };
        let format = &joined[at..at + 2];
        let mut before = 0;
        let mut holding = run.iter();
        let first = loop {
            let piece = holding.next().expect("the text was found in a piece");
            if at < before + piece.text.len() {
                break piece;
            }
            before += piece.text.len();
        };
        let whole = at + 2 <= before + first.text.len();
        let (span, label) = match first.written.find(format) {
            Some(found) if whole => {
                let start = first.span.start + found as u32;
                (Span::new(start, start + 2), "written as it is")
            }
            _ if whole => (first.span, "this text holds it"),
            _ => {
                let next = holding.next().expect("the text goes on in the next piece");
                let span = Span::new(first.span.start, next.span.end);
                (span, "joined, this text holds it")
            }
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
        true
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

/// A piece of text written in the code.
struct WrittenText {
    span: Span,
    /// As the code has it, with its escapes.
    written: String,
    /// What it stands for.
    text: String,
}

/// Where the first `%d` or the like starts in `text`: a `%` and a letter
/// that says how the next argument is written, or `%%`.
fn format_at(text: &str) -> Option<usize> {
    let is_format = |at: &usize| {
        let after = text.as_bytes().get(at + 1);
        after.is_some_and(|after| b"sdifjoOc%".contains(after))
    };
    text.match_indices('%').map(|(at, _)| at).find(is_format)
}
