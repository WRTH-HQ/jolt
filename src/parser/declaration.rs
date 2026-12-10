//! Declarations: variables, functions, classes, interfaces, type aliases
//! and enums, with the attributes and `export` in front of them.

use super::core::Parser;
use crate::diagnostic::{Diagnostic, ErrorName};
use crate::syntax::{
    Attribute, Class, ClassMember, Declarator, EnumMember, Function, FunctionBody, FunctionId,
    FunctionKind, Item, ItemKind, Mode, Modifiers, Name, Param, Pattern, PatternId, Place, Placed,
    Stmt, StmtId, VariableKind, Visibility,
};
use crate::token::{Keyword, Punct, TokenKind};

impl Parser<'_> {
    pub(super) fn at_item_start(&self) -> bool {
        let next = self.peek_at(1);
        match self.peek().kind {
            TokenKind::Punct(Punct::At) => true,
            TokenKind::Keyword(
                Keyword::Export
                | Keyword::Const
                | Keyword::Let
                | Keyword::Function
                | Keyword::Class
                | Keyword::Enum,
            ) => true,
            TokenKind::Ident => match self.source.slice(self.peek().span) {
                "async" | "declare" => {
                    next.kind == TokenKind::Keyword(Keyword::Function) && !next.newline_before
                }
                "interface" | "type" => next.kind == TokenKind::Ident && !next.newline_before,
                _ => false,
            },
            _ => false,
        }
    }

    pub(super) fn variable_kind(&self) -> Option<VariableKind> {
        match self.peek().kind {
            TokenKind::Keyword(Keyword::Const) => Some(VariableKind::Const),
            TokenKind::Keyword(Keyword::Let) => Some(VariableKind::Let),
            _ => None,
        }
    }

    pub(super) fn parse_item(&mut self) -> StmtId {
        let start = self.start();
        let mut attributes = Vec::new();
        while self.eat(Punct::At) {
            let name = self.name("an attribute name");
            let args = if self.at(Punct::LParen) {
                self.parse_arguments()
            } else {
                Vec::new()
            };
            attributes.push(Attribute { name, args });
        }
        let exported = self.eat_keyword(Keyword::Export);
        if exported && self.at_keyword(Keyword::Default) {
            let default = self.bump();
            self.fail(
                Diagnostic::new(
                    ErrorName::DefaultExport,
                    "every export has a name".to_owned(),
                    default.span,
                    "`default` is not a name".to_owned(),
                )
                .with_help(
                    "export a named declaration: `export function name() { ... }`".to_owned(),
                ),
            );
        }
        if exported && self.at(Punct::LBrace) {
            let names = self.parse_import_names();
            let source = self.eat_word("from").then(|| self.string_literal());
            self.finish_statement();
            return self
                .tree
                .add_stmt(Stmt::ExportList { names, source }, self.span_from(start));
        }
        let before = self.tree.length();
        let kind = match self.peek().kind {
            TokenKind::Keyword(Keyword::Const | Keyword::Let) => self.parse_variable(),
            TokenKind::Keyword(Keyword::Function) => self.parse_function_item(false, false),
            TokenKind::Keyword(Keyword::Class) => self.parse_class(),
            TokenKind::Keyword(Keyword::Enum) => self.parse_enum(),
            TokenKind::Ident if self.at_item_start() => {
                let word = self.bump();
                match self.source.slice(word.span) {
                    "async" => self.parse_function_item(true, false),
                    "declare" => self.parse_function_item(false, true),
                    "interface" => self.parse_interface(),
                    _ => self.parse_type_alias(),
                }
            }
            _ => {
                self.unexpected("a declaration");
                return self.tree.add_stmt(Stmt::Error, self.span_from(start));
            }
        };
        let is_class = matches!(kind, ItemKind::Class(_));
        let item = Item {
            attributes,
            exported,
            kind,
        };
        let item = Stmt::Item(Box::new(item));
        if is_class {
            return self.tree.add_class(item, self.span_from(start), before);
        }
        self.tree.add_stmt(item, self.span_from(start))
    }

    fn parse_variable(&mut self) -> ItemKind {
        let kind = if self.bump().kind == TokenKind::Keyword(Keyword::Const) {
            VariableKind::Const
        } else {
            VariableKind::Let
        };
        let mut declarators = vec![self.parse_declarator()];
        while self.eat(Punct::Comma) {
            declarators.push(self.parse_declarator());
        }
        self.finish_statement();
        ItemKind::Variable { kind, declarators }
    }

    pub(super) fn parse_declarator(&mut self) -> Declarator {
        let pattern = self.parse_pattern();
        self.parse_declarator_rest(pattern)
    }

    /// Reads the `: Type = value` after a declared name or pattern.
    pub(super) fn parse_declarator_rest(&mut self, pattern: PatternId) -> Declarator {
        let ty = self.eat(Punct::Colon).then(|| self.parse_type());
        let init = self.eat(Punct::Eq).then(|| self.parse_assignment());
        Declarator { pattern, ty, init }
    }

    fn parse_function_item(&mut self, is_async: bool, declared: bool) -> ItemKind {
        self.bump();
        let name = self.name("a function name");
        let function =
            self.parse_function_rest(FunctionKind::Declaration, Some(name), is_async, !declared);
        if declared {
            self.finish_statement();
        }
        ItemKind::Function { declared, function }
    }

    pub(super) fn parse_function_expression(&mut self, is_async: bool) -> FunctionId {
        self.bump();
        let name = (self.peek().kind == TokenKind::Ident).then(|| self.name("a function name"));
        self.parse_function_rest(FunctionKind::Expression, name, is_async, true)
    }

    /// The signature of a method in an interface or an object type.
    pub(super) fn parse_method_signature(&mut self) -> FunctionId {
        self.parse_function_rest(FunctionKind::Method, None, false, false)
    }

    /// Reads a function from its type parameters on: `<T>(params): Result`
    /// and, when `has_body`, the block.
    pub(super) fn parse_function_rest(
        &mut self,
        kind: FunctionKind,
        name: Option<Name>,
        is_async: bool,
        has_body: bool,
    ) -> FunctionId {
        let start = self.tree.length();
        let type_params = self.parse_type_params();
        let mut params = self.parse_params();
        let receiver = self.receiver_of(&mut params);
        let result = self.eat(Punct::Colon).then(|| self.parse_result_type());
        let body = if has_body {
            FunctionBody::Block(self.parse_block())
        } else {
            FunctionBody::None
        };
        let function = Function {
            kind,
            name,
            is_async,
            type_params,
            receiver,
            params,
            result,
            body,
        };
        self.tree.add_function_since(function, start)
    }

    /// Takes `this` out of `params` when it is written first: it stands
    /// for the object a method is called on, and is no value a call
    /// passes.
    pub(super) fn receiver_of(&self, params: &mut Vec<Param>) -> Option<Param> {
        let first = params.first()?;
        matches!(self.tree.pattern(first.pattern), Pattern::This).then(|| params.remove(0))
    }

    pub(super) fn parse_params(&mut self) -> Vec<Param> {
        self.delimited(Punct::LParen, Punct::RParen, Self::parse_param)
    }

    /// Whether the token `ahead` can follow a modifier or a mode in a
    /// parameter. A parameter that is itself named `mut` or `readonly` is
    /// followed by `:`, `,`, `=` or `)` instead.
    fn continues_param(&self, ahead: usize) -> bool {
        matches!(
            self.peek_at(ahead).kind,
            TokenKind::Ident
                | TokenKind::Keyword(Keyword::This)
                | TokenKind::Punct(Punct::LBrace | Punct::LBracket | Punct::DotDotDot)
        )
    }

    fn parse_param(&mut self) -> Param {
        let mut modifiers = Modifiers::default();
        while self.peek().kind == TokenKind::Ident && self.continues_param(1) {
            match self.source.slice(self.peek().span) {
                "public" => modifiers.visibility = Some(Visibility::Public),
                "private" => modifiers.visibility = Some(Visibility::Private),
                "protected" => modifiers.visibility = Some(Visibility::Protected),
                "readonly" => modifiers.readonly = true,
                _ => break,
            }
            self.bump();
        }
        let mode = match self.source.slice(self.peek().span) {
            "mut" if self.continues_param(1) => Some(Mode::Mut),
            "own" if self.continues_param(1) => Some(Mode::Own),
            _ => None,
        };
        let mode = mode.map(|node| {
            let place = Place(self.bump().span);
            Placed { place, node }
        });
        let rest = self.eat(Punct::DotDotDot);
        let pattern = if self.at_keyword(Keyword::This) {
            let this = self.bump();
            self.tree.add_pattern(Pattern::This, this.span)
        } else {
            self.parse_pattern()
        };
        let question = self.optional_marker();
        let ty = self.eat(Punct::Colon).then(|| self.parse_type());
        if let (Some(question), Some(ty)) = (question, ty) {
            self.optional_before_colon(question, ty);
        }
        let default = self.eat(Punct::Eq).then(|| self.parse_assignment());
        Param {
            modifiers,
            mode,
            rest,
            pattern,
            ty,
            default,
        }
    }

    fn parse_class(&mut self) -> ItemKind {
        self.bump();
        let name = self.name("a class name");
        let type_params = self.parse_type_params();
        if self.at_keyword(Keyword::Extends) {
            let extends = self.bump();
            self.report(
                Diagnostic::new(
                    ErrorName::ClassExtends,
                    "a class cannot extend another class".to_owned(),
                    extends.span,
                    "classes do not inherit".to_owned(),
                )
                .with_help(
                    "share behaviour with an interface, or hold the other object in a field"
                        .to_owned(),
                ),
            );
            self.parse_type();
        }
        let mut implements = Vec::new();
        if self.eat_word("implements") {
            implements.push(self.parse_type());
            while self.eat(Punct::Comma) {
                implements.push(self.parse_type());
            }
        }
        let mut members = Vec::new();
        self.expect(Punct::LBrace);
        while !self.at(Punct::RBrace) && !self.at_eof() {
            let before = self.position;
            let start = self.start();
            if let Some(node) = self.parse_class_member() {
                members.push(Placed {
                    place: Place(self.span_from(start)),
                    node,
                });
            }
            if self.recovering {
                self.synchronize();
                if self.position == before {
                    self.bump();
                }
            }
        }
        self.expect(Punct::RBrace);
        ItemKind::Class(Class {
            name,
            type_params,
            implements,
            members,
        })
    }

    /// Whether the word at the next token is a modifier of the member that
    /// follows, and not the member's own name.
    fn prefixes_member(&self) -> bool {
        !matches!(
            self.peek_at(1).kind,
            TokenKind::Punct(
                Punct::LParen
                    | Punct::Colon
                    | Punct::Eq
                    | Punct::Semicolon
                    | Punct::Question
                    | Punct::Lt
                    | Punct::RBrace
            )
        )
    }

    fn parse_class_member(&mut self) -> Option<ClassMember> {
        if self.eat(Punct::Semicolon) {
            return None;
        }
        let mut modifiers = Modifiers::default();
        while self.peek().kind == TokenKind::Ident && self.prefixes_member() {
            match self.source.slice(self.peek().span) {
                "public" => modifiers.visibility = Some(Visibility::Public),
                "private" => modifiers.visibility = Some(Visibility::Private),
                "protected" => modifiers.visibility = Some(Visibility::Protected),
                "static" => modifiers.is_static = true,
                "readonly" => modifiers.readonly = true,
                _ => break,
            }
            self.bump();
        }
        let mut kind = FunctionKind::Method;
        let mut is_async = false;
        if self.peek().kind == TokenKind::Ident && self.prefixes_member() {
            match self.source.slice(self.peek().span) {
                "get" => kind = FunctionKind::Getter,
                "set" => kind = FunctionKind::Setter,
                "async" => is_async = true,
                _ => {}
            }
            if kind != FunctionKind::Method || is_async {
                self.bump();
            }
        }
        if self.is_word(0, "constructor") && self.is_punct(1, Punct::LParen) {
            kind = FunctionKind::Constructor;
        }
        let name = self.parse_property_name();
        if self.at(Punct::LParen) || self.at(Punct::Lt) {
            let function = self.parse_function_rest(kind, None, is_async, true);
            return Some(ClassMember::Method {
                modifiers,
                name,
                function,
            });
        }
        let question = self.optional_marker();
        let ty = self.eat(Punct::Colon).then(|| self.parse_type());
        if let (Some(question), Some(ty)) = (question, ty) {
            self.optional_before_colon(question, ty);
        }
        let init = self.eat(Punct::Eq).then(|| self.parse_assignment());
        self.finish_statement();
        Some(ClassMember::Field {
            modifiers,
            name,
            ty,
            init,
        })
    }

    fn parse_interface(&mut self) -> ItemKind {
        let name = self.name("an interface name");
        let type_params = self.parse_type_params();
        let mut extends = Vec::new();
        if self.eat_keyword(Keyword::Extends) {
            extends.push(self.parse_type());
            while self.eat(Punct::Comma) {
                extends.push(self.parse_type());
            }
        }
        let members = self.parse_type_members();
        ItemKind::Interface {
            name,
            type_params,
            extends,
            members,
        }
    }

    fn parse_type_alias(&mut self) -> ItemKind {
        let name = self.name("a type name");
        let type_params = self.parse_type_params();
        self.expect(Punct::Eq);
        let ty = self.parse_type();
        self.finish_statement();
        ItemKind::TypeAlias {
            name,
            type_params,
            ty,
        }
    }

    fn parse_enum(&mut self) -> ItemKind {
        self.bump();
        let name = self.name("an enum name");
        let stored_as = self.eat(Punct::Colon).then(|| self.parse_type());
        let members = self.delimited(Punct::LBrace, Punct::RBrace, |parser| {
            let start = parser.start();
            let name = parser.name("a member name");
            let value = parser.eat(Punct::Eq).then(|| parser.parse_assignment());
            Placed {
                place: Place(parser.span_from(start)),
                node: EnumMember { name, value },
            }
        });
        ItemKind::Enum {
            name,
            stored_as,
            members,
        }
    }
}
