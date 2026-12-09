//! The tokens the lexer produces.

use crate::source::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Token {
    pub kind: TokenKind,
    pub span: Span,
    /// A line break sits between the previous token and this one.
    pub newline_before: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Ident,
    Keyword(Keyword),
    Number,
    String,
    Template(TemplatePart),
    Punct(Punct),
    Eof,
}

/// Which piece of a template literal a token is. The token's text includes
/// its delimiters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TemplatePart {
    /// `` `text` ``
    Whole,
    /// `` `text${ ``
    Head,
    /// `}text${`
    Middle,
    /// `` }text` ``
    Tail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keyword {
    Await,
    Break,
    Case,
    Catch,
    Class,
    Const,
    Continue,
    Default,
    Do,
    Else,
    Enum,
    Export,
    Extends,
    False,
    For,
    Function,
    If,
    Import,
    Instanceof,
    Let,
    New,
    Null,
    Return,
    Switch,
    This,
    True,
    Try,
    Typeof,
    Unsafe,
    While,
}

/// Every keyword with its spelling.
pub(crate) const KEYWORDS: &[(&str, Keyword)] = &[
    ("await", Keyword::Await),
    ("break", Keyword::Break),
    ("case", Keyword::Case),
    ("catch", Keyword::Catch),
    ("class", Keyword::Class),
    ("const", Keyword::Const),
    ("continue", Keyword::Continue),
    ("default", Keyword::Default),
    ("do", Keyword::Do),
    ("else", Keyword::Else),
    ("enum", Keyword::Enum),
    ("export", Keyword::Export),
    ("extends", Keyword::Extends),
    ("false", Keyword::False),
    ("for", Keyword::For),
    ("function", Keyword::Function),
    ("if", Keyword::If),
    ("import", Keyword::Import),
    ("instanceof", Keyword::Instanceof),
    ("let", Keyword::Let),
    ("new", Keyword::New),
    ("null", Keyword::Null),
    ("return", Keyword::Return),
    ("switch", Keyword::Switch),
    ("this", Keyword::This),
    ("true", Keyword::True),
    ("try", Keyword::Try),
    ("typeof", Keyword::Typeof),
    ("unsafe", Keyword::Unsafe),
    ("while", Keyword::While),
];

impl Keyword {
    pub fn from_text(text: &str) -> Option<Self> {
        KEYWORDS
            .iter()
            .find(|(spelling, _)| *spelling == text)
            .map(|&(_, keyword)| keyword)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Punct {
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Semicolon,
    Comma,
    Dot,
    DotDotDot,
    QuestionDot,
    Question,
    QuestionQuestion,
    QuestionQuestionEq,
    Colon,
    Arrow,
    At,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    StarStar,
    PlusPlus,
    MinusMinus,
    Eq,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    StarStarEq,
    AmpAmpEq,
    PipePipeEq,
    AmpEq,
    PipeEq,
    CaretEq,
    LtLtEq,
    EqEqEq,
    NotEqEq,
    EqEq,
    NotEq,
    Lt,
    /// The lexer never joins `>` with what follows it, so that `Map<K, V[]>`
    /// and `a >> b` can both be read. The parser joins `>=`, `>>` and the
    /// rest where an operator is expected.
    Gt,
    LtEq,
    LtLt,
    AmpAmp,
    PipePipe,
    Bang,
    Amp,
    Pipe,
    Caret,
    Tilde,
}

impl Punct {
    pub fn text(self) -> &'static str {
        let entry = PUNCTUATION.iter().find(|(_, punct)| *punct == self);
        entry.map_or("", |(text, _)| text)
    }
}

/// Every punctuation token with its text, longest first among those that
/// share a prefix.
pub(crate) const PUNCTUATION: &[(&str, Punct)] = &[
    ("...", Punct::DotDotDot),
    ("??=", Punct::QuestionQuestionEq),
    ("**=", Punct::StarStarEq),
    ("&&=", Punct::AmpAmpEq),
    ("||=", Punct::PipePipeEq),
    ("<<=", Punct::LtLtEq),
    ("===", Punct::EqEqEq),
    ("!==", Punct::NotEqEq),
    ("?.", Punct::QuestionDot),
    ("??", Punct::QuestionQuestion),
    ("=>", Punct::Arrow),
    ("**", Punct::StarStar),
    ("++", Punct::PlusPlus),
    ("--", Punct::MinusMinus),
    ("+=", Punct::PlusEq),
    ("-=", Punct::MinusEq),
    ("*=", Punct::StarEq),
    ("/=", Punct::SlashEq),
    ("%=", Punct::PercentEq),
    ("&=", Punct::AmpEq),
    ("|=", Punct::PipeEq),
    ("^=", Punct::CaretEq),
    ("==", Punct::EqEq),
    ("!=", Punct::NotEq),
    ("<=", Punct::LtEq),
    ("<<", Punct::LtLt),
    ("&&", Punct::AmpAmp),
    ("||", Punct::PipePipe),
    ("{", Punct::LBrace),
    ("}", Punct::RBrace),
    ("(", Punct::LParen),
    (")", Punct::RParen),
    ("[", Punct::LBracket),
    ("]", Punct::RBracket),
    (";", Punct::Semicolon),
    (",", Punct::Comma),
    (".", Punct::Dot),
    ("?", Punct::Question),
    (":", Punct::Colon),
    ("@", Punct::At),
    ("+", Punct::Plus),
    ("-", Punct::Minus),
    ("*", Punct::Star),
    ("/", Punct::Slash),
    ("%", Punct::Percent),
    ("=", Punct::Eq),
    ("<", Punct::Lt),
    (">", Punct::Gt),
    ("!", Punct::Bang),
    ("&", Punct::Amp),
    ("|", Punct::Pipe),
    ("^", Punct::Caret),
    ("~", Punct::Tilde),
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::KEYWORDS;

    // The editor grammar holds a second list of the keywords, which nothing
    // else keeps the same as this one.
    #[test]
    fn editor_grammar_names_every_keyword() {
        let grammar = include_str!("../editors/vscode/syntaxes/jolt.tmLanguage.json");
        // A word boundary is written `\\b`, whose `b` would join the word after it.
        let grammar = grammar.replace(r"\\b", " ");
        let words: HashSet<&str> = grammar
            .split(|character: char| !character.is_ascii_alphabetic())
            .collect();
        for (spelling, _) in KEYWORDS {
            assert!(
                words.contains(spelling),
                "the editor grammar has no rule for `{spelling}`"
            );
        }
    }
}
