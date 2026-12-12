//! The type of each expression.

use std::mem;
use std::ops::RangeInclusive;

use crate::flow::Effect;
use crate::names::{Builtin, Definition, Generic, Global, VariableId};
use jolt_syntax::diagnostic::{Diagnostic, Edit, ErrorName};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{
    Argument, AssignOp, BinaryOp, Expr, ExprId, FunctionId, ItemKind, Name, PostfixOp, Stmt,
    UnaryOp,
};

use super::callback::Passing;
use super::checker::{Body, Checker};
use super::conversion;
use super::object::{Taker, Used};
use super::ty::{Integer, Type, ViewKind};

/// Where a condition is written, which decides the help its error gives.
#[derive(Debug, Clone, Copy)]
pub(super) enum Asked {
    Test,
    Not,
    Logical(BinaryOp),
}

/// One side of an operator and its type.
pub(super) type Side = (ExprId, Type);

/// A call of a declared function.
pub(super) struct Call {
    pub span: Span,
    pub callee_span: Span,
    pub function: FunctionId,
    pub id: ExprId,
    pub used: bool,
}

impl Checker<'_> {
    pub(super) fn value(&mut self, body: &mut Body, id: ExprId) -> Type {
        self.value_for(body, id, None)
    }

    pub(super) fn value_for(
        &mut self,
        body: &mut Body,
        id: ExprId,
        expected: Option<Type>,
    ) -> Type {
        // ownership #6
        if let Some(ty) = self.function_to_keep(body, id, expected) {
            return ty;
        }
        let ty = self.expr_for(body, id, expected);
        if ty != Type::Void {
            return ty;
        }
        self.diagnostics.push(Diagnostic::new(
            ErrorName::NoValue,
            "this call returns nothing, and a value is needed here".to_owned(),
            self.tree.expr_span(id),
            "gives no value".to_owned(),
        ));
        Type::Error
    }

    /// Checks that an expression has the type its place asks for, and
    /// returns whether it has. `because` gives the place that asks, and is
    /// called only for a message, with the expected type as the message
    /// names it.
    pub(super) fn expect(
        &mut self,
        body: &mut Body,
        id: ExprId,
        expected: Type,
        because: impl FnOnce(&str) -> (Span, String),
    ) -> bool {
        let found = self.value_for(body, id, Some(expected));
        self.expect_found(id, found, expected, because)
    }

    pub(super) fn expect_found(
        &mut self,
        id: ExprId,
        found: Type,
        expected: Type,
        because: impl FnOnce(&str) -> (Span, String),
    ) -> bool {
        if self.fit(id, found, expected) {
            return true;
        }
        let (expected, found) = (self.resolve(expected), self.resolve(found));
        // types #a-part-of-an-array-is-a-view
        if let (Type::Array(wanted), Type::View(viewed, _)) = (expected, found)
            && wanted == viewed
        {
            self.view_kept(self.tree.expr_span(id), "kept");
            return false;
        }
        if let (Type::View(wanted, ViewKind::Writes), Type::Array(given) | Type::View(given, _)) =
            (expected, found)
            && wanted == given
        {
            self.mut_view_wanted(id, found);
            return false;
        }
        let (span, text) = because(&self.described(expected));
        let found_described = match self.set_in(expected) {
            Some(_) => self.value_described(id, found),
            None => self.described(found),
        };
        let mut diagnostic = Diagnostic::new(
            ErrorName::TypeMismatch,
            format!(
                "expected {}, found {found_described}",
                self.described(expected)
            ),
            self.tree.expr_span(id),
            format!("this is {found_described}"),
        )
        .with_secondary(span, text);
        // types #union-types
        if found == Type::String {
            diagnostic = self.with_strings_that_fit(diagnostic, id, expected);
        }
        if !matches!(self.without_null(expected), Type::Union(_)) {
            diagnostic = self.with_typeof_help(diagnostic, id, found, expected);
        }
        diagnostic = self.with_objects_that_fit(diagnostic, expected, found);
        // objects #interfaces-with-methods
        diagnostic = self.with_what_lacks(diagnostic, found, expected);
        // types #numbers
        if let (Type::Integer(integer), true) = (expected, found.is_number()) {
            diagnostic = diagnostic.with_help(format!(
                "`as {}` converts it, and stops the program when the value does not fit",
                integer.name()
            ));
        }
        if expected == Type::F32 && found.is_number() {
            let help = "`as f32` converts it to the nearest `f32`";
            diagnostic = diagnostic.with_help(help.to_owned());
        }
        // types #strings
        if expected == Type::StringPos && found.is_number() && found != Type::Error {
            let help = "a position in a string is not a number: `indexOf` gives one, and so \
                        do `start`, `end`, `next` and `prev`";
            diagnostic = diagnostic.with_help(help.to_owned());
        }
        // types #optional
        let takes_null = matches!(expected, Type::Optional(_) | Type::Null);
        match found {
            Type::Optional(_) if !takes_null => {
                let help = "check it against `null` first, or give a value to use in its place \
                            with `??`";
                diagnostic = diagnostic.with_help(help.to_owned());
            }
            Type::Null if !takes_null => {
                diagnostic = diagnostic.with_help(format!(
                    "a place that holds `null` has a type written with `?`, as in `{}?`",
                    self.type_text(expected)
                ));
            }
            // concurrency #starting-tasks
            Type::Promise(_) if !matches!(expected, Type::Promise(_)) => {
                let help = "`await` before it waits for the task and gives what the task gives";
                diagnostic = diagnostic.with_help(help.to_owned());
            }
            found if expected == Type::Null && found != Type::Error => {
                diagnostic = diagnostic.with_help(format!(
                    "a place that holds both has a type written with `?`, as in `{}?`",
                    self.type_text(self.without_null(found))
                ));
            }
            _ => {}
        }
        self.diagnostics.push(diagnostic);
        false
    }

    pub(super) fn unused(&mut self, body: &mut Body, id: ExprId) {
        match self.tree.expr(id) {
            Expr::Call { .. } => {
                let ty = self
                    .outcome_made(body, id, None)
                    .or_else(|| self.array_fill_called(body, id, None))
                    .or_else(|| self.new_array_fill_called(body, id, None))
                    .unwrap_or_else(|| self.call(body, id, false));
                self.exprs.insert(id, ty);
                self.unused_promise(body.function, id, ty);
                self.unused_result(id, ty);
            }
            // A promise that is assigned is kept by what it is assigned
            // to.
            Expr::Assign { .. } => {
                self.expr(body, id);
            }
            _ => {
                let ty = self.expr(body, id);
                self.unused_promise(body.function, id, ty);
                self.unused_result(id, ty);
            }
        }
    }

    pub(super) fn expr(&mut self, body: &mut Body, id: ExprId) -> Type {
        self.expr_for(body, id, None)
    }

    fn expr_for(&mut self, body: &mut Body, id: ExprId, expected: Option<Type>) -> Type {
        let ty = match self.tree.expr(id) {
            // errors #returning-a-result
            Expr::Call { .. } => self
                .outcome_made(body, id, expected)
                .or_else(|| self.array_fill_called(body, id, expected))
                .or_else(|| self.new_array_fill_called(body, id, expected))
                .unwrap_or_else(|| self.call(body, id, true)),
            // types #arrays-map-and-set
            Expr::Array(elements) => self.array_written(body, id, elements, expected),
            Expr::Object(properties) => {
                let expected = match expected.map(|expected| self.without_null(expected)) {
                    // objects #classes
                    // An object of a class is made by `new`.
                    Some(Type::Object(object)) if self.is_made_by_class(object) => None,
                    Some(Type::Object(object)) => Some(object),
                    Some(expected) => self.object_made_for(body, expected, properties),
                    None => None,
                };
                self.object_literal(body, id, properties, expected)
            }
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => self.conditional(body, [*condition, *then, *otherwise], expected),
            // objects #generics
            Expr::New { .. } => self.made_with_new(body, id, expected),
            Expr::String(_) => {
                let in_set = expected.and_then(|expected| self.literal_in_set(id, expected));
                in_set.unwrap_or_else(|| self.expr_type(body, id))
            }
            _ => self.expr_type(body, id),
        };
        self.exprs.insert(id, ty);
        ty
    }

    fn expr_type(&mut self, body: &mut Body, id: ExprId) -> Type {
        let span = self.tree.expr_span(id);
        match self.tree.expr(id) {
            Expr::Error => Type::Error,
            Expr::Number(symbol) => self.number_literal(id, self.tree.text(*symbol)),
            Expr::String(symbol) => self.string_literal(span, self.tree.text(*symbol)),
            Expr::Bool(_) => Type::Boolean,
            Expr::Name(_) => self.name(body, id),
            Expr::Unary { op, operand } => self.unary(body, id, *op, *operand),
            Expr::Postfix { op, operand } => match op {
                PostfixOp::Increment => self.step(body, *operand, "++"),
                PostfixOp::Decrement => self.step(body, *operand, "--"),
                PostfixOp::NonNull => self.non_null(body, *operand),
            },
            Expr::Binary { op, left, right } => self.binary(body, id, *op, *left, *right),
            Expr::Assign { op, target, value } => self.assign(body, span, *op, *target, *value),
            Expr::Call { .. } | Expr::Object(_) | Expr::Conditional { .. } => Type::Error,
            Expr::Null => Type::Null,
            Expr::This => self.this(body, id),
            Expr::Template { strings, values } => self.template(body, strings, values),
            Expr::Array(elements) => self.array_written(body, id, elements, None),
            Expr::Function(_) => self.function_to_keep(body, id, None).unwrap_or(Type::Error),
            Expr::As { value, ty } => self.conversion(body, *value, *ty),
            // errors #catch-deal-with-it-here
            Expr::Catch { call, handler } => self.caught(body, id, *call, handler),
            // types #enums
            Expr::Member { object, name, .. } if self.is_enum(*object) => {
                self.enum_member(id, *object, *name)
            }
            Expr::Member {
                object,
                name,
                optional: true,
            } => self.optional_member(body, id, *object, *name),
            Expr::Member { object, name, .. } => self.member(body, id, *object, *name),
            Expr::Index {
                object,
                index,
                optional: false,
            } => self.indexed(body, id, *object, *index),
            Expr::Index {
                object,
                index,
                optional: true,
            } => self.optional_indexed(body, id, *object, *index),
            Expr::New { .. } => self.made_with_new(body, id, None),
        }
    }

    fn made_with_new(&mut self, body: &mut Body, id: ExprId, expected: Option<Type>) -> Type {
        let Expr::New {
            callee,
            type_args,
            args,
        } = self.tree.expr(id)
        else {
            unreachable!("a `new` is checked as one");
        };

        // concurrency #two-ways-for-tasks-to-exchange-data
        if self.names.definition(*callee) == Some(Definition::Global(Global::Library))
            && matches!(self.tree.expr(*callee), Expr::Name(name) if self.tree.text(*name) == "Channel")
        {
            return self.channel_made(body, id, type_args, args);
        }
        if self.names.definition(*callee) == Some(Definition::Global(Global::Library))
            && matches!(self.tree.expr(*callee), Expr::Name(name) if self.tree.text(*name) == "Shared")
        {
            return self.shared_made(body, id, type_args, args, expected);
        }
        if self.names.definition(*callee) == Some(Definition::Global(Global::Library))
            && matches!(self.tree.expr(*callee), Expr::Name(name) if self.tree.text(*name) == "Array")
        {
            return self.new_array_bare(body, id, args);
        }
        if self.names.definition(*callee) == Some(Definition::Global(Global::Library))
            && matches!(self.tree.expr(*callee), Expr::Name(name) if self.tree.text(*name) == "TaskGroup")
        {
            return self.task_group_made(body, id, args);
        }
        if self.names.definition(*callee) == Some(Definition::Builtin(Builtin::Atomic)) {
            return self.atomic_made(body, id, type_args, args, expected);
        }
        if self.names.definition(*callee) == Some(Definition::Builtin(Builtin::Arena)) {
            return self.arena_made(body, id, type_args, args);
        }

        let generic = match self.names.definition(*callee) {
            Some(Definition::Item(class)) => match self.tree.stmt(class) {
                Stmt::Item(item) => matches!(&item.kind,
                    ItemKind::Class(class) if !class.type_params.is_empty()),
                _ => false,
            },
            _ => false,
        };
        match type_args.first() {
            Some(&first) if !generic => self.unbuilt(self.tree.type_span(first), "type arguments"),
            _ => self.new_object(body, id, *callee, args, expected),
        }
    }

    /// The type of `condition ? then : otherwise`, with the three in
    /// `parts`. `expected` is the type the place around it asks for, when
    /// it asks for one.
    // basics #operators
    fn conditional(&mut self, body: &mut Body, parts: [ExprId; 3], expected: Option<Type>) -> Type {
        let [condition, then, otherwise] = parts;
        self.condition(body, condition, Asked::Test);
        let shown = self.shown(condition);
        let before = body.known.clone();
        body.known.extend(shown.when_true);
        let then = (then, self.value_for(body, then, expected));
        let after_then = mem::replace(&mut body.known, before);
        body.known.extend(shown.when_false);
        let otherwise = (otherwise, self.value_for(body, otherwise, expected));
        body.known.retain(|fact| after_then.contains(fact));

        let common = match self.common(then, otherwise) {
            Some(ty) => Some(ty),
            None => match self.common_with_null(then, otherwise, expected) {
                Some(ty) => Some(ty),
                None => self.common_in_union(then, otherwise, expected),
            },
        };
        match common {
            Some(ty) => ty,
            None => {
                self.two_types("both results of `? :` have one type", then, otherwise);
                Type::Error
            }
        }
    }

    fn name(&mut self, body: &mut Body, id: ExprId) -> Type {
        let span = self.tree.expr_span(id);
        match self.names.definition(id) {
            Some(Definition::Variable(variable)) => {
                let unbuilt = self.closure_as_value(id);
                if let Some(ty) = unbuilt.or_else(|| self.callback_as_value(id, variable)) {
                    return ty;
                }
                self.check_given(body, id);
                if self.property_parameters.contains(&variable) {
                    self.field_parameter_used(id, variable);
                }
                self.narrowed(body, id, self.variable_type(variable))
            }
            Some(Definition::Function(_)) => {
                self.function_to_keep(body, id, None).unwrap_or(Type::Error)
            }
            Some(Definition::Global(Global::Console)) => {
                self.unbuilt(span, "`console` used as a value")
            }
            Some(Definition::Global(Global::Library)) => {
                let Expr::Name(name) = self.tree.expr(id) else {
                    unreachable!("a name is checked as one");
                };
                let text = self.tree.text(*name);
                if conversion::number_type_named(text).is_some() {
                    self.type_as_value(span, text)
                } else {
                    self.unbuilt(span, "the standard library")
                }
            }
            Some(Definition::Item(_)) if self.is_enum(id) => {
                self.unbuilt(span, "an `enum` used as a value")
            }
            Some(Definition::Item(stmt)) if self.names.namespace(stmt).is_some() => {
                self.unbuilt(span, "a module namespace used as a value")
            }
            Some(Definition::Builtin(builtin)) => {
                self.unbuilt(span, &format!("`{}` used as a value", builtin.name()))
            }
            // The declaration behind the name, or the name itself, has the
            // error.
            Some(Definition::Item(_)) | None => Type::Error,
        }
    }

    pub(super) fn variable_type(&self, variable: VariableId) -> Type {
        self.variables
            .get(&variable)
            .copied()
            .unwrap_or(Type::Error)
    }

    fn unary(&mut self, body: &mut Body, id: ExprId, op: UnaryOp, operand: ExprId) -> Type {
        match op {
            UnaryOp::Not => {
                self.condition(body, operand, Asked::Not);
                Type::Boolean
            }
            UnaryOp::Negate | UnaryOp::Plus => {
                let text = if op == UnaryOp::Negate { "-" } else { "+" };
                let side = (operand, self.value(body, operand));
                let side = self.enum_as_value(side);
                if !self.is_number(text, side) {
                    return Type::Error;
                }
                if op == UnaryOp::Negate {
                    self.negated_literal(id, operand);
                    if !self.literals.contains_key(&id) {
                        self.unchecked_negations.push(operand);
                    }
                }
                side.1
            }
            UnaryOp::BitNot => {
                let side = (operand, self.value(body, operand));
                self.bit_not(side)
            }
            UnaryOp::Increment => self.step(body, operand, "++"),
            UnaryOp::Decrement => self.step(body, operand, "--"),
            UnaryOp::Typeof => self.type_of(body, operand),
            UnaryOp::Await => self.awaited(body, id, operand),
            // errors #try-pass-the-error-up
            UnaryOp::Try => self.tried(body, id, operand),
            UnaryOp::Unsafe => {
                let was = body.in_unsafe;
                body.in_unsafe = true;
                let ty = self.expr(body, operand);
                body.in_unsafe = was;
                ty
            }
            UnaryOp::Mut => self.mut_view(body, id, operand),
        }
    }

    fn binary(
        &mut self,
        body: &mut Body,
        id: ExprId,
        op: BinaryOp,
        left: ExprId,
        right: ExprId,
    ) -> Type {
        match op {
            BinaryOp::And | BinaryOp::Or => {
                self.condition(body, left, Asked::Logical(op));
                // The right side runs only when the left one has not
                // decided the answer.
                let shown = self.shown(left);
                let before = body.known.clone();
                let where_right_runs = match op {
                    BinaryOp::And => &shown.when_true,
                    _ => &shown.when_false,
                };
                body.known.extend(where_right_runs.iter().cloned());
                self.condition(body, right, Asked::Logical(op));
                body.known.retain(|fact| before.contains(fact));
                self.keep_shown(id, op, shown, right);
                return Type::Boolean;
            }
            BinaryOp::NullishOr => return self.nullish_or(body, left, right),
            BinaryOp::Instanceof => return self.instance_of(body, id, left, right),
            _ => {}
        }
        let asks_about_null = matches!(op, BinaryOp::Equal | BinaryOp::NotEqual)
            && [left, right]
                .iter()
                .any(|&side| matches!(self.tree.expr(side), Expr::Null));
        let (left_ty, right_ty) = if asks_about_null {
            let left_ty = self.value_before_null_check(body, left);
            (left_ty, self.value_before_null_check(body, right))
        } else {
            let left_ty = self.value(body, left);
            let compares = matches!(op, BinaryOp::Equal | BinaryOp::NotEqual);
            let asked_for = compares
                .then(|| {
                    let as_object = self.object_compared_with(left_ty, right);
                    as_object.or_else(|| self.array_compared_with(left_ty, right))
                })
                .flatten();
            (left_ty, self.value_for(body, right, asked_for))
        };
        if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
            self.compared_as_it_is(left, &[right]);
            let (left, right) = ((left, left_ty), (right, right_ty));
            if let Some(types) = self.compared_with_string_set(op, left, right) {
                let (left_ty, right_ty) = types;
                return self.operator(op, (left.0, left_ty), (right.0, right_ty));
            }
        }
        self.operator(op, (left, left_ty), (right, right_ty))
    }

    fn operator(&mut self, op: BinaryOp, left: Side, right: Side) -> Type {
        let (left, right) = match op {
            BinaryOp::Equal | BinaryOp::NotEqual => (left, right),
            _ => (self.enum_as_value(left), self.enum_as_value(right)),
        };
        let both = (self.resolve(left.1), self.resolve(right.1));
        match op {
            BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Remainder
            | BinaryOp::Power => {
                if op == BinaryOp::Add && Self::joins(both) {
                    return self.joined("`+` beside a string", &[left, right]);
                }
                let left_fits = self.is_number(op.text(), left);
                let right_fits = self.is_number(op.text(), right);
                if !left_fits || !right_fits {
                    return Type::Error;
                }
                if op == BinaryOp::Divide && !self.both_f32(left, right) {
                    return Type::Number;
                }
                self.one_number_type(op, left, right)
            }
            BinaryOp::Less | BinaryOp::Greater | BinaryOp::LessEqual | BinaryOp::GreaterEqual => {
                // objects #built-in-interfaces
                if self.are_ordered((left.1, right.1)) {
                    return Type::Boolean;
                }
                let parameter = [left, right].into_iter().find(|side| {
                    matches!(self.resolve(side.1), Type::Object(object) if self.is_type_parameter(object))
                });
                if parameter.is_some() {
                    self.not_promised(op.text(), "put in order", "Comparable", left, right);
                    return Type::Boolean;
                }
                let both = (self.as_string(left), self.as_string(right));
                if matches!(both, (Type::StringPos, _) | (_, Type::StringPos)) {
                    let known = both.0 != Type::Error && both.1 != Type::Error;
                    if both.0 != both.1 && known {
                        let rule = format!("`{}` compares two positions in a string", op.text());
                        self.two_types(&rule, left, right);
                    }
                } else if matches!(both, (Type::String, _) | (_, Type::String)) {
                    let known = both.0 != Type::Error && both.1 != Type::Error;
                    if both.0 != both.1 && known {
                        let rule = format!("`{}` compares two numbers or two strings", op.text());
                        self.two_types(&rule, left, right);
                    }
                } else {
                    let rule = format!("`{}` compares two numbers or two strings", op.text());
                    if self.takes_number(&rule, left) & self.takes_number(&rule, right) {
                        self.one_number_type(op, left, right);
                    }
                }
                Type::Boolean
            }
            BinaryOp::Equal | BinaryOp::NotEqual => {
                if self.not_for_function("compared", left)
                    || self.not_for_function("compared", right)
                    || (!matches!(both, (Type::Null, _) | (_, Type::Null))
                        && (self.not_with_function_in(left) || self.not_with_function_in(right)))
                {
                } else if !matches!(both, (Type::Null, _) | (_, Type::Null))
                    && [left, right]
                        .iter()
                        .any(|side| self.is_not_compared(side.1))
                {
                    self.not_promised(op.text(), "compared", "Equatable", left, right);
                } else if self.search_compared_with_minus_one(left, right) {
                } else if both.0.is_number() && both.1.is_number() {
                    self.one_number_type(op, left, right);
                } else if self.never_equals_null(op, left, right)
                    || self.enum_beside_other_type(op, left, right)
                {
                } else if self.common(left, right).is_none() {
                    let rule = format!("`{}` compares two values of one type", op.text());
                    self.two_types(&rule, left, right);
                }
                Type::Boolean
            }
            BinaryOp::BitOr | BinaryOp::BitXor | BinaryOp::BitAnd => {
                self.bit_operator(op.text(), left, right)
            }
            BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::ShiftRightUnsigned => {
                self.shift(op.text(), left, right)
            }
            BinaryOp::And | BinaryOp::Or | BinaryOp::NullishOr | BinaryOp::Instanceof => {
                Type::Error
            }
        }
    }

    fn not_promised(&mut self, op: &str, done: &str, interface: &str, left: Side, right: Side) {
        let is_parameter = |checker: &Self, side: &Side| matches!(checker.resolve(side.1), Type::Object(object) if checker.is_type_parameter(object));
        let (id, ty) = if is_parameter(self, &left) {
            left
        } else {
            right
        };
        let parameter = self.type_text(ty);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::InvalidOperand,
                format!(
                    "`{op}` needs values that can be {done}, and nothing says a `{parameter}` can"
                ),
                self.tree.expr_span(id),
                format!("this is a `{parameter}`"),
            )
            .with_help(format!(
                "write the type parameter as `{parameter} extends {interface}`, and the \
                 function is used only with types that can"
            )),
        );
    }

    fn one_number_type(&mut self, op: BinaryOp, left: Side, right: Side) -> Type {
        match self.common(left, right) {
            Some(ty) => ty,
            None => {
                self.two_number_types(op.text(), left, right);
                Type::Error
            }
        }
    }

    fn is_number(&mut self, op: &str, side: Side) -> bool {
        self.takes_number(&format!("`{op}` works on numbers"), side)
    }

    fn takes_number(&mut self, rule: &str, side: Side) -> bool {
        let (id, ty) = side;
        let ty = self.resolve(ty);
        if ty.is_number() {
            return true;
        }
        let diagnostic = Diagnostic::new(
            ErrorName::InvalidOperand,
            format!("{rule}, and this is {}", self.described(ty)),
            self.tree.expr_span(id),
            format!("this is {}", self.described(ty)),
        );
        let mut diagnostic = self.with_typeof_help(diagnostic, id, ty, Type::Number);
        if ty == Type::StringPos {
            let help = "`next` and `prev` move a position by one character, as in \
                        `text.next(at)`";
            diagnostic = diagnostic.with_help(help.to_owned());
        }
        self.diagnostics.push(diagnostic);
        false
    }

    /// Reports two places that must have one type and do not.
    pub(super) fn two_types(&mut self, rule: &str, first: Side, second: Side) {
        let diagnostic = self.of_two_types(rule, first, second);
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn of_two_types(&self, rule: &str, first: Side, second: Side) -> Diagnostic {
        let (first_described, second_described) =
            (self.described(first.1), self.described(second.1));
        let diagnostic = Diagnostic::new(
            ErrorName::TypeMismatch,
            format!("{rule}, and these are {first_described} and {second_described}"),
            self.tree.expr_span(second.0),
            format!("this is {second_described}"),
        );
        let first_span = self.tree.expr_span(first.0);
        diagnostic.with_secondary(first_span, format!("this is {first_described}"))
    }

    // types #conditions
    pub(super) fn condition(&mut self, body: &mut Body, id: ExprId, asked: Asked) {
        // An object or `null` is asked whether it is there, also where a
        // check has shown that already.
        let declared = self.value_before_null_check(body, id);
        if let Type::Optional(_) = self.resolve(declared)
            && self.holds_object(declared)
        {
            return;
        }
        let ty = self.narrowed(body, id, declared);
        self.exprs.insert(id, ty);
        let ty = self.resolve(ty);
        if matches!(ty, Type::Boolean | Type::Error) {
            return;
        }
        let span = self.tree.expr_span(id);
        let diagnostic = Diagnostic::new(
            ErrorName::NotACondition,
            format!(
                "a condition is a `boolean`, and this is {}",
                self.described(ty)
            ),
            span,
            format!("this is {}", self.described(ty)),
        );
        let empty = match ty {
            Type::Number | Type::F32 | Type::Integer(_) | Type::Undecided(_) => "0",
            Type::String => "\"\"",
            Type::Optional(_) => "null",
            Type::Boolean
            | Type::StringPos
            | Type::Object(_)
            | Type::Array(_)
            | Type::FixedArray(_)
            | Type::View(..)
            | Type::StringSet(_)
            | Type::Union(_)
            | Type::Enum(_)
            | Type::Function(_)
            | Type::Promise(_)
            | Type::Channel(_)
            | Type::Shared(_)
            | Type::Weak(_)
            | Type::TaskGroup
            | Type::Pointer(_)
            | Type::Atomic(_)
            | Type::Arena
            | Type::Null
            | Type::Void
            | Type::Error => {
                self.diagnostics.push(diagnostic);
                return;
            }
        };
        let diagnostic = match asked {
            Asked::Test if self.binds_tighter_than_comparison(id) => {
                let edit = Edit {
                    span: Span::new(span.end, span.end),
                    replacement: format!(" !== {empty}"),
                };
                diagnostic.with_fix(format!("compare it with `{empty}`"), vec![edit])
            }
            Asked::Test => diagnostic.with_help(format!("compare it with `{empty}`")),
            Asked::Not => {
                diagnostic.with_help(format!("write `=== {empty}` after it in place of the `!`"))
            }
            Asked::Logical(BinaryOp::Or) => diagnostic.with_help(
                "use `??` to fall back from `null`, or compare each side with a value".to_owned(),
            ),
            Asked::Logical(_) => {
                diagnostic.with_help(format!("compare each side, as in `count !== {empty}`"))
            }
        };
        self.diagnostics.push(diagnostic);
    }

    fn binds_tighter_than_comparison(&self, id: ExprId) -> bool {
        matches!(
            self.tree.expr(id),
            Expr::Name(_) | Expr::Member { .. } | Expr::Index { .. } | Expr::Call { .. }
        )
    }

    fn assign(
        &mut self,
        body: &mut Body,
        span: Span,
        op: AssignOp,
        target: ExprId,
        value: ExprId,
    ) -> Type {
        let (declared, variable) = self.assign_target(body, target);
        // Giving a member with a setter a value is a call of the setter,
        // and gives no value itself.
        if let Some(setter) = self.setter_of(target) {
            if op != AssignOp::Assign {
                let what = "changing a value through a getter and a setter in one step";
                self.value(body, value);
                return self.unbuilt(span, what);
            }
            let tree = self.tree;
            self.expect(body, value, declared, |described| {
                (
                    tree.expr_span(target),
                    format!("the setter takes {described}"),
                )
            });
            let args = [Argument {
                spread: false,
                value,
            }];
            self.lent(body, target, setter, &args);
            return Type::Void;
        }
        if op == AssignOp::Binary(BinaryOp::NullishOr) {
            self.kept_while_assigned(target, value);
            self.keeps_its_object(target, declared, variable);
            return self.assign_if_null(body, target, declared, value);
        }
        // An operator works on the value the target holds where it stands.
        let target_ty = match op {
            AssignOp::Assign => declared,
            AssignOp::Binary(_) => {
                self.check_given(body, target);
                let ty = self.narrowed(body, target, declared);
                self.exprs.insert(target, ty);
                ty
            }
        };
        self.kept_while_assigned(target, value);
        match op {
            AssignOp::Assign => {
                self.keeps_its_object(target, target_ty, variable);
                let names = self.names;
                let tree = self.tree;
                let fits = self.expect(body, value, target_ty, |described| {
                    let name = variable.map(|variable| names.variable(variable).name);
                    match name {
                        Some(name) => {
                            let text = tree.text(name.symbol);
                            (name.span, format!("`{text}` is {described}"))
                        }
                        None => (tree.expr_span(target), format!("this is {described}")),
                    }
                });
                if fits {
                    self.takes(value, target_ty, Taker::Place);
                }
                self.given(body, self.read_path(target), declared, value);
            }
            AssignOp::Binary(op @ (BinaryOp::And | BinaryOp::Or)) => {
                self.condition(body, target, Asked::Logical(op));
                // The value is worked out only when the target has not
                // decided the answer.
                let before = body.known.clone();
                self.condition(body, value, Asked::Logical(op));
                body.known.retain(|fact| before.contains(fact));
                if self.holds_object(target_ty) {
                    self.unbuilt(span, "`&&=` and `||=` on an object");
                }
            }
            AssignOp::Binary(op) => {
                let found = self.value(body, value);
                self.assign_with_operator(op, (target, target_ty), (value, found));
            }
        }
        target_ty
    }

    fn assign_with_operator(&mut self, op: BinaryOp, target: Side, value: Side) {
        let value = self.enum_as_value(value);
        let text = format!("{}=", op.text());
        let both = (self.resolve(target.1), self.resolve(value.1));
        match op {
            BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Remainder
            | BinaryOp::Power => {}
            BinaryOp::BitOr | BinaryOp::BitXor | BinaryOp::BitAnd => {
                // The result goes back into the target, so the value has
                // to become the target's type and not the other way round.
                if self.sized(&text, target, false)
                    && self.sized(&text, value, true)
                    && !self.fit(value.0, value.1, target.1)
                {
                    self.two_number_types(&text, target, value);
                }
                return;
            }
            _ => {
                self.shift(&text, target, value);
                return;
            }
        }
        if op == BinaryOp::Add && Self::joins(both) {
            if !matches!(both.0, Type::String | Type::Error) {
                self.joined_into_other_type(target);
            } else {
                self.joined("`+=` on a string", &[value]);
            }
            return;
        }
        if !(self.is_number(&text, target) & self.is_number(&text, value)) {
            return;
        }
        if op == BinaryOp::Divide && both.0 != Type::F32 {
            if self.fit(value.0, Type::Number, target.1) {
                self.fit(value.0, value.1, Type::Number);
                return;
            }
            let described = self.described(target.1);
            let diagnostic = Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("`/` gives a `number`, and this is {described}"),
                self.tree.expr_span(target.0),
                format!("{described} cannot hold the result"),
            );
            let help = "to divide whole numbers, use `div`, as in `count = count.div(2)`";
            self.diagnostics.push(diagnostic.with_help(help.to_owned()));
            return;
        }
        if !self.fit(value.0, value.1, target.1) {
            self.two_number_types(&text, target, value);
        }
    }

    // basics #variables
    fn assign_target(&mut self, body: &mut Body, target: ExprId) -> (Type, Option<VariableId>) {
        let span = self.tree.expr_span(target);
        let not_assignable = |what: String| {
            Diagnostic::new(
                ErrorName::NotAssignable,
                format!("{what} cannot be assigned"),
                span,
                "only a variable or a field can be given a new value".to_owned(),
            )
        };
        let diagnostic = match self.tree.expr(target) {
            Expr::Name(symbol) => {
                let text = self.tree.text(*symbol);
                match self.names.definition(target) {
                    Some(Definition::Variable(variable)) => {
                        let declared = self.names.variable(variable);
                        if declared.is_const {
                            // projects #modules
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
                                    format!(
                                        "`{text}` is a constant and cannot be given a new value"
                                    ),
                                    span,
                                    "changed here".to_owned(),
                                )
                                .with_secondary(
                                    declared.name.span,
                                    "declared with `const`".to_owned(),
                                )
                                .with_help(help),
                            );
                        }
                        return (self.variable_type(variable), Some(variable));
                    }
                    Some(Definition::Function(_)) => {
                        not_assignable(format!("the function `{text}`"))
                    }
                    Some(Definition::Global(_) | Definition::Builtin(_)) => {
                        not_assignable(format!("`{text}`"))
                    }
                    Some(Definition::Item(_)) | None => return (Type::Error, None),
                }
            }
            Expr::Member { object, .. } if self.is_enum(*object) => {
                not_assignable("a member of an `enum`".to_owned())
            }
            Expr::Member { object, .. }
                if self.names.is_namespace_expr(*object)
                    || matches!(self.names.definition(*object), Some(Definition::Builtin(_))) =>
            {
                not_assignable("an exported constant".to_owned())
            }
            Expr::Member { object, .. } if self.is_class(*object) => {
                not_assignable("a `static` field, which is a constant,".to_owned())
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } => return (self.field_target(body, target, *object, *name), None),
            Expr::Member { .. } => {
                let help =
                    "check the object against `null` first, and assign to its field with `.`";
                not_assignable("a field read with `?.`".to_owned()).with_help(help.to_owned())
            }
            Expr::Postfix {
                op: PostfixOp::NonNull,
                ..
            } => {
                let help = "remove the `!`: the variable or the field itself is given the value";
                not_assignable("the value that `!` gives".to_owned()).with_help(help.to_owned())
            }
            Expr::Index {
                object,
                index,
                optional: false,
            } => {
                let found = self.expr(body, *object);
                if let Type::Pointer(pointer) = self.resolve(found) {
                    return (self.pointer_index_target(body, span, pointer, *index), None);
                }
                if let Type::Object(tuple) = self.resolve(found)
                    && self.objects.is_tuple(tuple)
                {
                    let Some(slot) = self.tuple_index(body, tuple, *index) else {
                        return (Type::Error, None);
                    };
                    if !self.is_place(*object) && self.borrowed_call_in(*object).is_none() {
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::NotAssignable,
                            "an element of a tuple that has no name cannot be assigned".to_owned(),
                            self.tree.expr_span(*object),
                            "nothing holds this tuple, so the change would be lost".to_owned(),
                        ));
                    } else {
                        self.reject_module_const_mutation(target, *object);
                    }
                    return (self.objects.fields(tuple)[slot].ty, None);
                }
                self.array_index(body, *index);
                let mut element = match self.resolve(found) {
                    Type::FixedArray(fixed) => Some(self.fixed_arrays.element(fixed)),
                    _ => self.element_of(found),
                };
                if let Type::View(_, writes) = self.resolve(found) {
                    match writes {
                        ViewKind::Writes => element = self.elements_of(found),
                        ViewKind::Reads => self.element_of_view_assigned(target, *object),
                        ViewKind::Picks => {
                            self.not_of_lazy_view(span, "element to write by its number");
                        }
                    }
                } else if element.is_none() && self.resolve(found) != Type::Error {
                    self.diagnostics
                        .push(not_assignable("an element of this".to_owned()));
                } else {
                    self.reject_module_const_mutation(target, *object);
                }
                return (element.unwrap_or(Type::Error), None);
            }
            Expr::Index { .. } => {
                let help = "check the value against `null` first, and assign with `[...]`";
                not_assignable("an element read with `?.[`".to_owned()).with_help(help.to_owned())
            }
            Expr::Error => return (Type::Error, None),
            _ => not_assignable("this".to_owned()),
        };
        self.diagnostics.push(diagnostic);
        (Type::Error, None)
    }

    // objects #objects
    fn field_target(
        &mut self,
        body: &mut Body,
        target: ExprId,
        object: ExprId,
        name: Name,
    ) -> Type {
        self.field_about_to_be_set(object);
        let ty = self.object_of_field(body, object, name);
        if let Some(taken) = self.setter_target(body, target, ty, name) {
            return taken;
        }
        if let Type::Object(of) = self.resolve(ty) {
            self.private_field_used(body, of, name);
        }
        let used = if self.is_being_made(body, object) {
            Used::Made
        } else {
            Used::Assigned
        };
        if self.is_told_by(ty, name.symbol) {
            self.telling_field_assigned(object, ty, name);
            return Type::Error;
        }
        let Some(field) = self.field_used(object, ty, name, used) else {
            return Type::Error;
        };
        if !self.is_place(object) && self.borrowed_call_in(object).is_none() {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::NotAssignable,
                "a field of an object that has no name cannot be assigned".to_owned(),
                self.tree.expr_span(object),
                "nothing holds this object, so the change would be lost".to_owned(),
            ));
        } else {
            self.reject_module_const_mutation(target, object);
        }
        field.ty
    }

    pub(super) fn module_const_root(&self, mut id: ExprId) -> Option<VariableId> {
        loop {
            match self.tree.expr(id) {
                Expr::Name(_) => {
                    return match self.names.definition(id) {
                        Some(Definition::Variable(variable))
                            if self.constants.contains_key(&variable) =>
                        {
                            Some(variable)
                        }
                        _ => None,
                    };
                }
                Expr::Member { object, .. } => {
                    if let Some(Definition::Variable(variable)) = self.names.definition(id)
                        && self.constants.contains_key(&variable)
                    {
                        return Some(variable);
                    }
                    id = *object;
                }
                Expr::Index { object, .. } => id = *object,
                Expr::Postfix {
                    op: PostfixOp::NonNull,
                    operand,
                } => id = *operand,
                _ => return None,
            }
        }
    }

    pub(super) fn reject_module_const_mutation(&mut self, target: ExprId, object: ExprId) {
        let Some(variable) = self.module_const_root(object) else {
            return;
        };
        let declared = self.names.variable(variable);
        let text = self.tree.text(declared.name.symbol);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::AssignToConst,
                format!("`{text}` is a module-level constant and cannot be changed"),
                self.tree.expr_span(target),
                "changed here".to_owned(),
            )
            .with_secondary(declared.name.span, "declared with `const`".to_owned())
            .with_help(
                "copy the constant into a local `let` variable if you need to change it".to_owned(),
            ),
        );
    }

    pub(super) fn is_place(&self, id: ExprId) -> bool {
        match self.tree.expr(id) {
            Expr::Name(_) | Expr::This => true,
            Expr::Member { object, .. } | Expr::Index { object, .. } => self.is_place(*object),
            Expr::Postfix {
                op: PostfixOp::NonNull,
                operand,
            } => self.is_place(*operand),
            _ => false,
        }
    }

    // ownership #1
    pub(super) fn keeps_its_object(
        &mut self,
        target: ExprId,
        ty: Type,
        variable: Option<VariableId>,
    ) {
        let parameter = variable.filter(|variable| self.parameters.contains(variable));
        let Some(parameter) = parameter.filter(|_| self.holds_object(ty)) else {
            return;
        };
        // ownership #2
        // A parameter written `own` holds an object the function owns.
        if !self.flows.is_lent_parameter(parameter) {
            return;
        }
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::NotAssignable,
                "a parameter that holds an object cannot be given a new one".to_owned(),
                self.tree.expr_span(target),
                "the object belongs to the caller".to_owned(),
            )
            .with_help("change its fields, or return the new object".to_owned()),
        );
    }

    fn step(&mut self, body: &mut Body, operand: ExprId, op: &str) -> Type {
        let (declared, _) = self.assign_target(body, operand);
        self.check_given(body, operand);
        let ty = self.narrowed(body, operand, declared);
        self.exprs.insert(operand, ty);
        if self.is_number(op, (operand, ty)) {
            ty
        } else {
            Type::Error
        }
    }

    fn call(&mut self, body: &mut Body, id: ExprId, used: bool) -> Type {
        let span = self.tree.expr_span(id);
        let Expr::Call {
            callee,
            type_args,
            args,
            optional,
        } = self.tree.expr(id)
        else {
            return Type::Error;
        };
        let callee = *callee;
        if *optional {
            return self.optional_call(body, id, callee, args);
        }
        let callee_span = self.tree.expr_span(callee);
        // A function the file declares with type parameters takes them.
        let generic = match self.names.definition(callee) {
            Some(Definition::Function(function)) => {
                !self.tree.function(function).type_params.is_empty()
            }
            Some(Definition::Builtin(
                Builtin::SizeOf
                | Builtin::AlignOf
                | Builtin::MemAlloc
                | Builtin::MemRealloc
                | Builtin::Asm,
            )) => true,
            _ => matches!(
                self.tree.expr(callee),
                Expr::Member { name, .. }
                    if matches!(
                        self.tree.text(name.symbol),
                        "cast" | "alloc" | "null" | "fromAddress" | "call"
                    )
            ),
        };
        if let (Some(&first), false) = (type_args.first(), generic) {
            return self.unbuilt(self.tree.type_span(first), "type arguments");
        }
        if self.cleanup_called(callee) {
            return Type::Error;
        }
        if let Some(Definition::Builtin(builtin @ (Builtin::SizeOf | Builtin::AlignOf))) =
            self.names.definition(callee)
        {
            return self.layout_query_called(body, id, builtin, type_args, args);
        }
        if let Some(Definition::Builtin(Builtin::MemAlloc)) = self.names.definition(callee) {
            return self.mem_alloc_called(body, id, type_args, args);
        }
        if let Some(Definition::Builtin(Builtin::MemRealloc)) = self.names.definition(callee) {
            return self.mem_realloc_called(body, id, type_args, args);
        }
        if let Some(Definition::Builtin(Builtin::MemFree)) = self.names.definition(callee) {
            return self.mem_free_called(body, id, type_args, args);
        }
        if let Some(Definition::Builtin(Builtin::Asm)) = self.names.definition(callee) {
            return self.asm_called(body, id, type_args, args);
        }
        if self.names.is_json_parse(callee) {
            return self.json_parse_called(body, id, type_args, args);
        }
        if self.names.is_json_stringify(callee) {
            return self.json_stringify_called(body, id, type_args, args);
        }
        // A `static` method is called by its name on its class.
        if let (Expr::Member { object, name, .. }, Some(function)) =
            (self.tree.expr(callee), self.names.function_called(callee))
        {
            if self.extern_functions.contains(&function) {
                self.require_unsafe(body, span, "calling an `@extern(\"C\")` function");
            }
            self.static_method_called(body, *object, *name);
            let call = Call {
                span,
                callee_span: name.span,
                function,
                id,
                used,
            };
            return self.call_function(body, call, args);
        }
        match self.tree.expr(callee) {
            Expr::Name(symbol) => {
                let text = self.tree.text(*symbol);
                match self.names.definition(callee) {
                    // projects #the-standard-library
                    Some(Definition::Function(function)) if self.names.is_timeout(callee) => {
                        self.timeout_called(body, id, function, args)
                    }
                    Some(Definition::Function(function)) => {
                        if self.extern_functions.contains(&function) {
                            self.require_unsafe(body, span, "calling an `@extern(\"C\")` function");
                        }
                        let call = Call {
                            span,
                            callee_span,
                            function,
                            id,
                            used,
                        };
                        self.call_function(body, call, args)
                    }
                    Some(Definition::Variable(variable)) => {
                        if let Some(function) = self.names.closure_called(callee) {
                            let call = Call {
                                span,
                                callee_span,
                                function,
                                id,
                                used,
                            };
                            return self.call_function(body, call, args);
                        }
                        let declared = self.resolve(self.variable_type(variable));
                        let narrowed = self.narrowed(body, callee, declared);
                        let ty = self.resolve(narrowed);
                        if let Type::Function(callable) = ty {
                            self.exprs.insert(callee, ty);
                            return self.call_callback(body, span, variable, callable, args);
                        }
                        if ty != Type::Error {
                            let described = self.described(ty);
                            self.not_a_function(callee_span, text, &described);
                        }
                        Type::Error
                    }
                    Some(Definition::Global(Global::Console)) => {
                        self.diagnostics.push(
                            Diagnostic::new(
                                ErrorName::NotAFunction,
                                "`console` is not a function".to_owned(),
                                callee_span,
                                "called here".to_owned(),
                            )
                            .with_help("to print a line, call `console.log`".to_owned()),
                        );
                        Type::Error
                    }
                    Some(Definition::Global(Global::Library))
                        if self.names.is_spawn(self.tree, callee) =>
                    {
                        self.spawned(body, id, args)
                    }
                    // errors #containing-a-bug-to-one-task
                    Some(Definition::Global(Global::Library))
                        if self.names.is_isolate(self.tree, callee) =>
                    {
                        self.isolated(body, id, args)
                    }
                    // errors #errors-and-bugs-are-different-things
                    Some(Definition::Global(Global::Library)) if self.is_panic(id) => {
                        self.panic_called(body, id, args)
                    }
                    Some(Definition::Global(Global::Library)) => {
                        let name = Name {
                            symbol: *symbol,
                            span: callee_span,
                        };
                        match self.conversion_called(body, id, name, args) {
                            Some(ty) => ty,
                            None => self.unbuilt(callee_span, "the standard library"),
                        }
                    }
                    Some(Definition::Builtin(builtin)) => {
                        for argument in args {
                            self.value(body, argument.value);
                        }
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::NotAFunction,
                            format!("`{}` is not a function", builtin.name()),
                            callee_span,
                            "called here".to_owned(),
                        ));
                        Type::Error
                    }
                    Some(Definition::Item(_)) | None => Type::Error,
                }
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } if self.names.definition(*object) == Some(Definition::Global(Global::Console)) => {
                match self.tree.text(name.symbol) {
                    method @ ("log" | "error" | "warn" | "info" | "debug" | "trace") => {
                        self.console_log(body, method, args)
                    }
                    member => {
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::UnknownMember,
                            format!("`console` has no `{member}`"),
                            name.span,
                            "not a part of `console`".to_owned(),
                        ));
                        Type::Error
                    }
                }
            }
            Expr::Member {
                optional: false, ..
            } if matches!(
                self.names.library_member(self.tree, callee),
                Some(("Promise", _))
            ) =>
            {
                self.waited_together(body, id, callee, args)
            }
            Expr::Member {
                name,
                optional: false,
                ..
            } if matches!(
                self.names.library_member(self.tree, callee),
                Some(("Number", _))
            ) =>
            {
                self.number_asked(body, id, *name, args)
            }
            Expr::Member {
                name,
                optional: false,
                ..
            } if matches!(
                self.names.library_member(self.tree, callee),
                Some(("Math", _))
            ) =>
            {
                self.math_called(body, id, *name, args)
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } if matches!(
                self.names.definition(*object),
                Some(Definition::Builtin(
                    Builtin::Wrap | Builtin::Clamp | Builtin::Safe
                ))
            ) =>
            {
                let Some(Definition::Builtin(builtin)) = self.names.definition(*object) else {
                    unreachable!("checked by match guard");
                };
                self.integer_math_called(body, id, builtin, *name, args)
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } if self.names.definition(*object) == Some(Definition::Builtin(Builtin::Pointer)) => {
                self.pointer_namespace_called(body, id, *name, type_args, args)
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } if self.names.definition(*object) == Some(Definition::Builtin(Builtin::Volatile)) => {
                self.volatile_namespace_called(body, id, *name, type_args, args)
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } if self.names.definition(*object) == Some(Definition::Builtin(Builtin::Arena)) => {
                self.arena_namespace_called(body, id, *name, args)
            }
            Expr::Member {
                name,
                optional: false,
                ..
            } if self.number_type_of(callee).is_some() => {
                let target = self.number_type_of(callee);
                let target = target.expect("the arm is for a number type");
                self.parse_called(body, id, (target, *name), args)
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } if self.tree.text(name.symbol) == "clone" => {
                let found = self.value(body, *object);
                if let Type::View(_, ViewKind::Picks) = self.resolve(found) {
                    let call = (id, callee, used);
                    return self.lazy_method_call(body, call, (*object, *name), args);
                }
                self.clone_of(body, span, *object, *name, args)
            }
            Expr::Member {
                object,
                name,
                optional: true,
            } if self.tree.text(name.symbol) == "clone" => {
                self.clone_where_present(body, span, *object, *name, args)
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } if self.tree.text(name.symbol) == "div" => self.div(body, span, *object, *name, args),
            // The library finds a key by its hash, which every value
            // that is compared with `===` has.
            Expr::Member {
                object,
                name,
                optional: false,
            } if self.tree.text(name.symbol) == "hash"
                && args.is_empty()
                && self.tree.library_at(name.span.start).is_some() =>
            {
                self.value(body, *object);
                self.hashes.insert(id);
                Type::Integer(Integer::U64)
            }
            // A key that is `NaN` is the key `NaN`, which `===` does not
            // say.
            Expr::Member {
                object,
                name,
                optional: false,
            } if self.tree.text(name.symbol) == "sameKey"
                && args.len() == 1
                && self.tree.library_at(name.span.start).is_some() =>
            {
                let key = self.value(body, *object);
                self.expect(body, args[0].value, key, |described| {
                    (name.span, format!("the key is {described}"))
                });
                self.same_keys.insert(id);
                Type::Boolean
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } => match self.method_call(body, id, (*object, *name), args, used) {
                Some(ty) => ty,
                None if self.chains.get(object).is_some_and(|&reached| {
                    !matches!(self.resolve(reached), Type::Optional(_))
                }) =>
                {
                    let reached = self.chains[object];
                    self.optional_method_on(body, id, callee, (*object, *name), reached, args, used)
                }
                None if self.is_channel(*object) => {
                    let method = self.channel_method_call(body, id, (*object, *name), callee, args);
                    method.unwrap_or(Type::Error)
                }
                None if self.is_task_group(*object) => {
                    self.task_group_method_call(body, id, (*object, *name), callee, args)
                }
                None if self
                    .exprs
                    .get(object)
                    .is_some_and(|&ty| self.resolve(ty) == Type::Arena) =>
                {
                    self.arena_method_call(body, id, callee, (*object, *name), type_args, args)
                }
                None if self.is_shared(*object) => {
                    let method = self.shared_method_call(body, id, (*object, *name), callee, args);
                    method.unwrap_or(Type::Error)
                }
                None => match self.optional_method_call(body, id, callee, (*object, *name), args) {
                    Some(ty) => ty,
                    None => {
                        match self
                            .pointer_method_call(body, id, (*object, *name), type_args, args)
                            .or_else(|| {
                                self.atomic_method_call(body, id, (*object, *name), type_args, args)
                            }) {
                            Some(ty) => ty,
                            None => match self.fixed_array_method_call(
                                body,
                                id,
                                callee,
                                (*object, *name),
                                args,
                            ) {
                                Some(ty) => ty,
                                None => match self.array_method_call(
                                    body,
                                    id,
                                    (*object, *name),
                                    (callee, used),
                                    args,
                                ) {
                                    Some(ty) => ty,
                                    None => {
                                        match self.string_method_call(
                                            body,
                                            id,
                                            (*object, *name),
                                            args,
                                        ) {
                                            Some(ty) => ty,
                                            None => match self.text_method_call(
                                                body,
                                                id,
                                                (*object, *name),
                                                args,
                                            ) {
                                                Some(ty) => ty,
                                                None => {
                                                    if let Some(receiver) = self
                                                        .exprs
                                                        .get(object)
                                                        .copied()
                                                        .map(|ty| self.resolve(ty))
                                                        && let Type::Object(of) = receiver
                                                        && let Some(field) =
                                                            self.objects.field(of, name.symbol)
                                                        && let Type::Function(callable) =
                                                            self.resolve(field.ty)
                                                    {
                                                        let field_ty = field.ty;
                                                        self.private_field_used(body, of, *name);
                                                        self.exprs.insert(callee, field_ty);
                                                        let text = format!(
                                                            "`{}`",
                                                            self.tree.text(name.symbol)
                                                        );
                                                        self.call_callable_args(
                                                            body,
                                                            span,
                                                            (&text, name.span),
                                                            callable,
                                                            args,
                                                        )
                                                    } else {
                                                        self.unbuilt(
                                                            name.span,
                                                            "fields and methods",
                                                        )
                                                    }
                                                }
                                            },
                                        }
                                    }
                                },
                            },
                        }
                    }
                },
            },
            Expr::Member {
                object,
                name,
                optional: true,
            } => self.optional_method_chain(body, id, callee, (*object, *name), args, used),
            // A call of a function held in an expression: call result, array element, `!`,
            // inline function literal, ternary, or `??`.
            Expr::Call { .. }
            | Expr::Index { .. }
            | Expr::Postfix {
                op: PostfixOp::NonNull,
                ..
            }
            | Expr::Function(_)
            | Expr::Conditional { .. }
            | Expr::Binary {
                op: BinaryOp::NullishOr,
                ..
            } => {
                let held = self.value(body, callee);
                match (self.resolve(held), self.names.result(callee)) {
                    (Type::Function(callable), Some(result)) => {
                        self.call_callback(body, span, result, callable, args)
                    }
                    (Type::Function(callable), None) => self.call_callable_args(
                        body,
                        span,
                        ("this function", callee_span),
                        callable,
                        args,
                    ),
                    (Type::Error, _) => Type::Error,
                    (found, _) => {
                        let described = self.described(found);
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::NotAFunction,
                            format!("this value is {described}, not a function"),
                            callee_span,
                            "called here".to_owned(),
                        ));
                        Type::Error
                    }
                }
            }
            Expr::Error => Type::Error,
            _ => self.unbuilt(callee_span, "calling a value that is not a named function"),
        }
    }

    fn number_type_of(&self, callee: ExprId) -> Option<Type> {
        let (library, _) = self.names.library_member(self.tree, callee)?;
        conversion::number_type_named(library)
    }

    fn not_a_function(&mut self, span: Span, text: &str, described: &str) {
        self.diagnostics.push(Diagnostic::new(
            ErrorName::NotAFunction,
            format!("`{text}` is {described}, not a function"),
            span,
            "called here".to_owned(),
        ));
    }

    // basics #functions
    pub(super) fn call_function(&mut self, body: &mut Body, call: Call, args: &[Argument]) -> Type {
        let Call {
            span,
            callee_span,
            function,
            id,
            used,
        } = call;
        let tree = self.tree;
        let name = self.function_name(function);
        let Some(mut params) = self.signature(function).params.clone() else {
            return Type::Error;
        };
        let written = &tree.function(function).params;
        let has_rest = written.last().is_some_and(|param| param.rest);
        let has_spread = args.iter().any(|argument| argument.spread);
        let is_generic = !tree.function(function).type_params.is_empty() && !tree.is_copy(function);
        if has_spread && is_generic {
            let spread = args.iter().find(|argument| argument.spread).unwrap();
            return self.unbuilt(
                tree.expr_span(spread.value),
                "spreading arguments into a generic function",
            );
        }
        // The call is checked against what the function takes once each
        // type parameter stands for the type the call uses it with.
        let mut bound = Vec::new();
        let mut result_as_written = None;
        if is_generic {
            let of = Generic::Function(function);
            let Some(found) = self.bound_by_call(body, id, of, args, &params) else {
                for argument in args {
                    self.value(body, argument.value);
                }
                return Type::Error;
            };
            bound = found;
            let taken: Option<Vec<Type>> = params
                .iter()
                .map(|&param| self.with_bound(param, &bound))
                .collect();
            let result = self.result(function);
            let result = result.map(|result| self.with_bound(result, &bound));
            let (Some(taken), Some(result)) = (taken, result.unwrap_or(Some(Type::Error))) else {
                for argument in args {
                    self.value(body, argument.value);
                }
                return self.unbuilt(callee_span, "a type parameter inside a type of this kind");
            };
            params = taken;
            result_as_written = Some(result);
        }

        let fixed_count = if has_rest {
            params.len().saturating_sub(1)
        } else {
            params.len()
        };
        let rest_element = if has_rest {
            params
                .last()
                .and_then(|&rest_ty| self.element_of(rest_ty))
                .unwrap_or(Type::Error)
        } else {
            Type::Error
        };
        let rest_span = if has_rest {
            let param = written.last().expect("has_rest implies last param");
            param
                .ty
                .map_or(tree.pattern_span(param.pattern), |ty| tree.type_span(ty))
        } else {
            callee_span
        };

        let mut passed_count: usize = 0;
        let mut count_known = true;
        for argument in args {
            if argument.spread {
                let spread_span = tree.expr_span(argument.value);
                let found = self.value(body, argument.value);
                let found = self.resolve(found);
                if found == Type::Error {
                    count_known = false;
                    continue;
                }
                if let Type::Object(tuple) = found
                    && self.objects.is_tuple(tuple)
                {
                    let fields = self.objects.fields(tuple).to_vec();
                    let mut takes_obj = false;
                    for field in &fields {
                        if self.holds_object(field.ty) {
                            takes_obj = true;
                        }
                        let (expected, expected_span) = if passed_count < fixed_count {
                            let param = &written[passed_count];
                            let pspan = param
                                .ty
                                .map_or(tree.pattern_span(param.pattern), |ty| tree.type_span(ty));
                            (params[passed_count], pspan)
                        } else if has_rest {
                            (rest_element, rest_span)
                        } else {
                            passed_count += 1;
                            continue;
                        };
                        if !self.type_fits(field.ty, expected) {
                            let (want, got) = (self.described(expected), self.described(field.ty));
                            self.diagnostics.push(
                                Diagnostic::new(
                                    ErrorName::TypeMismatch,
                                    format!("expected {want}, found {got}"),
                                    spread_span,
                                    format!("element {passed_count} of this tuple is {got}"),
                                )
                                .with_secondary(expected_span, format!("{name} takes {want} here")),
                            );
                        }
                        passed_count += 1;
                    }
                    if takes_obj {
                        self.takes(argument.value, found, Taker::Place);
                        let effect = Effect {
                            takes: true,
                            ..Effect::default()
                        };
                        self.effects.insert(argument.value, effect);
                    }
                    continue;
                }
                if passed_count < fixed_count || !has_rest {
                    let described = self.described(found);
                    self.diagnostics.push(
                        Diagnostic::new(
                            ErrorName::InvalidOperand,
                            format!(
                                "cannot spread {described} into fixed parameters because its \
                                 length is not fixed"
                            ),
                            spread_span,
                            "its length is only known at run time".to_owned(),
                        )
                        .with_help(
                            "pass a tuple, or give the function a rest parameter `...args: T[]`"
                                .to_owned(),
                        ),
                    );
                    count_known = false;
                    continue;
                }
                if let Type::View(_, ViewKind::Picks) = found {
                    self.not_of_lazy_view(spread_span, "elements to spread");
                    count_known = false;
                    continue;
                }
                match self.elements_of(found) {
                    Some(elem_ty) => {
                        if !self.type_fits(elem_ty, rest_element) {
                            let (want, got) =
                                (self.described(rest_element), self.described(elem_ty));
                            self.diagnostics.push(
                                Diagnostic::new(
                                    ErrorName::TypeMismatch,
                                    format!(
                                        "{name} takes {want} in its rest parameter, and `...` \
                                         spreads {got}"
                                    ),
                                    spread_span,
                                    format!("its elements are each {got}"),
                                )
                                .with_secondary(rest_span, format!("{name} takes {want} here")),
                            );
                        } else if self.holds_object(rest_element) {
                            self.takes(argument.value, found, Taker::Place);
                            let effect = Effect {
                                takes: true,
                                ..Effect::default()
                            };
                            self.effects.insert(argument.value, effect);
                        }
                    }
                    None => {
                        let described = self.described(found);
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::InvalidOperand,
                            format!(
                                "`...` in a call takes an array or tuple, and this is {described}"
                            ),
                            spread_span,
                            format!("this is {described}"),
                        ));
                    }
                }
                continue;
            }
            if passed_count < fixed_count {
                let expected = params[passed_count];
                let param = &written[passed_count];
                let because = |described: &str| {
                    let span = param
                        .ty
                        .map_or(tree.pattern_span(param.pattern), |ty| tree.type_span(ty));
                    (span, format!("{name} takes {described} here"))
                };
                if let Type::Function(callable) = expected {
                    let at = param
                        .ty
                        .map_or(tree.pattern_span(param.pattern), |ty| tree.type_span(ty));
                    let taker = Passing { name: &name, at };
                    self.callback_argument(body, argument.value, callable, taker);
                } else if let Type::Optional(optional) = self.resolve(expected)
                    && let Type::Function(callable) = self.resolve(self.optionals.inner(optional))
                    && self.names.function_passed(tree, argument.value).is_some()
                {
                    let at = param
                        .ty
                        .map_or(tree.pattern_span(param.pattern), |ty| tree.type_span(ty));
                    let taker = Passing { name: &name, at };
                    self.callback_argument(body, argument.value, callable, taker);
                    self.fit(argument.value, Type::Function(callable), expected);
                } else if self.holds_object(expected) && !matches!(expected, Type::Object(_)) {
                    let found = self.lent_value(body, argument.value, expected);
                    self.expect_found(argument.value, found, expected, because);
                } else {
                    let found = self.value_for(body, argument.value, Some(expected));
                    // objects #passing-an-object-with-extra-fields
                    if self.has_extra_fields(found, expected) {
                        let span = tree.expr_span(argument.value);
                        self.unbuilt(span, "passing an object with extra fields");
                    } else {
                        self.expect_found(argument.value, found, expected, because);
                    }
                }
                passed_count += 1;
            } else if has_rest {
                let fits = self.expect(body, argument.value, rest_element, |described| {
                    (rest_span, format!("{name} takes {described} here"))
                });
                if fits {
                    self.takes(argument.value, rest_element, Taker::Place);
                }
                passed_count += 1;
            } else {
                self.value(body, argument.value);
                passed_count += 1;
            }
        }
        let (Expr::Call { callee, .. } | Expr::New { callee, .. }) = tree.expr(id) else {
            unreachable!("a call is checked as one");
        };
        let written = function;
        let function = self.copy_called(*callee, function, args, &params, &bound);
        // Until its copy is made, a generic function is not called as
        // what it is written as: the file is read again with the copy.
        if is_generic && function == written {
            return result_as_written.unwrap_or(Type::Error);
        }
        self.lent_once(*callee, function, args, &params);
        self.lent(body, *callee, function, args);
        self.borrows_kept_by_task(id, *callee, function, args, &params);
        let declared = self.function_span(function);
        if count_known {
            if has_rest {
                let fixed_params = &params[..fixed_count];
                let is_needed =
                    |&param: &Type| !matches!(self.resolve(param), Type::Optional(_) | Type::Error);
                let needed = fixed_params
                    .iter()
                    .rposition(is_needed)
                    .map_or(0, |last| last + 1);
                if passed_count < needed {
                    let at_least = if needed == 1 {
                        "at least 1 argument".to_owned()
                    } else {
                        format!("at least {needed} arguments")
                    };
                    let got = if passed_count == 1 {
                        "1".to_owned()
                    } else {
                        passed_count.to_string()
                    };
                    self.diagnostics.push(
                        Diagnostic::new(
                            ErrorName::WrongArgumentCount,
                            format!("{name} takes {at_least}, and this call passes {got}"),
                            span,
                            format!("expected {at_least}"),
                        )
                        .with_secondary(declared, format!("{name} is declared here")),
                    );
                }
            } else if has_spread {
                let is_needed =
                    |&param: &Type| !matches!(self.resolve(param), Type::Optional(_) | Type::Error);
                let needed = params
                    .iter()
                    .rposition(is_needed)
                    .map_or(0, |last| last + 1);
                if !(needed..=params.len()).contains(&passed_count) {
                    let expected = if needed == params.len() {
                        format!("{needed}")
                    } else {
                        format!("{needed} to {}", params.len())
                    };
                    self.diagnostics.push(
                        Diagnostic::new(
                            ErrorName::WrongArgumentCount,
                            format!(
                                "{name} takes {expected} arguments, and this call passes \
                                 {passed_count}"
                            ),
                            span,
                            format!("expected {expected} arguments"),
                        )
                        .with_secondary(declared, format!("{name} is declared here")),
                    );
                }
            } else {
                self.argument_count(span, (&name, declared), &params, args);
            }
        }

        match self.result(function) {
            Some(result) => self.call_result(id, function, args, result),
            None if !used => {
                self.calls_before_result.push((id, function));
                Type::Error
            }
            None => self.result_type_needed(callee_span, function),
        }
    }

    pub(super) fn result_type_needed(&mut self, at: Span, function: FunctionId) -> Type {
        let name = self.function_name(function);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::ResultTypeNeeded,
                format!("the result type of {name} is not known yet"),
                at,
                "this call is part of the code that decides it".to_owned(),
            )
            .with_secondary(
                self.function_span(function),
                "no result type is written here".to_owned(),
            )
            .with_help(format!(
                "write the result type of {name}, as in `function {}(...): number`",
                name.trim_matches('`')
            )),
        );
        Type::Error
    }

    pub(super) fn argument_count(
        &mut self,
        span: Span,
        (name, declared): (&str, Span),
        params: &[Type],
        args: &[Argument],
    ) {
        // A parameter with an error has said so where it is declared.
        let is_needed =
            |&param: &Type| !matches!(self.resolve(param), Type::Optional(_) | Type::Error);
        let needed = params
            .iter()
            .rposition(is_needed)
            .map_or(0, |last| last + 1);
        if !(needed..=params.len()).contains(&args.len()) {
            let taken = needed..=params.len();
            self.wrong_argument_count(span, (name, Some(declared)), args, taken);
        }
    }

    pub(super) fn library_arguments(
        &mut self,
        body: &mut Body,
        id: ExprId,
        name: Name,
        params: &[Type],
        optional: usize,
        args: &[Argument],
    ) {
        let method = format!("`{}`", self.tree.text(name.symbol));
        for (index, argument) in args.iter().enumerate() {
            if argument.spread {
                let span = self.tree.expr_span(argument.value);
                self.unbuilt(span, "arguments spread from an array");
            }
            match params.get(index) {
                Some(&param) if !argument.spread => {
                    self.expect(body, argument.value, param, |described| {
                        (name.span, format!("{method} takes {described} here"))
                    });
                }
                _ => {
                    self.value(body, argument.value);
                }
            }
        }
        self.library_argument_count(id, name, params.len() - optional..=params.len(), args);
    }

    pub(super) fn library_argument_count(
        &mut self,
        id: ExprId,
        name: Name,
        taken: RangeInclusive<usize>,
        args: &[Argument],
    ) {
        if !taken.contains(&args.len()) {
            let called = format!("`{}`", self.tree.text(name.symbol));
            let span = self.tree.expr_span(id);
            self.wrong_argument_count(span, (&called, None), args, taken);
        }
    }

    pub(super) fn wrong_argument_count(
        &mut self,
        span: Span,
        (name, declared_at): (&str, Option<Span>),
        args: &[Argument],
        taken: RangeInclusive<usize>,
    ) {
        let (needed, wanted) = (*taken.start(), *taken.end());
        let (place, label) = match args.get(wanted) {
            Some(extra) => {
                let last = args.last().unwrap_or(extra);
                let extras = self
                    .tree
                    .expr_span(extra.value)
                    .to(self.tree.expr_span(last.value));
                let these = if args.len() - wanted == 1 {
                    "this"
                } else {
                    "these"
                };
                (extras, format!("{name} does not take {these}"))
            }
            None => {
                let missing = needed - args.len();
                let close = Span::new(span.end.saturating_sub(1), span.end);
                (
                    close,
                    format!(
                        "{} missing",
                        counted(missing, "argument is", "arguments are")
                    ),
                )
            }
        };
        let diagnostic = Diagnostic::new(
            ErrorName::WrongArgumentCount,
            format!(
                "{name} takes {}{}, and {} given",
                match wanted - needed {
                    0 => String::new(),
                    1 => format!("{needed} or "),
                    _ => format!("{needed} to "),
                },
                counted(wanted, "argument", "arguments"),
                counted(args.len(), "is", "are")
            ),
            place,
            label,
        );
        let Some(declared_at) = declared_at else {
            self.diagnostics.push(diagnostic);
            return;
        };
        let mut declared = format!(
            "{name} is declared with {}",
            counted(wanted, "parameter", "parameters")
        );
        if needed < wanted {
            let last = match wanted - needed {
                1 => "the last".to_owned(),
                count => format!("the last {count}"),
            };
            declared = format!("{declared}, and {last} may be left out");
        }
        self.diagnostics
            .push(diagnostic.with_secondary(declared_at, declared));
    }

    // projects #the-program-entry
    fn console_log(&mut self, body: &mut Body, method: &str, args: &[Argument]) -> Type {
        for argument in args {
            let span = self.tree.expr_span(argument.value);
            if argument.spread {
                self.unbuilt(span, "arguments spread from an array");
                continue;
            }
            let ty = self.value(body, argument.value);
            self.not_for_function("printed", (argument.value, ty));
            if let Type::View(_, ViewKind::Picks) = self.resolve(ty) {
                self.lazy_view_not_printed(span);
            }
            let printed = self.without_null(ty);
            if self.resolve(printed) == Type::StringPos {
                let described = self.described(ty);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::InvalidOperand,
                        format!("a position in a string has no text, and this is {described}"),
                        span,
                        format!("this is {described}"),
                    )
                    .with_help(
                        "`slice` gives the text from a position on, as in `text.slice(at)`"
                            .to_owned(),
                    ),
                );
            }
        }
        if let [first, _, ..] = args {
            self.no_format_in_log(method, first.value);
        }
        self.read_when_printed(args);
        Type::Void
    }
}

fn counted(count: usize, one: &str, many: &str) -> String {
    let word = if count == 1 { one } else { many };
    format!("{count} {word}")
}
