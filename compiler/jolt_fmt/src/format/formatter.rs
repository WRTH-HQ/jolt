//! The formatter's state, and the comments it carries from the source into
//! the new layout.

use super::doc::{self, Doc};
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::nesting;
use jolt_syntax::parser;
use jolt_syntax::source::{SourceFile, Span};
use jolt_syntax::syntax::{Name, Symbol, Tree};

/// Why a file was not formatted.
#[derive(Debug)]
pub enum FormatError {
    Syntax(Vec<Diagnostic>),
    Comment(Box<Diagnostic>),
    // projects #commands
    TooDeep,
    ChangesMeaning,
}

/// Lays out the file's text again. The result reads as the same program and
/// holds every comment of the original.
pub fn format(source: &SourceFile) -> Result<String, FormatError> {
    nesting::with_room(|| laid_out(source))
}

fn laid_out(source: &SourceFile) -> Result<String, FormatError> {
    let parsed = parser::parse(source);
    if !parsed.diagnostics.is_empty() {
        return Err(FormatError::Syntax(parsed.diagnostics));
    }
    let mut formatter = Formatter {
        source,
        tree: &parsed.tree,
        ends_with_type: false,
        next_comment: 0,
        comment_not_kept: None,
    };
    let layout = formatter.file();
    if let Some(comment) = formatter.comment_not_kept {
        let diagnostic = Diagnostic::new(
            ErrorName::CommentNotKept,
            "the formatter cannot keep this comment where it is".to_owned(),
            comment,
            "the layout has no place for a comment here".to_owned(),
        )
        .with_help("move it to a line of its own above the statement".to_owned());
        return Err(FormatError::Comment(Box::new(diagnostic)));
    }

    let rendered = doc::render(&layout);
    let text = match rendered.trim_end() {
        "" => String::new(),
        trimmed => format!("{trimmed}\n"),
    };
    let formatted = SourceFile::new(source.path().to_owned(), text.clone())
        .ok_or(FormatError::ChangesMeaning)?;
    let reparsed = parser::parse(&formatted);
    let is_too_deep = |diagnostic: &Diagnostic| diagnostic.name == ErrorName::NestedTooDeep;
    if reparsed.diagnostics.iter().any(is_too_deep) {
        return Err(FormatError::TooDeep);
    }
    let same = reparsed.diagnostics.is_empty()
        && reparsed.tree.same_shape(&parsed.tree)
        && reparsed.tree.comments().len() == parsed.tree.comments().len();
    if same {
        Ok(text)
    } else {
        Err(FormatError::ChangesMeaning)
    }
}

pub(super) struct Formatter<'s> {
    pub(super) source: &'s SourceFile,
    pub(super) tree: &'s Tree,
    /// Whether the expression laid out last ends with the type of an `as`
    /// that no bracket closes. A `|` or `<` after it would be read as part
    /// of that type.
    pub(super) ends_with_type: bool,
    next_comment: usize,
    comment_not_kept: Option<Span>,
}

impl<'s> Formatter<'s> {
    fn file(&mut self) -> Doc {
        let tree = self.tree;
        let whole = Span::new(0, self.source.text().len() as u32);
        let lines = self.lines(
            tree.root(),
            whole,
            |formatter, &statement| formatter.tree.stmt_span(statement),
            |formatter, &statement| formatter.statement(statement),
        );
        doc::concat(lines)
    }

    pub(super) fn line_of(&self, offset: u32) -> usize {
        self.source.position(offset).line
    }

    pub(super) fn symbol(&self, symbol: Symbol) -> Doc {
        doc::text(self.tree.text(symbol))
    }

    pub(super) fn name(&self, name: Name) -> Doc {
        self.symbol(name.symbol)
    }

    pub(super) fn find(&self, from: u32, bracket: char) -> u32 {
        let text = self.source.text();
        let comments = self.tree.comments();
        let mut next_comment = comments.partition_point(|comment| comment.end <= from);
        let mut offset = from;
        loop {
            if let Some(comment) = comments.get(next_comment)
                && comment.start <= offset
            {
                offset = comment.end;
                next_comment += 1;
                continue;
            }
            match text[offset as usize..].chars().next() {
                Some(character) if character != bracket => offset += character.len_utf8() as u32,
                _ => return offset,
            }
        }
    }

    fn pending_comment(&self) -> Option<Span> {
        self.tree.comments().get(self.next_comment).copied()
    }

    fn comment_text(&self, comment: Span) -> String {
        self.source.slice(comment).trim_end().to_owned()
    }

    pub(super) fn skip_comments_in(&mut self, span: Span) {
        self.pass_over_comments_before(span.start);
        while self
            .pending_comment()
            .is_some_and(|comment| comment.start < span.end)
        {
            self.next_comment += 1;
        }
    }

    pub(super) fn comment_before(&self, offset: u32) -> bool {
        self.pending_comment()
            .is_some_and(|comment| comment.start < offset)
    }

    pub(super) fn comment_in(&self, span: Span) -> bool {
        let comments = self.tree.comments();
        let first = comments.partition_point(|comment| comment.start < span.start);
        comments
            .get(first)
            .is_some_and(|comment| comment.start < span.end)
    }

