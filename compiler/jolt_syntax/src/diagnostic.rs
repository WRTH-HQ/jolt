//! Compiler messages: what is wrong, where, the other places involved, and
//! the fix.

use std::fmt::Write;
use std::sync::Arc;

use crate::source::{SourceFile, Span};

/// The fixed name of every error. Tests name an error by this text in their
/// `// error:` lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorName {
    AssignToConst,
    AwaitOutsideAsync,
    BorrowedWhileChanged,
    BreakOutsideLoop,
    BuiltInTypeName,
    ChangedByTasks,
    ClassExtends,
    CleanupCalled,
    CommentNotKept,
    AmbiguousUnion,
    ConstWithoutValue,
    ConstantFails,
    ContinueOutsideLoop,
    DefaultExport,
    DuplicateCase,
    ExportInsideBlock,
    DuplicateField,
    DuplicateName,
    FormatInLog,
    PatternInReplacement,
    IndexSignature,
    IndexedAccessType,
    InvalidAttribute,
    InvalidCharacter,
    InvalidCleanup,
    InvalidConversion,
    InvalidEscape,
    InvalidExtern,
    InvalidMain,
    InvalidNumber,
    InvalidOperand,
    LooseEquality,
    LiteralOutOfRange,
    MayBeNull,
    MissingField,
    MissingCase,
    MissingReturn,
    MixedResult,
    ModuleLevelLet,
    MovedOutOfBorrow,
    MovedWhileBorrowed,
    KeyChanged,
    ImportCycle,
    UnknownModule,
    PermissionDenied,
    NestedTooDeep,
    NeverNull,
    NoMain,
    NoValue,
    NotACondition,
    NotAFunction,
    NotAssignable,
    NotBuiltYet,
    NotImplemented,
    NullNeedsType,
    OptionalBeforeColon,
    OptionalTwice,
    ParameterNeedsType,
    PassedTwice,
    PrivateMember,
    ReadonlyField,
    RecursiveType,
    ResultTypeNeeded,
    RuntimeRequired,
    TopLevelStatement,
    TryOutsideResult,
    TryWithCatch,
    TypeArguments,
    TypeMismatch,
    UnexpectedToken,
    UnknownMember,
    UnknownName,
    UnknownType,
    UnsafeRequired,
    UnterminatedComment,
    UnterminatedString,
    UnterminatedTemplate,
    UnusedPromise,
    VariableNeedsType,
    ViewOfUnnamedArray,
    ViewOutlivesArray,
    UnusedResult,
    UsedAfterMove,
    UsedBeforeAssigned,
    UsedWhileBorrowed,
    UsedBeforeDeclared,
    WrongArgumentCount,
}

impl ErrorName {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AssignToConst => "assign-to-const",
            Self::AwaitOutsideAsync => "await-outside-async",
            Self::BorrowedWhileChanged => "borrowed-while-changed",
            Self::BreakOutsideLoop => "break-outside-loop",
            Self::BuiltInTypeName => "built-in-type-name",
            Self::ChangedByTasks => "changed-by-tasks",
            Self::ClassExtends => "class-extends",
            Self::CleanupCalled => "cleanup-called",
            Self::CommentNotKept => "comment-not-kept",
            Self::AmbiguousUnion => "ambiguous-union",
            Self::ConstWithoutValue => "const-without-value",
            Self::ConstantFails => "constant-fails",
            Self::ContinueOutsideLoop => "continue-outside-loop",
            Self::DefaultExport => "default-export",
            Self::DuplicateCase => "duplicate-case",
            Self::ExportInsideBlock => "export-inside-block",
            Self::DuplicateField => "duplicate-field",
            Self::DuplicateName => "duplicate-name",
            Self::FormatInLog => "format-in-log",
            Self::PatternInReplacement => "pattern-in-replacement",
            Self::IndexSignature => "index-signature",
            Self::IndexedAccessType => "indexed-access-type",
            Self::InvalidAttribute => "invalid-attribute",
            Self::InvalidCharacter => "invalid-character",
            Self::InvalidCleanup => "invalid-cleanup",
            Self::InvalidConversion => "invalid-conversion",
            Self::InvalidEscape => "invalid-escape",
            Self::InvalidExtern => "invalid-extern",
            Self::InvalidMain => "invalid-main",
            Self::InvalidNumber => "invalid-number",
            Self::InvalidOperand => "invalid-operand",
            Self::LooseEquality => "loose-equality",
            Self::LiteralOutOfRange => "literal-out-of-range",
            Self::MayBeNull => "may-be-null",
            Self::MissingField => "missing-field",
            Self::MissingCase => "missing-case",
            Self::MissingReturn => "missing-return",
            Self::MixedResult => "mixed-result",
            Self::MovedOutOfBorrow => "moved-out-of-borrow",
            Self::MovedWhileBorrowed => "moved-while-borrowed",
            Self::KeyChanged => "key-changed",
            Self::ImportCycle => "import-cycle",
            Self::UnknownModule => "unknown-module",
            Self::PermissionDenied => "permission-denied",
            Self::ModuleLevelLet => "module-level-let",
            Self::NestedTooDeep => "nested-too-deep",
            Self::NeverNull => "never-null",
            Self::NoMain => "no-main",
            Self::NoValue => "no-value",
            Self::NotACondition => "not-a-condition",
            Self::NotAFunction => "not-a-function",
            Self::NotAssignable => "not-assignable",
            Self::NotBuiltYet => "not-built-yet",
            Self::NotImplemented => "not-implemented",
            Self::NullNeedsType => "null-needs-type",
            Self::OptionalBeforeColon => "optional-before-colon",
            Self::OptionalTwice => "optional-twice",
            Self::PassedTwice => "passed-twice",
            Self::ParameterNeedsType => "parameter-needs-type",
            Self::PrivateMember => "private-member",
            Self::ReadonlyField => "readonly-field",
            Self::RecursiveType => "recursive-type",
            Self::ResultTypeNeeded => "result-type-needed",
            Self::RuntimeRequired => "runtime-required",
            Self::TopLevelStatement => "top-level-statement",
            Self::TryOutsideResult => "try-outside-result",
            Self::TryWithCatch => "try-with-catch",
            Self::TypeArguments => "type-arguments",
            Self::TypeMismatch => "type-mismatch",
            Self::UnexpectedToken => "unexpected-token",
            Self::UnknownMember => "unknown-member",
            Self::UnknownName => "unknown-name",
            Self::UnknownType => "unknown-type",
            Self::UnsafeRequired => "unsafe-required",
            Self::UnterminatedComment => "unterminated-comment",
            Self::UnterminatedString => "unterminated-string",
            Self::UnterminatedTemplate => "unterminated-template",
            Self::UnusedPromise => "unused-promise",
            Self::VariableNeedsType => "variable-needs-type",
            Self::ViewOfUnnamedArray => "view-of-unnamed-array",
            Self::ViewOutlivesArray => "view-outlives-array",
            Self::UnusedResult => "unused-result",
            Self::UsedAfterMove => "used-after-move",
            Self::UsedWhileBorrowed => "used-while-borrowed",
            Self::UsedBeforeAssigned => "used-before-assigned",
            Self::UsedBeforeDeclared => "used-before-declared",
            Self::WrongArgumentCount => "wrong-argument-count",
        }
    }
}

