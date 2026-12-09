//! Statements, and recovery after a statement that could not be read.

use super::core::Parser;
use crate::syntax::{
    Case, ExprId, Import, ImportName, ImportNames, Item, ItemKind, Place, Stmt, StmtId,
};
use crate::token::{Keyword, Punct, TokenKind};

impl Parser<'_> {
    pub(super) fn parse_file(&mut self) -> Vec<StmtId> {
        let mut statements = Vec::new();
        while !self.at_eof() {
            if self.at(Punct::RBrace) {
                self.unexpected("a statement");
                self.bump();
                self.recovering = false;
                continue;
            }
            statements.push(self.parse_statement_and_recover());
        }
        statements
    }

    fn parse_statement_and_recover(&mut self) -> StmtId {
        let before = self.position;
        let statement = self.parse_statement();
        if self.recovering {
            self.synchronize();
            if self.position == before {
                self.bump();
            }
        }
        statement
    }

    /// Skips to where the next statement or class member can start: past a
    /// `;`, before a `}`, or before a word that starts a line.
    pub(super) fn synchronize(&mut self) {
        let mut depth = 0u32;
        loop {
            let token = self.peek();
            match token.kind {
                TokenKind::Eof => break,
                TokenKind::Punct(Punct::Semicolon) if depth == 0 => {
                    self.bump();
                    break;
                }
                TokenKind::Punct(Punct::RBrace) if depth == 0 => break,
                TokenKind::Punct(Punct::LBrace | Punct::LParen | Punct::LBracket) => depth += 1,
                TokenKind::Punct(Punct::RBrace | Punct::RParen | Punct::RBracket) => {
                    depth = depth.saturating_sub(1);
                }
                TokenKind::Keyword(Keyword::Else | Keyword::Catch | Keyword::Instanceof) => {}
                TokenKind::Ident | TokenKind::Keyword(_) | TokenKind::Punct(Punct::At)
                    if depth == 0 && token.newline_before =>
                {
                    break;
                }
                _ => {}
            }
            self.bump();
        }
        self.recovering = false;
    }

    /// Ends a statement: a `;`, or a line break, `}` or the end of the file
    /// where the `;` would be.
    pub(super) fn finish_statement(&mut self) {
        if self.eat(Punct::Semicolon) {
            return;
        }
        let token = self.peek();
        let ends_here = token.newline_before
            || matches!(token.kind, TokenKind::Eof | TokenKind::Punct(Punct::RBrace));
        if !ends_here {
            self.unexpected("`;`");
        }
    }

    pub(super) fn parse_statement(&mut self) -> StmtId {
        self.nested(Self::parse_statement_part)
    }

    fn parse_statement_part(&mut self) -> StmtId {
        let start = self.start();
        let statement = match self.peek().kind {
            TokenKind::Punct(Punct::LBrace) => return self.parse_block(),
            TokenKind::Punct(Punct::Semicolon) => {
                self.bump();
                Stmt::Empty
            }
            TokenKind::Keyword(Keyword::If) => self.parse_if(),
            TokenKind::Keyword(Keyword::For) => self.parse_for(),
            TokenKind::Keyword(Keyword::While) => {
                self.bump();
                let condition = self.parse_condition();
                Stmt::While {
                    condition,
                    body: self.parse_statement(),
                }
            }
            TokenKind::Keyword(Keyword::Do) => self.parse_do_while(),
            TokenKind::Keyword(Keyword::Switch) => self.parse_switch(),
            TokenKind::Keyword(Keyword::Return) => {
                self.bump();
                let token = self.peek();
                let ends_here = token.newline_before
                    || matches!(
                        token.kind,
                        TokenKind::Eof | TokenKind::Punct(Punct::Semicolon | Punct::RBrace)
                    );
                let value = (!ends_here).then(|| self.parse_expression());
                self.finish_statement();
                Stmt::Return(value)
            }
            TokenKind::Keyword(Keyword::Break) => {
                self.bump();
                self.finish_statement();
                Stmt::Break
            }
            TokenKind::Keyword(Keyword::Continue) => {
                self.bump();
                self.finish_statement();
                Stmt::Continue
            }
            TokenKind::Keyword(Keyword::Import) => self.parse_import(),
            TokenKind::Keyword(Keyword::Unsafe) if self.is_punct(1, Punct::LBrace) => {
                self.bump();
                Stmt::Unsafe(self.parse_block_statements())
            }
            _ if self.at_item_start() => return self.parse_item(),
            _ => {
                let expression = self.parse_expression();
                self.finish_statement();
                Stmt::Expr(expression)
            }
        };
        self.tree.add_stmt(statement, self.span_from(start))
    }

    pub(super) fn parse_block(&mut self) -> StmtId {
        let start = self.start();
        let statements = self.parse_block_statements();
        self.tree
            .add_stmt(Stmt::Block(statements), self.span_from(start))
    }

    fn parse_block_statements(&mut self) -> Vec<StmtId> {
        let mut statements = Vec::new();
        if !self.expect(Punct::LBrace) {
            return statements;
        }
        while !self.at(Punct::RBrace) && !self.at_eof() {
            statements.push(self.parse_statement_and_recover());
        }
        self.expect(Punct::RBrace);
        statements
    }

    /// Reads `(condition)`.
    fn parse_condition(&mut self) -> ExprId {
        let closer = self.closer();
        self.expect(Punct::LParen);
        let condition = self.parse_expression();
        self.expect(Punct::RParen);
        self.skip_past(closer);
        condition
    }

    fn parse_if(&mut self) -> Stmt {
        self.bump();
        let condition = self.parse_condition();
        let then = self.parse_statement();
        let otherwise = self
            .eat_keyword(Keyword::Else)
            .then(|| self.parse_statement());
        Stmt::If {
            condition,
            then,
            otherwise,
        }
    }

    fn parse_do_while(&mut self) -> Stmt {
        self.bump();
        let body = self.parse_statement();
        if !self.eat_keyword(Keyword::While) {
            self.unexpected("`while`");
        }
        let condition = self.parse_condition();
        self.finish_statement();
        Stmt::DoWhile { body, condition }
    }

    fn parse_for(&mut self) -> Stmt {
        self.bump();
        let is_await = self.eat_keyword(Keyword::Await);
        let closer = self.closer();
        self.expect(Punct::LParen);

        let mut init = None;
        if let Some(kind) = self.variable_kind() {
            let start = self.start();
            self.bump();
            let pattern = self.parse_pattern();
            if self.eat_word("of") {
                let iterable = self.parse_expression();
                self.expect(Punct::RParen);
                self.skip_past(closer);
                let body = self.parse_statement();
                return Stmt::ForOf {
                    is_await,
                    kind,
                    pattern,
                    iterable,
                    body,
                };
            }
            let mut declarators = vec![self.parse_declarator_rest(pattern)];
            while self.eat(Punct::Comma) {
                declarators.push(self.parse_declarator());
            }
            let item = Item {
                attributes: Vec::new(),
                exported: false,
                kind: ItemKind::Variable { kind, declarators },
            };
            init = Some(
                self.tree
                    .add_stmt(Stmt::Item(Box::new(item)), self.span_from(start)),
            );
        } else if !self.at(Punct::Semicolon) {
            let start = self.start();
            let expression = self.parse_expression();
            init = Some(
                self.tree
                    .add_stmt(Stmt::Expr(expression), self.span_from(start)),
            );
        }
        self.expect(Punct::Semicolon);
        let condition = (!self.at(Punct::Semicolon)).then(|| self.parse_expression());
        self.expect(Punct::Semicolon);
        let step = (!self.at(Punct::RParen)).then(|| self.parse_expression());
        self.expect(Punct::RParen);
        self.skip_past(closer);
        let body = self.parse_statement();
        Stmt::For {
            init,
            condition,
            step,
            body,
        }
    }

    fn parse_switch(&mut self) -> Stmt {
        self.bump();
        let subject = self.parse_condition();
        let closer = self.closer();
        let mut cases = Vec::new();
        self.expect(Punct::LBrace);
        while !self.at(Punct::RBrace) && !self.at_eof() && !self.recovering {
            let start = self.start();
            let test = if self.eat_keyword(Keyword::Case) {
                Some(self.parse_expression())
            } else if self.eat_keyword(Keyword::Default) {
                None
            } else {
                self.unexpected("`case` or `default`");
                break;
            };
            self.expect(Punct::Colon);
            let mut body = Vec::new();
            while !self.at_keyword(Keyword::Case)
                && !self.at_keyword(Keyword::Default)
                && !self.at(Punct::RBrace)
                && !self.at_eof()
                && !self.recovering
            {
                body.push(self.parse_statement_and_recover());
            }
            cases.push(Case {
                place: Place(self.span_from(start)),
                test,
                body,
            });
        }
        if !self.recovering {
            self.expect(Punct::RBrace);
        }
        self.skip_past(closer);
        Stmt::Switch { subject, cases }
    }

    fn parse_import(&mut self) -> Stmt {
        self.bump();
        let names = if self.at(Punct::LBrace) {
            ImportNames::Named(self.parse_import_names())
        } else if self.eat(Punct::Star) {
            if !self.eat_word("as") {
                self.unexpected("`as`");
            }
            ImportNames::Namespace(self.name("a name"))
        } else {
            ImportNames::Default(self.name("`{`, `*` or a name"))
        };
        if !self.eat_word("from") {
            self.unexpected("`from`");
        }
        let source = self.string_literal();
        let attributes = if self.eat_word("with") {
            self.delimited(Punct::LBrace, Punct::RBrace, |parser| {
                let key = parser.name("a name");
                parser.expect(Punct::Colon);
                (key, parser.string_literal())
            })
        } else {
            Vec::new()
        };
        self.finish_statement();
        Stmt::Import(Box::new(Import {
            names,
            source,
            attributes,
        }))
    }

    /// Reads `{ a, b as c }` in an import or an export.
    pub(super) fn parse_import_names(&mut self) -> Vec<ImportName> {
        self.delimited(Punct::LBrace, Punct::RBrace, |parser| {
            let name = parser.name("a name");
            let alias = parser.eat_word("as").then(|| parser.name("a name"));
            ImportName { name, alias }
        })
    }
}
