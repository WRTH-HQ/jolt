//! Optional types: `T?`, `null`, and the operators for a value that may be
//! `null`.

use std::collections::{HashMap, HashSet};

use crate::flow::Effect;
use crate::names::Definition;
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{Argument, BinaryOp, Expr, ExprId, Name, TypeId};

use super::checker::{Body, Checker};
use super::expression::Side;
use super::object::Taker;
use super::ty::{Object, Optional, Type, ViewKind};
use super::union::Unions;

/// Every optional type of a program, each by the type it adds `null` to.
#[derive(Debug, Default)]
pub struct Optionals {
    inner: Vec<Type>,
    by_inner: HashMap<Type, Optional>,
}

impl Optionals {
    fn of(&mut self, inner: Type) -> Optional {
        if let Some(&optional) = self.by_inner.get(&inner) {
            return optional;
        }
        let optional = Optional::new(self.inner.len());
        self.inner.push(inner);
        self.by_inner.insert(inner, optional);
        optional
    }

    pub(super) fn inner(&self, optional: Optional) -> Type {
        self.inner[optional.index()]
    }
}

/// Whether a value of the type `ty` can be an object: the type is an
/// object or a union that holds one, or either of those or `null`. A
/// function is an object, which holds the variables it uses, and so is a
/// promise, which holds its task.
pub(super) fn can_be_object(
    optionals: &Optionals,
    unions: &Unions,
    copy_parameters: &HashSet<Object>,
    ty: Type,
) -> bool {
    let ty = match ty {
        Type::Optional(optional) => optionals.inner(optional),
        ty => ty,
    };
    match ty {
        // ownership #6, concurrency #tasks-cannot-outlive-their-owner
        // types #arrays-map-and-set
        // An array is owned as an object is.
        // types #a-part-of-an-array-is-a-view
        // A view borrows an array, as a second name borrows an object.
        Type::Object(object) => !copy_parameters.contains(&object),
        Type::Function(_)
        | Type::Promise(_)
        | Type::Array(_)
        | Type::FixedArray(_)
        | Type::Atomic(_)
        | Type::Arena
        | Type::View(..) => true,
        Type::Union(union) => unions.holds_object(union),
        _ => false,
    }
}