    fn pass_over_comments_before(&mut self, offset: u32) {
        while let Some(comment) = self.pending_comment()
            && comment.start < offset
        {
            self.comment_not_kept.get_or_insert(comment);
            self.next_comment += 1;
        }
    }

    pub(super) fn comments_before(&mut self, offset: u32) -> Vec<Doc> {
        let mut parts = Vec::new();
        while let Some(comment) = self.pending_comment()
            && comment.start < offset
        {
            parts.push(Doc::Text(self.comment_text(comment)));
            parts.push(Doc::HardLine);
            self.next_comment += 1;
        }
        parts
    }

    pub(super) fn trailing_comment(&mut self, end: u32, limit: u32) -> Option<Doc> {
        let comment = self.comment_on_line_of(end, limit)?;
        self.next_comment += 1;
        Some(Doc::TrailingComment(self.comment_text(comment)))
    }

    fn inline_comment(&mut self, end: u32, limit: u32) -> Option<Doc> {
        let comment = self.comment_on_line_of(end, limit)?;
        let text = self.comment_text(comment);
        if !text.starts_with("/*") || text.contains('\n') {
            return None;
        }
        self.next_comment += 1;
        Some(Doc::Text(format!(" {text}")))
    }

    fn comment_on_line_of(&self, end: u32, limit: u32) -> Option<Span> {
        self.pending_comment().filter(|comment| {
            comment.start >= end
                && comment.start < limit
                && self.line_of(comment.start) == self.line_of(end)
        })
    }

    pub(super) fn lines<T>(
        &mut self,
        items: &'s [T],
        range: Span,
        span_of: impl Fn(&Self, &'s T) -> Span,
        mut layout: impl FnMut(&mut Self, &'s T) -> Doc,
    ) -> Vec<Doc> {
        let mut parts = Vec::new();
        let mut previous_end = None;
        let mut lower = range.start;
        for (index, item) in items.iter().enumerate() {
            let span = span_of(self, item);
            self.comment_lines(span.start, lower, &mut previous_end, &mut parts);
            self.separate(&mut parts, previous_end, span.start);
            parts.push(layout(self, item));
            self.pass_over_comments_before(span.end);
            let limit = items
                .get(index + 1)
                .map_or(range.end, |next| span_of(self, next).start);
            parts.extend(self.inline_comment(span.end, limit));
            parts.extend(self.trailing_comment(span.end, limit));
            previous_end = Some(span.end);
            lower = span.end;
        }
        self.comment_lines(range.end, lower, &mut previous_end, &mut parts);
        parts
    }

    fn comment_lines(
        &mut self,
        before: u32,
        lower: u32,
        previous_end: &mut Option<u32>,
        parts: &mut Vec<Doc>,
    ) {
        self.pass_over_comments_before(lower);
        while let Some(comment) = self.pending_comment()
            && comment.start < before
        {
            self.separate(parts, *previous_end, comment.start);
            parts.push(Doc::Text(self.comment_text(comment)));
            *previous_end = Some(comment.end);
            self.next_comment += 1;
        }
    }

    fn separate(&self, parts: &mut Vec<Doc>, previous_end: Option<u32>, next_start: u32) {
        let Some(previous_end) = previous_end else {
            return;
        };
        parts.push(Doc::HardLine);
        if self.line_of(next_start) > self.line_of(previous_end) + 1 {
            parts.push(Doc::HardLine);
        }
    }

    pub(super) fn list<T>(
        &mut self,
        items: &'s [T],
        range: Span,
        separator: &'static str,
        last_separator: bool,
        span_of: impl Fn(&Self, &'s T) -> Span,
        mut layout: impl FnMut(&mut Self, &'s T) -> Doc,
    ) -> Vec<Doc> {
        let mut parts = Vec::new();
        let mut lower = range.start;
        for (index, item) in items.iter().enumerate() {
            let span = span_of(self, item);
            self.pass_over_comments_before(lower);
            while let Some(comment) = self.pending_comment()
                && comment.start < span.start
            {
                let text = self.comment_text(comment);
                let inline = text.starts_with("/*")
                    && self.line_of(comment.start) == self.line_of(span.start);
                parts.push(Doc::Text(text));
                parts.push(if inline {
                    doc::text(" ")
                } else {
                    Doc::HardLine
                });
                self.next_comment += 1;
            }
            parts.push(layout(self, item));
            self.pass_over_comments_before(span.end);
            let next = items.get(index + 1);
            let limit = next.map_or(range.end, |next| span_of(self, next).start);
            parts.extend(self.inline_comment(span.end, limit));
            if next.is_some() {
                parts.push(doc::text(separator));
            } else if last_separator {
                parts.push(Doc::IfBroken(separator));
            }
            parts.extend(self.trailing_comment(span.end, limit));
            if next.is_some() {
                parts.push(Doc::Line);
            }
            lower = span.end;
        }
        self.pass_over_comments_before(lower);
        while let Some(comment) = self.pending_comment()
            && comment.start < range.end
        {
            if !parts.is_empty() {
                parts.push(Doc::HardLine);
            }
            parts.push(Doc::Text(self.comment_text(comment)));
            parts.push(Doc::BreakParent);
            self.next_comment += 1;
        }
        parts
    }
}
