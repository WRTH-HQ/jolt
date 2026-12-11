//! The bugs a running program stops on, and the message each one prints.

use crate::source::{SourceFile, Span};

/// A mistake that only shows when the program runs.
// errors #errors-and-bugs-are-different-things
#[derive(Debug, Clone, Copy)]
pub(super) enum Bug {
    IntegerOverflow,
    DivisionByZero,
    FailedConversion,
    ShiftTooFar,
    NullValue,
    IndexOutOfRange,
    InvalidCount,
    InvalidPosition,
    InvalidBase,
    EmptyRace,
    ClosedChannel,
    SharedInUse,
}

impl Bug {
    /// The name in the message, which tests name in `// stops:` lines.
    fn name(self) -> &'static str {
        match self {
            Self::IntegerOverflow => "integer-overflow",
            Self::DivisionByZero => "division-by-zero",
            Self::FailedConversion => "failed-conversion",
            Self::ShiftTooFar => "shift-too-far",
            Self::NullValue => "null-value",
            Self::IndexOutOfRange => "index-out-of-range",
            Self::InvalidCount => "invalid-count",
            Self::InvalidPosition => "invalid-position",
            Self::InvalidBase => "invalid-base",
            Self::EmptyRace => "empty-race",
            Self::ClosedChannel => "closed-channel",
            Self::SharedInUse => "shared-in-use",
        }
    }

    /// The whole message for this bug at `span`. `what` says what went
    /// wrong there.
    pub fn message(self, source: &SourceFile, span: Span, what: &str) -> String {
        let position = source.position(span.start);
        format!(
            "bug[{}]: {what}\n --> {}:{}:{}\n",
            self.name(),
            source.path(),
            position.line,
            position.column
        )
    }
}
