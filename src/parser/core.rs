//! The parser's state and the helpers every part of the grammar uses.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::lexer;
use crate::nesting;
use crate::source::{SourceFile, Span};
use crate::syntax::{Name, Symbol, Tree, TreeLength};
use crate::token::{Keyword, Punct, Token, TokenKind};

/// What reading one source file gives.
pub struct Parsed {
    /// Holds `Error` nodes where the source could not be read.
    pub tree: Tree,
    pub diagnostics: Vec<Diagnostic>,
}

/// Reads one source file. It never fails: what is wrong with the source is
/// in `diagnostics`, in the order it appears in the file.
pub fn parse(source: &SourceFile) -> Parsed {
    let lexed = lexer::lex(source);
    let mut parser = Parser {
        source,
        tokens: lexed.tokens,
        position: 0,
        tree: Tree::default(),
        diagnostics: lexed.diagnostics,
        error_count: 0,
        recovering: false,
        depth: 0,
        stopped: false,
    };
    let root = parser.parse_file();
    parser.tree.set_root(root, lexed.comments);
    parser
        .diagnostics
        .sort_by_key(|diagnostic| diagnostic.primary.span.start);
    Parsed {
        tree: parser.tree,
        diagnostics: parser.diagnostics,
    }
}

pub(super) struct Parser<'s> {
    pub(super) source: &'s SourceFile,
    pub(super) tokens: Vec<Token>,
    pub(super) position: usize,
    pub(super) tree: Tree,
    pub(super) diagnostics: Vec<Diagnostic>,
    /// Counts every error found, including those not reported because the
    /// parser was already recovering.
    pub(super) error_count: usize,
    /// Set by an error the parser cannot read past. Errors are not reported
    /// while it is set. The statement loop clears it after skipping ahead.
    pub(super) recovering: bool,
    /// How many parts of the code, one inside another, are being read.
    depth: u32,
    /// Set where the code nests too deep. Nothing after that is read or
    /// reported.
    stopped: bool,
}

/// A point the parser can return to after trying one reading of the tokens.
pub(super) struct Checkpoint {
    position: usize,
    tree: TreeLength,
    diagnostics: usize,
    error_count: usize,
    recovering: bool,
    stopped: bool,
}

