//! Types: `User?`, `u8[16]`, `mut (e: Event) => void`.

use super::core::Parser;
use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::source::Span;
use crate::syntax::{
    ArrayLength, Mode, Place, Placed, ResultType, Type, TypeId, TypeMember, TypeParam,
};
use crate::token::{Keyword, Punct, TokenKind};

impl Parser<'_> {
    pub(super) fn parse_type(&mut self) -> TypeId {
        self.parse_union_type(true)
    }

    /// The type after `as`. A `?` after it is left alone, so that
    /// `x as T ? a : b` is a conditional; `x as (T?)` gives the optional.
    /// A `<` after it is a comparison unless a list of types and a `>`
    /// follow.
    pub(super) fn parse_type_after_as(&mut self) -> TypeId {
        self.parse_union_type(false)
    }

    /// The type of a result, which may start with `ref`.
    pub(super) fn parse_result_type(&mut self) -> ResultType {
        self.parse_result(true)
    }

    fn parse_result(&mut self, allow_optional: bool) -> ResultType {
        let next = self.peek_at(1);
        let starts_type = matches!(
            next.kind,
            TokenKind::Ident
                | TokenKind::String
                | TokenKind::Number
                | TokenKind::Keyword(Keyword::Null | Keyword::True | Keyword::False)
                | TokenKind::Punct(Punct::LParen | Punct::LBracket)
        );
        let is_ref = self.is_word(0, "ref") && starts_type && !next.newline_before;
        if is_ref {
            self.bump();
        }
        ResultType {
            is_ref,
            ty: self.parse_union_type(allow_optional),
        }
    }

    fn parse_union_type(&mut self, allow_optional: bool) -> TypeId {
        self.nested(|parser| parser.parse_union_members(allow_optional))
    }

    fn parse_union_members(&mut self, allow_optional: bool) -> TypeId {
        let start = self.start();
        self.eat(Punct::Pipe);
        let first = self.parse_type_operand(allow_optional);
        if !self.at(Punct::Pipe) {
            return first;
        }
        let mut members = vec![first];
        while self.eat(Punct::Pipe) {
            members.push(self.parse_type_operand(allow_optional));
        }
        self.tree
            .add_type(Type::Union(members), self.span_from(start))
    }

    fn parse_type_operand(&mut self, allow_optional: bool) -> TypeId {
        let start = self.start();
        let mode = match self.source.slice(self.peek().span) {
            "mut" if self.is_punct(1, Punct::LParen) => Some(Mode::Mut),
            "own" if self.is_punct(1, Punct::LParen) => Some(Mode::Own),
            _ => None,
        };
        let offset = usize::from(mode.is_some());
        let is_function = self.is_punct(offset, Punct::LParen)
            && self
                .closing_bracket(offset)
                .is_some_and(|close| self.is_punct(close + 1, Punct::Arrow));
        if !is_function {
            return self.parse_postfix_type(allow_optional);
        }
        if mode.is_some() {
            self.bump();
        }
        let params = self.parse_params();
        self.expect(Punct::Arrow);
        let result = self.parse_result(allow_optional);
        self.tree.add_type(
            Type::Function {
                mode,
                params,
                result,
            },
            self.span_from(start),
        )
    }

    fn parse_postfix_type(&mut self, allow_optional: bool) -> TypeId {
        let start = self.start();
        let mut ty = self.parse_primary_type(!allow_optional);
        loop {
            let token = self.peek();
            let node = match token.kind {
                TokenKind::Punct(Punct::LBracket) if !token.newline_before => {
                    let Some(node) = self.parse_array_suffix(ty) else {
                        return ty;
                    };
                    node
                }
                TokenKind::Punct(Punct::Question) if allow_optional => {
                    self.bump();
                    Type::Optional(ty)
                }
                TokenKind::Punct(Punct::QuestionQuestion) if allow_optional => {
                    self.bump();
                    let inner = self
                        .tree
                        .add_type(Type::Optional(ty), self.span_from(start));
                    Type::Optional(inner)
                }
                _ => return ty,
            };
            self.deepen();
            ty = self.tree.add_type(node, self.span_from(start));
        }
    }

    /// Reads `[]` or `[N]` after the type `element`. Returns `None` after
    /// reporting an error.
    fn parse_array_suffix(&mut self, element: TypeId) -> Option<Type> {
        let open = self.bump();
        let inside = self.peek();
        if self.eat(Punct::RBracket) {
            return Some(Type::Array(element));
        }
        if self.is_punct(1, Punct::RBracket) {
            let length = match inside.kind {
                TokenKind::Number => Some(ArrayLength::Number(self.intern_token(inside))),
                TokenKind::Ident => Some(ArrayLength::Name(self.name_from(inside))),
                _ => None,
            };
            if let Some(length) = length {
                self.bump();
                self.bump();
                return Some(Type::FixedArray { element, length });
            }
        }
        if inside.kind == TokenKind::String {
            self.fail(
                Diagnostic::new(
                    ErrorName::IndexedAccessType,
                    "a type cannot be looked up by field name".to_owned(),
                    open.span.to(inside.span),
                    "`[...]` after a type gives an array".to_owned(),
                )
                .with_help("give the field's type a name and use that name".to_owned()),
            );
        } else {
            self.unexpected("`]` or an array length");
        }
        None
    }

    /// `in_expression` is whether the type is the one after `as`, where a
    /// `<` can also be the operator.
    fn parse_primary_type(&mut self, in_expression: bool) -> TypeId {
        let start = self.start();
        let token = self.peek();
        let ty = match token.kind {
            TokenKind::Ident => {
                self.bump();
                let mut path = vec![self.name_from(token)];
                while self.eat(Punct::Dot) {
                    path.push(self.name("a type name"));
                }
                let args = if !self.at(Punct::Lt) {
                    Vec::new()
                } else if in_expression {
                    self.parse_type_args_or_nothing()
                } else {
                    self.parse_type_args()
                };
                Type::Name { path, args }
            }
            TokenKind::Keyword(Keyword::Null) => {
                self.bump();
                Type::Null
            }
            TokenKind::Keyword(Keyword::True) => {
                self.bump();
                Type::Bool(true)
            }
            TokenKind::Keyword(Keyword::False) => {
                self.bump();
                Type::Bool(false)
            }
            TokenKind::String => {
                self.bump();
                Type::String(self.intern_token(token))
            }
            TokenKind::Number => {
                self.bump();
                Type::Number(self.intern_token(token))
            }
            TokenKind::Punct(Punct::LBrace) => Type::Object(self.parse_type_members()),
            TokenKind::Punct(Punct::LBracket) => {
                let members = self.delimited(Punct::LBracket, Punct::RBracket, Self::parse_type);
                Type::Tuple(members)
            }
            TokenKind::Punct(Punct::LParen) => {
                let closer = self.closer();
                self.bump();
                let inner = self.parse_type();
                self.expect(Punct::RParen);
                self.skip_past(closer);
                return inner;
            }
            _ => {
                self.unexpected("a type");
                Type::Error
            }
        };
        self.tree.add_type(ty, self.span_from(start))
    }

    /// Reads `<A, B>`, or nothing when what follows the `<` is not that.
    // types #not-supported
    fn parse_type_args_or_nothing(&mut self) -> Vec<TypeId> {
        let checkpoint = self.checkpoint();
        let args = self.parse_type_args();
        if self.failed_since(&checkpoint) {
            self.rewind(checkpoint);
            return Vec::new();
        }
        self.commit(checkpoint);
        args
    }

    /// Reads `<A, B>`.
    pub(super) fn parse_type_args(&mut self) -> Vec<TypeId> {
        let mut args = Vec::new();
        self.expect(Punct::Lt);
        while !self.at(Punct::Gt) && !self.at_eof() {
            args.push(self.parse_type());
            if self.recovering || !self.eat(Punct::Comma) {
                break;
            }
        }
        self.expect(Punct::Gt);
        args
    }

    /// Reads `<T, U extends Shape = Circle>`, or nothing when there is no `<`.
    pub(super) fn parse_type_params(&mut self) -> Vec<TypeParam> {
        let mut params = Vec::new();
        if !self.eat(Punct::Lt) {
            return params;
        }
        while !self.at(Punct::Gt) && !self.at_eof() {
            let name = self.name("a type parameter name");
            let constraint = self
                .eat_keyword(Keyword::Extends)
                .then(|| self.parse_type());
            let default = self.eat(Punct::Eq).then(|| self.parse_type());
            params.push(TypeParam {
                name,
                constraint,
                default,
            });
            if self.recovering || !self.eat(Punct::Comma) {
                break;
            }
        }
        self.expect(Punct::Gt);
        params
    }

    /// Reads the `{ ... }` of an object type or an interface.
    pub(super) fn parse_type_members(&mut self) -> Vec<Placed<TypeMember>> {
        let closer = self.closer();
        let mut members = Vec::new();
        if !self.expect(Punct::LBrace) {
            return members;
        }
        while !self.at(Punct::RBrace) && !self.at_eof() && !self.recovering {
            let start = self.start();
            let node = self.parse_type_member();
            members.push(Placed {
                place: Place(self.span_from(start)),
                node,
            });
            let next = self.peek();
            let separated = self.eat(Punct::Semicolon) || self.eat(Punct::Comma);
            if !separated && !self.at(Punct::RBrace) && !next.newline_before {
                self.unexpected("`;`");
            }
        }
        if !self.recovering {
            self.expect(Punct::RBrace);
        }
        self.skip_past(closer);
        members
    }

    fn parse_type_member(&mut self) -> TypeMember {
        if self.at(Punct::LBracket)
            && self.peek_at(1).kind == TokenKind::Ident
            && self.is_punct(2, Punct::Colon)
        {
            let close = self.closing_bracket(0).unwrap_or(2);
            let span = self.peek().span.to(self.peek_at(close).span);
            self.fail(
                Diagnostic::new(
                    ErrorName::IndexSignature,
                    "an object type lists every field by name".to_owned(),
                    span,
                    "this stands for any number of fields".to_owned(),
                )
                .with_help(
                    "use `Map<string, T>` for keys chosen while the program runs".to_owned(),
                ),
            );
        }
        let follows_modifier = !matches!(
            self.peek_at(1).kind,
            TokenKind::Punct(Punct::Colon | Punct::LParen | Punct::Question | Punct::Lt)
        );
        let readonly = self.is_word(0, "readonly") && follows_modifier;
        if readonly {
            self.bump();
        }
        let name = self.parse_property_name();
        if self.at(Punct::LParen) || self.at(Punct::Lt) {
            let function = self.parse_method_signature();
            return TypeMember::Method { name, function };
        }
        let question = self.optional_marker();
        self.expect(Punct::Colon);
        let ty = self.parse_type();
        if let Some(question) = question {
            self.optional_before_colon(question, ty);
        }
        TypeMember::Field { readonly, name, ty }
    }

    /// Reads the `?` of `name?: T`, which is an error reported once the type
    /// has been read.
    pub(super) fn optional_marker(&mut self) -> Option<Span> {
        let found = self.at(Punct::Question) && self.is_punct(1, Punct::Colon);
        found.then(|| self.bump().span)
    }

    pub(super) fn optional_before_colon(&mut self, question: Span, ty: TypeId) {
        let type_span = self.tree.type_span(ty);
        let type_text = self.source.slice(type_span);
        let needs_brackets = matches!(self.tree.ty(ty), Type::Union(_) | Type::Function { .. });
        let optional_type = if needs_brackets {
            format!("({type_text})?")
        } else {
            format!("{type_text}?")
        };
        let edits = vec![
            Edit {
                span: question,
                replacement: String::new(),
            },
            Edit {
                span: type_span,
                replacement: optional_type,
            },
        ];
        self.report(
            Diagnostic::new(
                ErrorName::OptionalBeforeColon,
                "`?` is part of the type and is written after it".to_owned(),
                question,
                "move this `?` to the end of the type".to_owned(),
            )
            .with_fix("write the optional type as `T?`".to_owned(), edits),
        );
    }
}