/// A place in the source with the text shown under it.
#[derive(Debug, Clone)]
pub struct Label {
    pub span: Span,
    pub text: String,
}

/// A replacement of one stretch of source text.
#[derive(Debug, Clone)]
pub struct Edit {
    pub span: Span,
    pub replacement: String,
}

#[derive(Debug, Clone)]
struct Help {
    text: String,
    edits: Vec<Edit>,
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub name: ErrorName,
    message: String,
    pub primary: Label,
    secondary: Vec<Label>,
    help: Option<Help>,
    // projects #modules
    file: Option<Arc<SourceFile>>,
}

impl Diagnostic {
    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn help_text(&self) -> Option<&str> {
        self.help.as_ref().map(|h| h.text.as_str())
    }

    pub fn fix_edits(&self) -> Option<(&str, &[Edit])> {
        self.help
            .as_ref()
            .filter(|h| !h.edits.is_empty())
            .map(|h| (h.text.as_str(), h.edits.as_slice()))
    }

    pub fn file(&self) -> Option<&SourceFile> {
        self.file.as_deref()
    }

    /// This diagnostic for a reader who has the text up to `end` alone:
    /// without the places it shows after that, and at `end` itself when
    /// it reports one of them.
    pub fn within(mut self, end: u32) -> Self {
        self.secondary.retain(|label| label.span.start < end);
        if self.primary.span.start >= end {
            self.primary.span = Span::new(end, end);
            // A fix is a change to the text the diagnostic was found in.
            if let Some(help) = &mut self.help {
                help.edits.clear();
            }
        }
        self
    }

    /// This diagnostic as one of `file`, another file of the program,
    /// whose text was read from `start` up to `end` of the text that was
    /// checked as a whole: its places are places in that file, and the
    /// ones it shows in other files are left out.
    pub fn in_file(mut self, file: Arc<SourceFile>, start: u32, end: u32) -> Self {
        let inside = |span: Span| span.start >= start && span.end <= end;
        let moved = |span: Span| Span::new(span.start - start, span.end - start);
        self.primary.span = moved(self.primary.span);
        self.secondary.retain(|label| inside(label.span));
        for label in &mut self.secondary {
            label.span = moved(label.span);
        }
        if let Some(help) = &mut self.help {
            help.edits.retain(|edit| inside(edit.span));
            for edit in &mut help.edits {
                edit.span = moved(edit.span);
            }
        }
        self.file = Some(file);
        self
    }

    /// This diagnostic as one of `file`, another file of the program
    /// that was read on its own: its places are places in that file
    /// already.
    pub fn of_file(mut self, file: Arc<SourceFile>) -> Self {
        self.file = Some(file);
        self
    }

    pub fn new(name: ErrorName, message: String, span: Span, label: String) -> Self {
        Self {
            name,
            message,
            primary: Label { span, text: label },
            secondary: Vec::new(),
            help: None,
            file: None,
        }
    }

