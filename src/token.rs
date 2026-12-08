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

impl Keyword {
    pub fn from_text(text: &str) -> Option<Self> {
        let keyword = match text {
            "await" => Self::Await,
            "break" => Self::Break,
            "case" => Self::Case,
            "catch" => Self::Catch,
            "class" => Self::Class,
            "const" => Self::Const,
            "continue" => Self::Continue,
            "default" => Self::Default,
            "do" => Self::Do,
            "else" => Self::Else,
            "enum" => Self::Enum,
            "export" => Self::Export,
            "extends" => Self::Extends,
            "false" => Self::False,
            "for" => Self::For,
            "function" => Self::Function,
            "if" => Self::If,
            "import" => Self::Import,
            "instanceof" => Self::Instanceof,
            "let" => Self::Let,
            "new" => Self::New,
            "null" => Self::Null,
            "return" => Self::Return,
            "switch" => Self::Switch,
            "this" => Self::This,
            "true" => Self::True,
            "try" => Self::Try,
            "typeof" => Self::Typeof,
            "unsafe" => Self::Unsafe,
            "while" => Self::While,
            _ => return None,
        };
        Some(keyword)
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
