//! Optional types: `T?`, `null`, and the operators for a value that may be
//! `null`.

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::source::Span;
use crate::syntax::{BinaryOp, Expr, ExprId, Name, TypeId};

use super::checker::{Body, Checker};
use super::expression::Side;
use super::object::Taker;
use super::ty::{Optional, Type};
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
pub(super) fn can_be_object(optionals: &Optionals, unions: &Unions, ty: Type) -> bool {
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
        Type::Object(_)
        | Type::Function(_)
        | Type::Promise(_)
        | Type::Array(_)
        | Type::View(..) => true,
        Type::Union(union) => unions.holds_object(union),
        _ => false,
    }
}

impl Checker<'_> {
    /// `inner` with `null` added. A type that already has it stays as it
    /// is.
    pub(super) fn optional(&mut self, inner: Type) -> Type {
        match self.resolve(inner) {
            ty @ (Type::Optional(_) | Type::Error) => ty,
            ty => Type::Optional(self.optionals.of(ty)),
        }
    }

    /// The type without `null`, for a type that has it.
    pub(super) fn without_null(&self, ty: Type) -> Type {
        match self.resolve(ty) {
            Type::Optional(optional) => self.optionals.inner(optional),
            ty => ty,
        }
    }

    /// Whether a value of the type can be an object.
    pub(super) fn holds_object(&self, ty: Type) -> bool {
        can_be_object(&self.optionals, &self.unions, self.resolve(ty))
    }

    /// The type written as `T?`, where `id` is all of it and `inner` is the
    /// `T`.
    // types #optional
    pub(super) fn optional_type(&mut self, id: TypeId, inner: TypeId) -> Type {
        let inner_span = self.tree.type_span(inner);
        match self.written_type(inner) {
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

    /// Reports a variable whose only clue to its type is `null`.
    // types #optional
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

    /// The one type of two values where one is `null` and the other is
    /// not. `expected` is the type the place around them asks for, when it
    /// asks for one.
    // types #optional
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

    /// The type of `operand!`.
    // types #optional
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

    /// The type of `left ?? right`.
    // types #optional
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

    /// The type of `left ?? right` where `right` is a literal of a type or
    /// a string that a check has ruled out of `left`: what `left` is
    /// declared to hold, which has both.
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

    /// The type of `target ??= value`, where `target` is declared as
    /// `declared`.
    // types #optional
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

    /// The type of `object?.name`.
    // types #optional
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
        self.optional_member_of(id, object, inner, name)
    }

    /// The type of `id`, the field `name` of `object` in a chain that
    /// stops at a `null`. `reached` is the type of the object where the
    /// chain has not stopped.
    // types #optional
    pub(super) fn optional_member_of(
        &mut self,
        id: ExprId,
        object: ExprId,
        reached: Type,
        name: Name,
    ) -> Type {
        // types #union-types
        let told = self.type_told_by(reached, name.symbol);
        let Some(ty) = told.or_else(|| Some(self.field(object, reached, name)?.ty)) else {
            return Type::Error;
        };
        self.chains.insert(id, ty);
        self.optional(ty)
    }

    /// Reports `===` or `!==` between `null` and a value that is never
    /// `null`, and returns whether it did.
    // types #optional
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

    /// Reports an operator for values that may be `null` on a value whose
    /// type has no `null`, or has nothing else. `rule` says what the
    /// operator does.
    // types #optional
    fn never_null(&mut self, id: ExprId, ty: Type, rule: &str, help: &str) -> Type {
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

    /// Reports `object.name` where `object`, a `ty`, may be `null`.
    // types #optional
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
}