    /// Valid code that this version of the compiler does not compile.
    /// `what` finishes "the compiler does not handle".
    pub fn not_built(span: Span, what: &str) -> Self {
        Self::new(
            ErrorName::NotBuiltYet,
            format!("the compiler does not handle {what} yet"),
            span,
            "not compiled by this version of `jolt`".to_owned(),
        )
    }

    /// Whether this reports what `other` reports, at the same place.
    pub fn repeats(&self, other: &Self) -> bool {
        self.name == other.name
            && self.message == other.message
            && self.primary.span == other.primary.span
    }

    /// Whether this is an error of the kind of `other`, at the same
    /// place.
    pub fn is_at_place_of(&self, other: &Self) -> bool {
        self.name == other.name && self.primary.span == other.primary.span
    }

    /// Adds another place the message shows.
    pub fn with_secondary(mut self, span: Span, text: String) -> Self {
        self.secondary.push(Label { span, text });
        self
    }

    pub fn with_help(mut self, text: String) -> Self {
        self.help = Some(Help {
            text,
            edits: Vec::new(),
        });
        self
    }

    /// Adds help that shows the source line as it reads after `edits`.
    pub fn with_fix(mut self, text: String, edits: Vec<Edit>) -> Self {
        self.help = Some(Help { text, edits });
        self
    }

    pub fn render(&self, source: &SourceFile) -> String {
        let source = self.file.as_deref().unwrap_or(source);
        let start = source.position(self.primary.span.start);
        let mut labels: Vec<(&Label, char)> = vec![(&self.primary, '^')];
        for label in &self.secondary {
            labels.push((label, '-'));
        }
        labels.sort_by_key(|(label, _)| label.span.start);

        let last_line = labels
            .iter()
            .map(|(label, _)| source.position(label.span.start).line)
            .max()
            .unwrap_or(start.line);
        let width = last_line.to_string().len();
        let gutter = " ".repeat(width);

        let mut out = String::new();
        let _ = writeln!(out, "error[{}]: {}", self.name.as_str(), self.message);
        let _ = writeln!(
            out,
            "{gutter}--> {}:{}:{}",
            source.path(),
            start.line,
            start.column
        );
        let _ = writeln!(out, "{gutter} |");
        let mut shown_line = 0;
        for (label, mark) in labels {
            let position = source.position(label.span.start);
            if position.line != shown_line {
                if shown_line != 0 && position.line > shown_line + 1 {
                    let _ = writeln!(out, "{gutter}...");
                }
                let text = source.line_text(position.line);
                let _ = writeln!(out, "{:>width$} | {}", position.line, expand_tabs(text));
                shown_line = position.line;
            }
            let underline = underline(source, label.span, position.line, mark);
            let _ = writeln!(out, "{gutter} | {underline} {}", label.text);
        }
        if let Some(help) = &self.help {
            let _ = writeln!(out, "{gutter} |");
            let _ = writeln!(out, "help: {}", help.text);
            if let Some((line, text)) = apply_edits(source, &help.edits) {
                let _ = writeln!(out, "{gutter} |");
                let _ = writeln!(out, "{line:>width$} | {}", expand_tabs(&text));
            }
        }
        out
    }
}

fn expand_tabs(text: &str) -> String {
    text.replace('\t', "    ")
}

fn underline(source: &SourceFile, span: Span, line: usize, mark: char) -> String {
    let line_text = source.line_text(line);
    let line_start = span.start as usize - byte_column(source, span.start);
    let from = span.start as usize - line_start;
    let to = (span.end as usize - line_start).clamp(from, line_text.len());
    let indent = expand_tabs(&line_text[..from]).chars().count();
    let length = expand_tabs(&line_text[from..to]).chars().count().max(1);
    format!("{}{}", " ".repeat(indent), mark.to_string().repeat(length))
}

fn byte_column(source: &SourceFile, offset: u32) -> usize {
    let before = &source.text()[..offset as usize];
    match before.rfind('\n') {
        Some(newline) => before.len() - newline - 1,
        None => before.len(),
    }
}

/// The line the edits are on, with the edits applied. `None` when there are
/// no edits or they do not all sit on one line.
fn apply_edits(source: &SourceFile, edits: &[Edit]) -> Option<(usize, String)> {
    let first = edits.first()?;
    let line = source.position(first.span.start).line;
    let line_text = source.line_text(line);
    let line_start = first.span.start as usize - byte_column(source, first.span.start);
    let line_end = line_start + line_text.len();

    let mut ordered: Vec<&Edit> = edits.iter().collect();
    ordered.sort_by_key(|edit| edit.span.start);
    let mut result = String::new();
    let mut cursor = line_start;
    for edit in ordered {
        let (start, end) = (edit.span.start as usize, edit.span.end as usize);
        if start < cursor || end > line_end {
            return None;
        }
        result.push_str(&source.text()[cursor..start]);
        result.push_str(&edit.replacement);
        cursor = end;
    }
    result.push_str(&source.text()[cursor..line_end]);
    Some((line, result))
}