impl Parser<'_> {
    pub(super) fn peek(&self) -> Token {
        self.peek_at(0)
    }

    pub(super) fn peek_at(&self, ahead: usize) -> Token {
        let index = (self.position + ahead).min(self.tokens.len() - 1);
        self.tokens[index]
    }

    pub(super) fn bump(&mut self) -> Token {
        let token = self.peek();
        if token.kind != TokenKind::Eof {
            self.position += 1;
        }
        token
    }

    pub(super) fn at(&self, punct: Punct) -> bool {
        self.peek().kind == TokenKind::Punct(punct)
    }

    pub(super) fn at_keyword(&self, keyword: Keyword) -> bool {
        self.peek().kind == TokenKind::Keyword(keyword)
    }

    pub(super) fn at_eof(&self) -> bool {
        self.peek().kind == TokenKind::Eof
    }

    /// Whether the token `ahead` is the word `word`, where the word is not
    /// reserved: `async`, `type`, `mut` and the like.
    pub(super) fn is_word(&self, ahead: usize, word: &str) -> bool {
        let token = self.peek_at(ahead);
        token.kind == TokenKind::Ident && self.source.slice(token.span) == word
    }

    pub(super) fn is_punct(&self, ahead: usize, punct: Punct) -> bool {
        self.peek_at(ahead).kind == TokenKind::Punct(punct)
    }

    pub(super) fn eat(&mut self, punct: Punct) -> bool {
        let found = self.at(punct);
        if found {
            self.bump();
        }
        found
    }

    pub(super) fn eat_keyword(&mut self, keyword: Keyword) -> bool {
        let found = self.at_keyword(keyword);
        if found {
            self.bump();
        }
        found
    }

    pub(super) fn eat_word(&mut self, word: &str) -> bool {
        let found = self.is_word(0, word);
        if found {
            self.bump();
        }
        found
    }

    pub(super) fn expect(&mut self, punct: Punct) -> bool {
        let found = self.eat(punct);
        if !found {
            self.unexpected(&format!("`{}`", punct.text()));
        }
        found
    }

    pub(super) fn start(&self) -> u32 {
        self.peek().span.start
    }

    /// The span from `start` to the end of the last token read.
    pub(super) fn span_from(&self, start: u32) -> Span {
        let end = match self.position.checked_sub(1) {
            Some(previous) => self.tokens[previous].span.end,
            None => start,
        };
        Span::new(start, end.max(start))
    }

    pub(super) fn name_from(&mut self, token: Token) -> Name {
        let symbol = self.tree.intern(self.source.slice(token.span));
        Name {
            symbol,
            span: token.span,
        }
    }

    /// Reads a name. When the next token is not one, reports an error and
    /// returns an empty name at that token.
    pub(super) fn name(&mut self, description: &str) -> Name {
        if self.peek().kind == TokenKind::Ident {
            let token = self.bump();
            self.name_from(token)
        } else {
            self.missing_name(description)
        }
    }

    /// Reads the name after a `.`, where reserved words are names too.
    pub(super) fn member_name(&mut self) -> Name {
        match self.peek().kind {
            TokenKind::Ident | TokenKind::Keyword(_) => {
                let token = self.bump();
                self.name_from(token)
            }
            _ => self.missing_name("a name"),
        }
    }

    pub(super) fn missing_name(&mut self, description: &str) -> Name {
        self.unexpected(description);
        let start = self.start();
        Name {
            symbol: self.tree.intern(""),
            span: Span::new(start, start),
        }
    }

    pub(super) fn intern_token(&mut self, token: Token) -> Symbol {
        self.tree.intern(self.source.slice(token.span))
    }

    /// Reads a string literal and returns it as written, quotes included.
    pub(super) fn string_literal(&mut self) -> Symbol {
        if self.peek().kind == TokenKind::String {
            let token = self.bump();
            self.intern_token(token)
        } else {
            self.unexpected("a string");
            self.tree.intern("")
        }
    }

    pub(super) fn describe(&self, token: Token) -> String {
        match token.kind {
            TokenKind::Eof => "the end of the file".to_owned(),
            _ => format!("`{}`", self.source.slice(token.span)),
        }
    }

    /// Reports an error the parser can read past.
    pub(super) fn report(&mut self, diagnostic: Diagnostic) {
        self.error_count += 1;
        if !self.recovering && !self.stopped {
            self.diagnostics.push(diagnostic);
        }
    }

    /// Reports an error that leaves the rest of the statement unreadable.
    pub(super) fn fail(&mut self, diagnostic: Diagnostic) {
        self.report(diagnostic);
        self.recovering = true;
    }

    pub(super) fn unexpected(&mut self, expected: &str) {
        let token = self.peek();
        let found = self.describe(token);
        self.fail(Diagnostic::new(
            ErrorName::UnexpectedToken,
            format!("expected {expected}, found {found}"),
            token.span,
            format!("expected {expected}"),
        ));
    }

    /// Reads a part of the code that sits inside the part being read.
    pub(super) fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.depth;
        self.deepen();
        let part = read(self);
        self.depth = outer;
        part
    }

    /// Counts one more level for the part being read, as each operator of a
    /// chain adds one. The level ends with the `nested` part around it.
    // projects #commands
    pub(super) fn deepen(&mut self) {
        self.depth += 1;
        if self.depth <= nesting::DEEPEST || self.stopped {
            return;
        }
        let here = self.peek().span;
        self.fail(
            Diagnostic::new(
                ErrorName::NestedTooDeep,
                "the code is nested too deep here".to_owned(),
                here,
                "the compiler reads no deeper than this".to_owned(),
            )
            .with_help(
                "give a part of it a name of its own: a variable for a part of an \
                 expression, a function for a part of a block"
                    .to_owned(),
            ),
        );
        self.stopped = true;
        self.position = self.tokens.len() - 1;
    }

    pub(super) fn checkpoint(&mut self) -> Checkpoint {
        let checkpoint = Checkpoint {
            position: self.position,
            tree: self.tree.length(),
            diagnostics: self.diagnostics.len(),
            error_count: self.error_count,
            recovering: self.recovering,
            stopped: self.stopped,
        };
        self.recovering = false;
        checkpoint
    }

    /// Whether anything read since `checkpoint` was an error.
    pub(super) fn failed_since(&self, checkpoint: &Checkpoint) -> bool {
        self.error_count > checkpoint.error_count
    }

    pub(super) fn rewind(&mut self, checkpoint: Checkpoint) {
        self.position = checkpoint.position;
        self.tree.truncate(checkpoint.tree);
        self.diagnostics.truncate(checkpoint.diagnostics);
        self.error_count = checkpoint.error_count;
        self.recovering = checkpoint.recovering;
        self.stopped = checkpoint.stopped;
    }

    /// Keeps what was read since `checkpoint`.
    pub(super) fn commit(&mut self, checkpoint: Checkpoint) {
        self.recovering |= checkpoint.recovering;
    }

    /// How many tokens ahead the bracket that closes the one at token
    /// `ahead` is. `None` when the brackets in between do not pair up.
    pub(super) fn closing_bracket(&self, ahead: usize) -> Option<usize> {
        let mut open = Vec::new();
        let mut index = ahead;
        loop {
            match self.peek_at(index).kind {
                TokenKind::Punct(Punct::LParen) => open.push(Punct::RParen),
                TokenKind::Punct(Punct::LBracket) => open.push(Punct::RBracket),
                TokenKind::Punct(Punct::LBrace) => open.push(Punct::RBrace),
                TokenKind::Punct(close @ (Punct::RParen | Punct::RBracket | Punct::RBrace)) => {
                    if open.pop() != Some(close) {
                        return None;
                    }
                    if open.is_empty() {
                        return Some(index);
                    }
                }
                TokenKind::Eof => return None,
                _ => {}
            }
            index += 1;
        }
    }

    /// The token index of the bracket that closes the one the parser is at.
    pub(super) fn closer(&self) -> Option<usize> {
        self.closing_bracket(0).map(|ahead| self.position + ahead)
    }

    /// After an error inside brackets, moves to just past the closing
    /// bracket, so that recovery carries on from outside them.
    pub(super) fn skip_past(&mut self, closer: Option<usize>) {
        if let Some(closer) = closer
            && self.recovering
            && self.position <= closer
        {
            self.position = closer + 1;
        }
    }

    /// Reads `open item, item close`. A comma may follow the last item.
    pub(super) fn delimited<T>(
        &mut self,
        open: Punct,
        close: Punct,
        mut item: impl FnMut(&mut Self) -> T,
    ) -> Vec<T> {
        let closer = self.closer();
        let mut items = Vec::new();
        if !self.expect(open) {
            return items;
        }
        while !self.at(close) && !self.at_eof() {
            items.push(item(self));
            if self.recovering || !self.eat(Punct::Comma) {
                break;
            }
        }
        if !self.recovering && !self.eat(close) {
            self.unexpected(&format!("`,` or `{}`", close.text()));
        }
        self.skip_past(closer);
        items
    }
}
