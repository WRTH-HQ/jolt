//! Expressions, from assignment down to names and literals.

use super::core::Parser;
use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::source::Span;
use crate::syntax::{
    Argument, AssignOp, BinaryOp, CatchHandler, Expr, ExprId, Function, FunctionBody, FunctionId,
    FunctionKind, Modifiers, Param, Pattern, Place, Placed, PostfixOp, Property, PropertyName,
    TypeId, UnaryOp,
};
use crate::token::{Keyword, Punct, TemplatePart, TokenKind};

impl Parser<'_> {
    pub(super) fn parse_expression(&mut self) -> ExprId {
        self.parse_assignment()
    }

    pub(super) fn parse_assignment(&mut self) -> ExprId {
        self.nested(Self::parse_assignment_part)
    }

    fn parse_assignment_part(&mut self) -> ExprId {
        if let Some(arrow) = self.parse_arrow_if_ahead() {
            return arrow;
        }
        let start = self.start();
        let target = self.parse_conditional();
        let Some((op, length)) = self.assignment_operator() else {
            return target;
        };
        for _ in 0..length {
            self.bump();
        }
        let value = self.parse_assignment();
        self.tree
            .add_expr(Expr::Assign { op, target, value }, self.span_from(start))
    }

    fn parse_arrow_if_ahead(&mut self) -> Option<ExprId> {
        let after_async = self.peek_at(1);
        let is_async = self.is_word(0, "async")
            && !after_async.newline_before
            && matches!(
                after_async.kind,
                TokenKind::Ident | TokenKind::Punct(Punct::LParen | Punct::Lt)
            );
        let offset = usize::from(is_async);
        let start = self.start();
        let tree_start = self.tree.length();

        let one_name = self.peek_at(offset).kind == TokenKind::Ident;
        if one_name && self.is_punct(offset + 1, Punct::Arrow) {
            let function = self.parse_arrow(is_async);
            return Some(
                self.tree
                    .add_expr(Expr::Function(function), self.span_from(start)),
            );
        }
        if self.is_punct(offset, Punct::Lt) {
            let checkpoint = self.checkpoint();
            let head = self.parse_arrow_head(is_async);
            if self.failed_since(&checkpoint) {
                self.rewind(checkpoint);
                return None;
            }
            self.commit(checkpoint);
            let function = self.parse_arrow_body(head, tree_start);
            return Some(
                self.tree
                    .add_expr(Expr::Function(function), self.span_from(start)),
            );
        }
        if !self.is_punct(offset, Punct::LParen) {
            return None;
        }
        let close = self.closing_bracket(offset)?;
        if self.is_punct(close + 1, Punct::Arrow) {
            let function = self.parse_arrow(is_async);
            return Some(
                self.tree
                    .add_expr(Expr::Function(function), self.span_from(start)),
            );
        }
        if !self.is_punct(close + 1, Punct::Colon) {
            return None;
        }
        // `(a): T => a` is an arrow with a result type, and `(a) : b` can
        // also be the middle of `c ? (a) : b`. Reading up to the `=>` tells
        // them apart.
        let checkpoint = self.checkpoint();
        let head = self.parse_arrow_head(is_async);
        if self.failed_since(&checkpoint) {
            self.rewind(checkpoint);
            return None;
        }
        self.commit(checkpoint);
        let function = self.parse_arrow_body(head, tree_start);
        Some(
            self.tree
                .add_expr(Expr::Function(function), self.span_from(start)),
        )
    }

    pub(super) fn parse_arrow(&mut self, is_async: bool) -> FunctionId {
        let tree_start = self.tree.length();
        let head = self.parse_arrow_head(is_async);
        self.parse_arrow_body(head, tree_start)
    }

    fn parse_arrow_head(&mut self, is_async: bool) -> Function {
        if is_async {
            self.bump();
        }
        let type_params = if self.at(Punct::Lt) {
            self.parse_type_params()
        } else {
            Vec::new()
        };
        let params = if type_params.is_empty() && self.peek().kind == TokenKind::Ident {
            let token = self.bump();
            let name = self.name_from(token);
            let pattern = self.tree.add_pattern(Pattern::Name(name), token.span);
            vec![Param {
                modifiers: Modifiers::default(),
                mode: None,
                rest: false,
                pattern,
                ty: None,
                default: None,
            }]
        } else {
            self.parse_params()
        };
        let result = self.eat(Punct::Colon).then(|| self.parse_result_type());
        self.expect(Punct::Arrow);
        Function {
            kind: FunctionKind::Arrow,
            name: None,
            is_async,
            type_params,
            receiver: None,
            params,
            result,
            body: FunctionBody::None,
        }
    }

    fn parse_arrow_body(
        &mut self,
        mut head: Function,
        start: crate::syntax::TreeLength,
    ) -> FunctionId {
        head.body = if self.at(Punct::LBrace) {
            FunctionBody::Block(self.parse_block())
        } else {
            FunctionBody::Expr(self.parse_assignment())
        };
        self.tree.add_function_since(head, start)
    }

    fn parse_conditional(&mut self) -> ExprId {
        let start = self.start();
        let condition = self.parse_binary(0);
        if !self.eat(Punct::Question) {
            return condition;
        }
        let then = self.parse_assignment();
        self.expect(Punct::Colon);
        let otherwise = self.parse_assignment();
        let conditional = Expr::Conditional {
            condition,
            then,
            otherwise,
        };
        self.tree.add_expr(conditional, self.span_from(start))
    }

    fn parse_binary(&mut self, min_precedence: u8) -> ExprId {
        self.nested(|parser| parser.parse_binary_chain(min_precedence))
    }

    fn parse_binary_chain(&mut self, min_precedence: u8) -> ExprId {
        let start = self.start();
        let mut left = self.parse_operand();
        loop {
            let token = self.peek();
            if self.is_word(0, "as")
                && !token.newline_before
                && BinaryOp::COMPARISON >= min_precedence
            {
                self.bump();
                self.deepen();
                let ty = self.parse_type_after_as();
                left = self
                    .tree
                    .add_expr(Expr::As { value: left, ty }, self.span_from(start));
                continue;
            }
            let Some((op, length)) = self.binary_operator() else {
                return left;
            };
            if op.precedence() < min_precedence {
                return left;
            }
            if let TokenKind::Punct(loose @ (Punct::EqEq | Punct::NotEq)) = token.kind {
                self.loose_equality(loose, token.span);
            }
            for _ in 0..length {
                self.bump();
            }
            self.deepen();
            let right_precedence = if op == BinaryOp::Power {
                op.precedence()
            } else {
                op.precedence() + 1
            };
            let right = self.parse_binary(right_precedence);
            left = self
                .tree
                .add_expr(Expr::Binary { op, left, right }, self.span_from(start));
        }
    }

    fn loose_equality(&mut self, loose: Punct, span: Span) {
        let strict = if loose == Punct::EqEq { "===" } else { "!==" };
        let edits = vec![Edit {
            span,
            replacement: strict.to_owned(),
        }];
        self.report(
            Diagnostic::new(
                ErrorName::LooseEquality,
                format!("`{}` is not an operator in Jolt", loose.text()),
                span,
                format!("use `{strict}`, which compares contents"),
            )
            .with_fix(format!("write `{strict}`"), edits),
        );
    }

    fn greater_run(&self) -> (usize, bool) {
        let mut count = 1;
        while count < 3
            && self.is_punct(count, Punct::Gt)
            && self.peek_at(count - 1).span.end == self.peek_at(count).span.start
        {
            count += 1;
        }
        let equals = self.is_punct(count, Punct::Eq)
            && self.peek_at(count - 1).span.end == self.peek_at(count).span.start;
        (count, equals)
    }

    fn binary_operator(&self) -> Option<(BinaryOp, usize)> {
        let op = match self.peek().kind {
            TokenKind::Keyword(Keyword::Instanceof) => BinaryOp::Instanceof,
            TokenKind::Punct(Punct::Gt) => {
                return match self.greater_run() {
                    (1, false) => Some((BinaryOp::Greater, 1)),
                    (1, true) => Some((BinaryOp::GreaterEqual, 2)),
                    (2, false) => Some((BinaryOp::ShiftRight, 2)),
                    (3, false) => Some((BinaryOp::ShiftRightUnsigned, 3)),
                    _ => None,
                };
            }
            TokenKind::Punct(punct) => match punct {
                Punct::QuestionQuestion => BinaryOp::NullishOr,
                Punct::PipePipe => BinaryOp::Or,
                Punct::AmpAmp => BinaryOp::And,
                Punct::Pipe => BinaryOp::BitOr,
                Punct::Caret => BinaryOp::BitXor,
                Punct::Amp => BinaryOp::BitAnd,
                Punct::EqEqEq | Punct::EqEq => BinaryOp::Equal,
                Punct::NotEqEq | Punct::NotEq => BinaryOp::NotEqual,
                Punct::Lt => BinaryOp::Less,
                Punct::LtEq => BinaryOp::LessEqual,
                Punct::LtLt => BinaryOp::ShiftLeft,
                Punct::Plus => BinaryOp::Add,
                Punct::Minus => BinaryOp::Subtract,
                Punct::Star => BinaryOp::Multiply,
                Punct::Slash => BinaryOp::Divide,
                Punct::Percent => BinaryOp::Remainder,
                Punct::StarStar => BinaryOp::Power,
                _ => return None,
            },
            _ => return None,
        };
        Some((op, 1))
    }

    fn assignment_operator(&self) -> Option<(AssignOp, usize)> {
        let TokenKind::Punct(punct) = self.peek().kind else {
            return None;
        };
        let op = match punct {
            Punct::Eq => return Some((AssignOp::Assign, 1)),
            Punct::Gt => {
                return match self.greater_run() {
                    (2, true) => Some((AssignOp::Binary(BinaryOp::ShiftRight), 3)),
                    (3, true) => Some((AssignOp::Binary(BinaryOp::ShiftRightUnsigned), 4)),
                    _ => None,
                };
            }
            Punct::PlusEq => BinaryOp::Add,
            Punct::MinusEq => BinaryOp::Subtract,
            Punct::StarEq => BinaryOp::Multiply,
            Punct::SlashEq => BinaryOp::Divide,
            Punct::PercentEq => BinaryOp::Remainder,
            Punct::StarStarEq => BinaryOp::Power,
            Punct::AmpAmpEq => BinaryOp::And,
            Punct::PipePipeEq => BinaryOp::Or,
            Punct::QuestionQuestionEq => BinaryOp::NullishOr,
            Punct::AmpEq => BinaryOp::BitAnd,
            Punct::PipeEq => BinaryOp::BitOr,
            Punct::CaretEq => BinaryOp::BitXor,
            Punct::LtLtEq => BinaryOp::ShiftLeft,
            _ => return None,
        };
        Some((AssignOp::Binary(op), 1))
    }

    fn parse_operand(&mut self) -> ExprId {
        let start = self.start();
        let mut operand = self.parse_unary();
        while self.at_keyword(Keyword::Catch) {
            let catch = self.bump();
            self.deepen();
            let handler = self.parse_catch_handler();
            if let Expr::Unary {
                op: UnaryOp::Try, ..
            } = self.tree.expr(operand)
            {
                let try_start = self.tree.expr_span(operand).start;
                let try_span = Span::new(try_start, try_start + "try".len() as u32);
                self.report(
                    Diagnostic::new(
                        ErrorName::TryWithCatch,
                        "`try` and `catch` are both used on one call".to_owned(),
                        catch.span,
                        "`catch` handles the error here".to_owned(),
                    )
                    .with_secondary(try_span, "`try` passes the same error up".to_owned())
                    .with_help("keep one of them".to_owned()),
                );
            }
            operand = self.tree.add_expr(
                Expr::Catch {
                    call: operand,
                    handler,
                },
                self.span_from(start),
            );
        }
        operand
    }

    fn parse_catch_handler(&mut self) -> CatchHandler {
        if self.at(Punct::LBrace) {
            return CatchHandler::Block {
                binding: None,
                body: self.parse_block(),
            };
        }
        let binds = self.at(Punct::LParen)
            && self.peek_at(1).kind == TokenKind::Ident
            && self.is_punct(2, Punct::RParen);
        if binds && self.is_punct(3, Punct::LBrace) {
            self.bump();
            let token = self.bump();
            let binding = Some(self.name_from(token));
            self.bump();
            return CatchHandler::Block {
                binding,
                body: self.parse_block(),
            };
        }
        if binds && self.is_punct(3, Punct::Arrow) {
            return CatchHandler::Arrow(self.parse_arrow(false));
        }
        CatchHandler::Fallback(self.parse_unary())
    }

    fn names_follow(&self) -> bool {
        let next = self.peek_at(1);
        let is_name = matches!(
            next.kind,
            TokenKind::Ident | TokenKind::Keyword(Keyword::This)
        );
        is_name && !next.newline_before
    }

    fn parse_unary(&mut self) -> ExprId {
        self.nested(Self::parse_unary_part)
    }

    fn parse_unary_part(&mut self) -> ExprId {
        let start = self.start();
        let op = match self.peek().kind {
            TokenKind::Punct(Punct::Bang) => UnaryOp::Not,
            TokenKind::Punct(Punct::Minus) => UnaryOp::Negate,
            TokenKind::Punct(Punct::Plus) => UnaryOp::Plus,
            TokenKind::Punct(Punct::Tilde) => UnaryOp::BitNot,
            TokenKind::Punct(Punct::PlusPlus) => UnaryOp::Increment,
            TokenKind::Punct(Punct::MinusMinus) => UnaryOp::Decrement,
            TokenKind::Keyword(Keyword::Typeof) => UnaryOp::Typeof,
            TokenKind::Keyword(Keyword::Await) => UnaryOp::Await,
            TokenKind::Keyword(Keyword::Try) => UnaryOp::Try,
            TokenKind::Keyword(Keyword::Unsafe) => UnaryOp::Unsafe,
            // types #a-part-of-an-array-is-a-view
            // `mut` is a name anywhere but in front of another name on
            // its line.
            TokenKind::Ident if self.is_word(0, "mut") && self.names_follow() => UnaryOp::Mut,
            _ => return self.parse_postfix(),
        };
        self.bump();
        if op == UnaryOp::Unsafe && self.at(Punct::LBrace) {
            let brace = self.peek().span;
            self.fail(Diagnostic::new(
                ErrorName::UnexpectedToken,
                "`unsafe { ... }` is a block of statements and has no value".to_owned(),
                brace,
                "expected a call after `unsafe`".to_owned(),
            ));
        }
        let operand = self.parse_unary();
        self.tree
            .add_expr(Expr::Unary { op, operand }, self.span_from(start))
    }

    fn parse_postfix(&mut self) -> ExprId {
        let start = self.start();
        let operand = self.parse_call_chain();
        let token = self.peek();
        let op = match token.kind {
            TokenKind::Punct(Punct::PlusPlus) if !token.newline_before => PostfixOp::Increment,
            TokenKind::Punct(Punct::MinusMinus) if !token.newline_before => PostfixOp::Decrement,
            _ => return operand,
        };
        self.bump();
        self.tree
            .add_expr(Expr::Postfix { op, operand }, self.span_from(start))
    }

    fn parse_call_chain(&mut self) -> ExprId {
        let start = self.start();
        let mut expr = if self.at_keyword(Keyword::New) {
            self.parse_new()
        } else {
            self.parse_primary()
        };
        loop {
            let token = self.peek();
            let node = match token.kind {
                TokenKind::Punct(Punct::Dot) => {
                    self.bump();
                    Expr::Member {
                        object: expr,
                        name: self.member_name(),
                        optional: false,
                    }
                }
                TokenKind::Punct(Punct::QuestionDot) => {
                    self.bump();
                    if self.at(Punct::LParen) {
                        let args = self.parse_arguments();
                        Expr::Call {
                            callee: expr,
                            type_args: Vec::new(),
                            args,
                            optional: true,
                        }
                    } else if self.at(Punct::LBracket) {
                        Expr::Index {
                            object: expr,
                            index: self.parse_index(),
                            optional: true,
                        }
                    } else {
                        Expr::Member {
                            object: expr,
                            name: self.member_name(),
                            optional: true,
                        }
                    }
                }
                TokenKind::Punct(Punct::LBracket) => Expr::Index {
                    object: expr,
                    index: self.parse_index(),
                    optional: false,
                },
                TokenKind::Punct(Punct::LParen) => {
                    let args = self.parse_arguments();
                    Expr::Call {
                        callee: expr,
                        type_args: Vec::new(),
                        args,
                        optional: false,
                    }
                }
                TokenKind::Punct(Punct::Bang) if !token.newline_before => {
                    self.bump();
                    Expr::Postfix {
                        op: PostfixOp::NonNull,
                        operand: expr,
                    }
                }
                TokenKind::Punct(Punct::Lt) => {
                    let Some(type_args) = self.parse_call_type_args() else {
                        return expr;
                    };
                    let args = self.parse_arguments();
                    Expr::Call {
                        callee: expr,
                        type_args,
                        args,
                        optional: false,
                    }
                }
                _ => return expr,
            };
            self.deepen();
            expr = self.tree.add_expr(node, self.span_from(start));
        }
    }

    /// Reads `<T>` when it is followed by `(`, which makes it the type
    /// arguments of a call. Otherwise reads nothing: the `<` is a comparison.
    fn parse_call_type_args(&mut self) -> Option<Vec<TypeId>> {
        let checkpoint = self.checkpoint();
        let type_args = self.parse_type_args();
        if self.failed_since(&checkpoint) || !self.at(Punct::LParen) {
            self.rewind(checkpoint);
            return None;
        }
        self.commit(checkpoint);
        Some(type_args)
    }

    fn parse_index(&mut self) -> ExprId {
        let closer = self.closer();
        self.bump();
        let index = self.parse_expression();
        self.expect(Punct::RBracket);
        self.skip_past(closer);
        index
    }

    pub(super) fn parse_arguments(&mut self) -> Vec<Argument> {
        self.delimited(Punct::LParen, Punct::RParen, Self::parse_argument)
    }

    fn parse_argument(&mut self) -> Argument {
        let spread = self.eat(Punct::DotDotDot);
        Argument {
            spread,
            value: self.parse_assignment(),
        }
    }

    fn parse_new(&mut self) -> ExprId {
        let start = self.start();
        self.bump();
        let callee_start = self.start();
        let mut callee = self.parse_primary();
        while self.eat(Punct::Dot) {
            self.deepen();
            let member = Expr::Member {
                object: callee,
                name: self.member_name(),
                optional: false,
            };
            callee = self.tree.add_expr(member, self.span_from(callee_start));
        }
        let type_args = if self.at(Punct::Lt) {
            self.parse_call_type_args().unwrap_or_default()
        } else {
            Vec::new()
        };
        let args = if self.at(Punct::LParen) {
            self.parse_arguments()
        } else {
            Vec::new()
        };
        self.tree.add_expr(
            Expr::New {
                callee,
                type_args,
                args,
            },
            self.span_from(start),
        )
    }

    fn parse_primary(&mut self) -> ExprId {
        let start = self.start();
        let token = self.peek();
        let expr = match token.kind {
            TokenKind::Ident => {
                let async_function = self.is_word(0, "async")
                    && self.peek_at(1).kind == TokenKind::Keyword(Keyword::Function)
                    && !self.peek_at(1).newline_before;
                if async_function {
                    self.bump();
                    Expr::Function(self.parse_function_expression(true))
                } else {
                    self.bump();
                    Expr::Name(self.intern_token(token))
                }
            }
            TokenKind::Number => {
                self.bump();
                Expr::Number(self.intern_token(token))
            }
            TokenKind::String => {
                self.bump();
                Expr::String(self.intern_token(token))
            }
            TokenKind::Template(TemplatePart::Whole | TemplatePart::Head) => self.parse_template(),
            TokenKind::Keyword(Keyword::This) => {
                self.bump();
                Expr::This
            }
            TokenKind::Keyword(Keyword::Null) => {
                self.bump();
                Expr::Null
            }
            TokenKind::Keyword(Keyword::True) => {
                self.bump();
                Expr::Bool(true)
            }
            TokenKind::Keyword(Keyword::False) => {
                self.bump();
                Expr::Bool(false)
            }
            TokenKind::Keyword(Keyword::Function) => {
                Expr::Function(self.parse_function_expression(false))
            }
            TokenKind::Punct(Punct::LParen) => {
                let closer = self.closer();
                self.bump();
                let inner = self.parse_expression();
                self.expect(Punct::RParen);
                self.skip_past(closer);
                return inner;
            }
            TokenKind::Punct(Punct::LBracket) => {
                let elements =
                    self.delimited(Punct::LBracket, Punct::RBracket, Self::parse_argument);
                Expr::Array(elements)
            }
            TokenKind::Punct(Punct::LBrace) => {
                let properties = self.delimited(Punct::LBrace, Punct::RBrace, |parser| {
                    let start = parser.start();
                    let node = parser.parse_property();
                    Placed {
                        place: Place(parser.span_from(start)),
                        node,
                    }
                });
                Expr::Object(properties)
            }
            _ => {
                self.unexpected("an expression");
                Expr::Error
            }
        };
        self.tree.add_expr(expr, self.span_from(start))
    }

    fn parse_template(&mut self) -> Expr {
        let mut token = self.bump();
        let mut strings = vec![self.name_from(token)];
        let mut values = Vec::new();
        while matches!(
            token.kind,
            TokenKind::Template(TemplatePart::Head | TemplatePart::Middle)
        ) {
            values.push(self.parse_expression());
            token = self.peek();
            let continues = matches!(
                token.kind,
                TokenKind::Template(TemplatePart::Middle | TemplatePart::Tail)
            );
            if !continues {
                self.unexpected("`}`");
                break;
            }
            self.bump();
            strings.push(self.name_from(token));
        }
        Expr::Template { strings, values }
    }

    fn parse_property(&mut self) -> Property {
        if self.eat(Punct::DotDotDot) {
            return Property::Spread(self.parse_assignment());
        }
        let after_async = self.peek_at(1).kind;
        let is_async = self.is_word(0, "async")
            && !matches!(
                after_async,
                TokenKind::Punct(Punct::Colon | Punct::Comma | Punct::LParen | Punct::RBrace)
            );
        if is_async {
            self.bump();
        }
        let name_token = self.peek();
        let name = self.parse_property_name();
        if self.at(Punct::LParen) || self.at(Punct::Lt) {
            let function = self.parse_function_rest(FunctionKind::Method, None, is_async, true);
            return Property::Method { name, function };
        }
        if self.eat(Punct::Colon) {
            return Property::Field {
                name,
                value: self.parse_assignment(),
            };
        }
        match name {
            PropertyName::Name(name) if name_token.kind == TokenKind::Ident => {
                let value = self.tree.add_expr(Expr::Name(name.symbol), name.span);
                Property::Shorthand { name, value }
            }
            _ => {
                self.unexpected("`:`");
                Property::Field {
                    name,
                    value: self.error_expr(),
                }
            }
        }
    }

    pub(super) fn parse_property_name(&mut self) -> PropertyName {
        let token = self.peek();
        match token.kind {
            TokenKind::Ident | TokenKind::Keyword(_) => {
                self.bump();
                PropertyName::Name(self.name_from(token))
            }
            TokenKind::String => {
                self.bump();
                PropertyName::String(self.intern_token(token))
            }
            TokenKind::Number => {
                self.bump();
                PropertyName::Number(self.intern_token(token))
            }
            TokenKind::Punct(Punct::LBracket) => PropertyName::Computed(self.parse_index()),
            _ => {
                self.unexpected("a field name");
                PropertyName::Computed(self.error_expr())
            }
        }
    }

    fn error_expr(&mut self) -> ExprId {
        let start = self.start();
        self.tree.add_expr(Expr::Error, Span::new(start, start))
    }
}
