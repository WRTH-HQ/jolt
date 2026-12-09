//! The types the checker gives to expressions.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Number,
    Boolean,
    String,
    /// What a call gives when the function returns nothing.
    Void,
    /// The type of something that already has an error. It fits everywhere,
    /// so one mistake is reported once.
    Error,
}

impl Type {
    /// The type as a message names it: "a `number`".
    pub(super) fn described(self) -> &'static str {
        match self {
            Self::Number => "a `number`",
            Self::Boolean => "a `boolean`",
            Self::String => "a `string`",
            Self::Void => "nothing",
            Self::Error => "unknown",
        }
    }

    pub(super) fn fits(self, expected: Type) -> bool {
        self == expected || self == Self::Error || expected == Self::Error
    }
}