impl Checker<'_> {
    pub(super) fn optional(&mut self, inner: Type) -> Type {
        match self.resolve(inner) {
            ty @ (Type::Optional(_) | Type::Error) => ty,
            ty => Type::Optional(self.optionals.of(ty)),
        }
    }

    pub(super) fn without_null(&self, ty: Type) -> Type {
        match self.resolve(ty) {
            Type::Optional(optional) => self.optionals.inner(optional),
            ty => ty,
        }
    }

    pub(super) fn holds_object(&self, ty: Type) -> bool {
        can_be_object(
            &self.optionals,
            &self.unions,
            &self.copy_parameters,
            self.resolve(ty),
        )
    }

    // types #optional
    pub(super) fn optional_type(&mut self, id: TypeId, inner: TypeId) -> Type {
        let inner_span = self.tree.type_span(inner);
        self.indirection_depth += 1;
        let inner_ty = self.written_type(inner);
        self.indirection_depth -= 1;
        match inner_ty {
            ty @ Type::Optional(_) => {
                let end = self.tree.type_span(id).end;
                let described = self.described(ty);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::OptionalTwice,
                        "a type that may be `null` cannot be made optional again".to_owned(),
                        Span::new(end.saturating_sub(1), end),
                        "this `?` adds nothing".to_owned(),
                    )
                    .with_secondary(inner_span, format!("this is already {described}"))
                    .with_help("remove the `?`".to_owned()),
                );
                ty
            }
            Type::Void => self.no_value_type(inner_span),
            ty => self.optional(ty),
        }
    }

    pub(super) fn null_needs_type(&mut self, span: Span, name: &str) -> Type {
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::NullNeedsType,
                format!("`null` alone does not say what else `{name}` can hold"),
                span,
                "no type is written for this variable".to_owned(),
            )
            .with_help(format!(
                "write the type, as in `let {name}: number? = null`"
            )),
        );
        Type::Error
    }

    pub(super) fn common_with_null(
        &mut self,
        left: Side,
        right: Side,
        expected: Option<Type>,
    ) -> Option<Type> {
        let (value, null) = match (self.resolve(left.1), self.resolve(right.1)) {
            (Type::Null, Type::Null) => return None,
            (_, Type::Null) => (left, right),
            (Type::Null, _) => (right, left),
            _ => return None,
        };
        let asked = expected.filter(|&expected| {
            matches!(self.resolve(expected), Type::Optional(_))
                && self.fit(value.0, value.1, expected)
        });
        let optional = match asked {
            Some(asked) => asked,
            None => {
                // An optional has one type from the start, so a literal
                // that nothing else decides is a `number`.
                let ty = match self.resolve(value.1) {
                    Type::Undecided(_) => Type::Number,
                    ty => ty,
                };
                let optional = self.optional(ty);
                self.fit(value.0, value.1, optional);
                optional
            }
        };
        self.fit(null.0, null.1, optional);
        Some(optional)
    }

    pub(super) fn non_null(&mut self, body: &mut Body, operand: ExprId) -> Type {
        let ty = self.value_before_null_check(body, operand);
        match self.resolve(ty) {
            Type::Optional(optional) => self.optionals.inner(optional),
            Type::Error => Type::Error,
            ty => self.never_null(
                operand,
                ty,
                "`!` stops the program on `null`",
                "remove the `!`",
            ),
        }
    }

    pub(super) fn nullish_or(&mut self, body: &mut Body, left: ExprId, right: ExprId) -> Type {
        let left_ty = self.value_before_null_check(body, left);
        let inner = match self.resolve(left_ty) {
            Type::Optional(optional) => Some(self.optionals.inner(optional)),
            Type::Error => None,
            ty => {
                let rule = "`??` gives its right side when the left one is `null`";
                self.never_null(left, ty, rule, "use the left side alone");
                None
            }
        };
        // The right side runs only when the left one is `null`.
        let before = body.known.clone();
        let right_ty = self.value_for(body, right, inner);
        body.known.retain(|fact| before.contains(fact));
        let Some(inner) = inner else {
            return Type::Error;
        };
        if self.fit(right, right_ty, inner) {
            return inner;
        }
        if self.fit(right, right_ty, left_ty) {
            return left_ty;
        }
        if let Some(declared) = self.nullish_or_ruled_out(body, left, right) {
            return declared;
        }
        let rule = "the right side of `??` stands in for the left one";
        self.two_types(rule, (left, left_ty), (right, right_ty));
        Type::Error
    }

    fn nullish_or_ruled_out(
        &mut self,
        body: &mut Body,
        left: ExprId,
        right: ExprId,
    ) -> Option<Type> {
        let is_literal = matches!(
            self.tree.expr(right),
            Expr::String(_) | Expr::Number(_) | Expr::Bool(_)
        );
        if !is_literal || self.path(left).is_none() {
            return None;
        }
        let declared = self.before_check(body, left, |checker, body| {
            checker.value_before_null_check(body, left)
        });
        let Type::Optional(optional) = self.resolve(declared) else {
            return None;
        };
        let inner = self.optionals.inner(optional);
        let right_ty = self.value_for(body, right, Some(inner));
        self.fit(right, right_ty, inner).then_some(inner)
    }

    pub(super) fn assign_if_null(
        &mut self,
        body: &mut Body,
        target: ExprId,
        declared: Type,
        value: ExprId,
    ) -> Type {
        self.check_given(body, target);
        self.exprs.insert(target, declared);
        let inner = match self.resolve(declared) {
            Type::Optional(optional) => Some(self.optionals.inner(optional)),
            Type::Error => None,
            ty => {
                let rule = "`??=` gives a value to what holds `null`";
                self.never_null(target, ty, rule, "write `=` to give it a new value");
                None
            }
        };
        // The value is worked out only when the target is `null`.
        let before = body.known.clone();
        let found = self.value_for(body, value, inner);
        body.known.retain(|fact| before.contains(fact));
        let Some(inner) = inner else {
            return Type::Error;
        };
        let ty = if self.fit(value, found, inner) {
            inner
        } else if self.fit(value, found, declared) {
            declared
        } else {
            let rule = "`??=` gives the left side the value on the right";
            self.two_types(rule, (target, declared), (value, found));
            return Type::Error;
        };
        self.takes(value, inner, Taker::Place);
        self.given_if_null(body, self.read_path(target), ty == inner);
        ty
    }

    pub(super) fn optional_member(
        &mut self,
        body: &mut Body,
        id: ExprId,
        object: ExprId,
        name: Name,
    ) -> Type {
        let ty = self.value_before_null_check(body, object);
        let inner = match self.resolve(ty) {
            Type::Optional(optional) => self.optionals.inner(optional),
            Type::Error => return Type::Error,
            ty => {
                let rule = "`?.` reads a field unless the object is `null`";
                return self.never_null(object, ty, rule, "write `.` in place of `?.`");
            }
        };
        self.optional_member_of(body, id, object, inner, name)
    }

    pub(super) fn optional_member_of(
        &mut self,
        body: &mut Body,
        id: ExprId,
        object: ExprId,
        reached: Type,
        name: Name,
    ) -> Type {
        let ty = if self.elements_of(reached).is_some() {
            self.array_member(reached, name)
        } else if let Type::Object(tuple) = self.resolve(reached)
            && self.objects.is_tuple(tuple)
        {
            if self.tree.text(name.symbol) == "length" {
                Type::Number
            } else {
                let text = self.tree.text(name.symbol);
                let described = self.described(reached);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::UnknownMember,
                        format!("{described} has no field `{text}`"),
                        name.span,
                        format!("not a field of {described}"),
                    )
                    .with_help(
                        "read a tuple element by its number, as in `pair[0]`, or take it apart \
                         with `const [a, b] = pair`"
                            .to_owned(),
                    ),
                );
                Type::Error
            }
        } else if self.resolve(reached) == Type::String {
            self.string_member(name)
        } else if let Some(read) = self.getter_read(body, id, reached, name) {
            read
        } else {
            // types #union-types
            let told = self.type_told_by(reached, name.symbol);
            match told.or_else(|| Some(self.field(object, reached, name)?.ty)) {
                Some(ty) => ty,
                None => return Type::Error,
            }
        };
        if ty == Type::Error {
            return Type::Error;
        }
        self.chains.insert(id, ty);
        self.optional(ty)
    }

    pub(super) fn optional_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        callee: ExprId,
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        let callee_span = self.tree.expr_span(callee);
        let ty = self.value_before_null_check(body, callee);
        let inner = match self.resolve(ty) {
            Type::Optional(optional) => self.optionals.inner(optional),
            Type::Error => {
                for argument in args {
                    self.value(body, argument.value);
                }
                return Type::Error;
            }
            ty => {
                for argument in args {
                    self.value(body, argument.value);
                }
                let rule = "`?.(` calls a function unless it is `null`";
                return self.never_null(callee, ty, rule, "write `(` in place of `?.(`");
            }
        };
        let Type::Function(callable) = self.resolve(inner) else {
            for argument in args {
                self.value(body, argument.value);
            }
            if inner != Type::Error {
                let described = self.described(inner);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::NotAFunction,
                    format!("this value is {described}, not a function"),
                    callee_span,
                    "called here".to_owned(),
                ));
            }
            return Type::Error;
        };
        let (name, declared) = match self.names.definition(callee) {
            Some(Definition::Variable(variable)) => {
                let declared = self.names.variable(variable).name;
                (
                    format!("`{}`", self.tree.text(declared.symbol)),
                    declared.span,
                )
            }
            _ => ("this function".to_owned(), callee_span),
        };
        let before = body.known.clone();
        let result = self.call_callable_args(body, span, (&name, declared), callable, args);
        body.known.retain(|fact| before.contains(fact));
        match self.resolve(result) {
            Type::Error => Type::Error,
            Type::Void => Type::Void,
            result => {
                self.chains.insert(id, result);
                self.optional(result)
            }
        }
    }

    pub(super) fn optional_method_chain(
        &mut self,
        body: &mut Body,
        id: ExprId,
        callee: ExprId,
        (object, name): (ExprId, Name),
        args: &[Argument],
        used: bool,
    ) -> Type {
        let ty = self.value_before_null_check(body, object);
        let inner = match self.resolve(ty) {
            Type::Optional(optional) => self.optionals.inner(optional),
            Type::Error => {
                for argument in args {
                    self.value(body, argument.value);
                }
                return Type::Error;
            }
            ty => {
                for argument in args {
                    self.value(body, argument.value);
                }
                let rule = "`?.` calls a method unless the value is `null`";
                return self.never_null(object, ty, rule, "write `.` in place of `?.`");
            }
        };
        self.optional_method_on(body, id, callee, (object, name), inner, args, used)
    }

    pub(super) fn optional_method_on(
        &mut self,
        body: &mut Body,
        id: ExprId,
        callee: ExprId,
        (object, name): (ExprId, Name),
        inner: Type,
        args: &[Argument],
        used: bool,
    ) -> Type {
        let orig_ty = self.exprs.insert(object, inner);
        let orig_conv = self.conversions.remove(&object);
        let before = body.known.clone();
        let result = if self.tree.text(name.symbol) == "clone" {
            self.clone_of(body, self.tree.expr_span(id), object, name, args)
        } else if let Some(ty) = self.method_call_on(body, id, inner, (object, name), args, used) {
            ty
        } else if let Some(ty) =
            self.array_method_call(body, id, (object, name), (callee, used), args)
        {
            ty
        } else if let Some(ty) = self.string_method_call(body, id, (object, name), args) {
            ty
        } else if let Some(ty) = self.text_method_call(body, id, (object, name), args) {
            ty
        } else {
            self.unbuilt(name.span, "fields and methods")
        };
        body.known.retain(|fact| before.contains(fact));
        match orig_ty {
            Some(ty) => {
                self.exprs.insert(object, ty);
            }
            None => {
                self.exprs.remove(&object);
            }
        }
        if let Some(ty) = orig_conv {
            self.conversions.insert(object, ty);
        } else {
            self.conversions.remove(&object);
        }
        self.borrowed_calls.remove(&id);
        match self.resolve(result) {
            Type::Error => Type::Error,
            Type::Void => Type::Void,
            result => {
                self.chains.insert(id, result);
                self.optional(result)
            }
        }
    }

    /// Reports `===` or `!==` between `null` and a value that is never
    /// `null`, and returns whether it did.
    pub(super) fn never_equals_null(&mut self, op: BinaryOp, left: Side, right: Side) -> bool {
        let value = match (self.resolve(left.1), self.resolve(right.1)) {
            (Type::Null, Type::Null) => return false,
            (_, Type::Null) => left,
            (Type::Null, _) => right,
            _ => return false,
        };
        let ty = self.resolve(value.1);
        if matches!(ty, Type::Optional(_) | Type::Error) {
            return false;
        }
        let rule = format!("`{} null` asks whether a value is `null`", op.text());
        self.never_null(value.0, ty, &rule, "remove the comparison");
        true
    }

    pub(super) fn never_null(&mut self, id: ExprId, ty: Type, rule: &str, help: &str) -> Type {
        let (found, label) = match ty {
            Type::Null => ("`null` itself".to_owned(), "this is always `null`"),
            ty => (self.described(ty), "this is never `null`"),
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::NeverNull,
                format!("{rule}, and this is {found}"),
                self.tree.expr_span(id),
                label.to_owned(),
            )
            .with_help(help.to_owned()),
        );
        Type::Error
    }

    pub(super) fn may_be_null(&mut self, object: ExprId, ty: Type, name: Name) {
        let described = self.described(ty);
        let (subject, help) = match self.path_text(object) {
            Some(path) => (
                format!("`{path}`"),
                format!(
                    "check it first, as in `if ({path} !== null)`, or read the field with `?.`"
                ),
            ),
            None => (
                "this value".to_owned(),
                "read the field with `?.`".to_owned(),
            ),
        };
        let field = self.tree.text(name.symbol);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::MayBeNull,
                format!("{subject} may be `null`, and `null` has no field `{field}`"),
                self.tree.expr_span(object),
                format!("this is {described}"),
            )
            .with_help(help),
        );
    }

    pub(super) fn declared_optional(&self, object: ExprId) -> Option<Type> {
        let ty = match self.tree.expr(object) {
            Expr::Name(_) => match self.names.definition(object) {
                Some(Definition::Variable(variable)) => self.variable_type(variable),
                _ => return None,
            },
            Expr::Member {
                object: owner,
                name,
                optional: false,
            } => {
                let owner_ty = self.exprs.get(owner).map(|&ty| self.resolve(ty))?;
                let Type::Object(of) = owner_ty else {
                    return None;
                };
                self.objects.field(of, name.symbol)?.ty
            }
            Expr::Index {
                object: array,
                optional: false,
                ..
            } => {
                let array_ty = self.exprs.get(array).copied()?;
                self.elements_of(array_ty)?
            }
            _ => *self.exprs.get(&object)?,
        };
        let ty = self.resolve(ty);
        matches!(ty, Type::Optional(_)).then_some(ty)
    }

    // ownership #2
    pub(super) fn optional_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        callee: ExprId,
        (object, name): (ExprId, Name),
        args: &[Argument],
    ) -> Option<Type> {
        if self.tree.text(name.symbol) != "take" {
            return None;
        }
        let declared = self.declared_optional(object)?;
        for argument in args {
            self.value(body, argument.value);
        }
        if !args.is_empty() {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                "`take` takes no argument".to_owned(),
                self.tree.expr_span(id),
                "it takes the value out of the place and leaves `null`".to_owned(),
            ));
        }
        let span = self.tree.expr_span(object);
        let ok = match self.tree.expr(object) {
            Expr::Name(symbol) => match self.names.definition(object) {
                Some(Definition::Variable(variable)) => {
                    self.check_given(body, object);
                    if self.parameters.contains(&variable) {
                        self.diagnostics.push(
                            Diagnostic::new(
                                ErrorName::NotAssignable,
                                "`take` cannot be called on a parameter".to_owned(),
                                span,
                                "called on a parameter here".to_owned(),
                            )
                            .with_help(
                                "call `take` on an optional field or owning variable".to_owned(),
                            ),
                        );
                        false
                    } else if self.names.variable(variable).is_const {
                        let text = self.tree.text(*symbol);
                        let declared_var = self.names.variable(variable);
                        let help = if self.constants.contains_key(&variable) {
                            "a value that changes is kept in a function, in a `let`, and \
                             passed to the functions that use it"
                                .to_owned()
                        } else {
                            format!("declare `{text}` with `let` if its value has to change")
                        };
                        self.diagnostics.push(
                            Diagnostic::new(
                                ErrorName::AssignToConst,
                                format!("`{text}` is a constant and cannot be given a new value"),
                                span,
                                "`take` leaves `null` here".to_owned(),
                            )
                            .with_secondary(
                                declared_var.name.span,
                                "declared with `const`".to_owned(),
                            )
                            .with_help(help),
                        );
                        false
                    } else {
                        true
                    }
                }
                _ => false,
            },
            Expr::Member {
                object: owner,
                name: field_name,
                optional: false,
            } => {
                let owner_ty = self
                    .exprs
                    .get(owner)
                    .map(|&ty| self.resolve(ty))
                    .unwrap_or(Type::Error);
                let Type::Object(of) = owner_ty else {
                    return Some(Type::Error);
                };
                if self.classes.has_getter(of, field_name.symbol) {
                    self.diagnostics.push(
                        Diagnostic::new(
                            ErrorName::NotAssignable,
                            "`take` cannot be called on a getter".to_owned(),
                            span,
                            "a getter has no field to leave `null` in".to_owned(),
                        )
                        .with_help(
                            "call `take` on an optional field or owning variable".to_owned(),
                        ),
                    );
                    false
                } else if !self.is_place(*owner) {
                    self.diagnostics.push(
                        Diagnostic::new(
                            ErrorName::NotAssignable,
                            "`take` is written on an optional field or owning variable, not on \
                             the result of a call"
                                .to_owned(),
                            span,
                            "nothing holds this object, so leaving `null` would be lost".to_owned(),
                        )
                        .with_help(
                            "call `take` on an optional field or owning variable".to_owned(),
                        ),
                    );
                    false
                } else if let Some(field) = self.objects.field(of, field_name.symbol)
                    && field.readonly
                {
                    self.readonly_field(*field_name);
                    false
                } else {
                    true
                }
            }
            Expr::Index {
                object: array,
                optional: false,
                ..
            } => {
                let array_ty = self
                    .exprs
                    .get(array)
                    .map(|&ty| self.resolve(ty))
                    .unwrap_or(Type::Error);
                match array_ty {
                    Type::Array(_) | Type::FixedArray(_) | Type::View(_, ViewKind::Writes)
                        if self.is_place(*array) =>
                    {
                        true
                    }
                    _ => {
                        self.diagnostics.push(
                            Diagnostic::new(
                                ErrorName::NotAssignable,
                                "`take` cannot change this element".to_owned(),
                                span,
                                "not a writable place".to_owned(),
                            )
                            .with_help(
                                "call `take` on an optional field or owning variable".to_owned(),
                            ),
                        );
                        false
                    }
                }
            }
            _ => {
                let what = if matches!(self.tree.expr(object), Expr::Call { .. }) {
                    "the result of a call"
                } else {
                    "this value"
                };
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::NotAssignable,
                        format!(
                            "`take` is written on an optional field or owning variable, not on \
                             {what}"
                        ),
                        span,
                        "not a place that can be left `null`".to_owned(),
                    )
                    .with_help("call `take` on an optional field or owning variable".to_owned()),
                );
                false
            }
        };
        if !ok {
            return Some(Type::Error);
        }
        self.exprs.insert(object, declared);
        let effect = Effect {
            changes: true,
            replaces: true,
            ..Effect::default()
        };
        self.effects.insert(callee, effect);
        if let Some(path) = self.lent_path(object) {
            self.forget_within(body, &path);
        }
        Some(declared)
    }
}
