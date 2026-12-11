//! Function types, and the functions used as values of one: a closure, a
//! declared function or a function that a variable holds, where a call
//! passes it or a `return` gives it.
// ownership #6

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::names::{Definition, VariableId};
use crate::source::Span;
use crate::syntax::{self, Argument, Declarator, Expr, ExprId, FunctionId, Pattern, TypeId};

use super::checker::{Body, Checker};
use super::expression::Side;
use super::ty::{Callable, Type};

/// What the functions of one type take and return.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionType {
    pub params: Vec<Type>,
    pub result: Type,
}

/// Every function type of a program.
#[derive(Debug, Default)]
pub struct Callables {
    types: Vec<FunctionType>,
    by_type: HashMap<FunctionType, Callable>,
}

impl Callables {
    fn of(&mut self, ty: FunctionType) -> Callable {
        if let Some(&callable) = self.by_type.get(&ty) {
            return callable;
        }
        let callable = Callable::new(self.types.len());
        self.types.push(ty.clone());
        self.by_type.insert(ty, callable);
        callable
    }

    pub(super) fn get(&self, callable: Callable) -> &FunctionType {
        &self.types[callable.index()]
    }
}

const FROM_AROUND: &str = "using a function that a function around this one was passed";

/// A call that passes a function: the name of the function called, and
/// where it says what it takes.
#[derive(Debug, Clone, Copy)]
pub(super) struct Passing<'a> {
    pub name: &'a str,
    pub at: Span,
}

impl Checker<'_> {
    /// The type of a function that takes and returns what `ty` says.
    pub(super) fn function_type(&mut self, ty: FunctionType) -> Type {
        Type::Function(self.callables.of(ty))
    }

    /// The type that a parameter, a result or a variable is written with
    /// as `id`. A function type and a `Promise`, with or without a `?`,
    /// are taken there and nowhere else.
    pub(super) fn place_type(&mut self, id: TypeId) -> Type {
        // concurrency #starting-tasks
        if self.is_written_promise(id) {
            return self.promise_type(id);
        }
        if let syntax::Type::Optional(inner) = self.tree.ty(id)
            && self.is_written_promise(*inner)
        {
            let promise = self.promise_type(*inner);
            return self.optional(promise);
        }
        // An array of promises is held by a variable.
        if let syntax::Type::Array(element) = self.tree.ty(id)
            && self.is_written_promise(*element)
        {
            let promise = self.promise_type(*element);
            return self.array_of(promise);
        }
        let syntax::Type::Function {
            mode,
            params,
            result,
        } = self.tree.ty(id)
        else {
            return self.written_type(id);
        };
        let span = self.tree.type_span(id);
        if mode.is_some() {
            return self.unbuilt(span, "a mode on a function type");
        }
        let mut taken = Vec::new();
        for param in params {
            let span = self.tree.pattern_span(param.pattern);
            let unbuilt = if param.rest {
                Some("rest parameters")
            } else if param.default.is_some() {
                Some("a default in a function type")
            } else if param.mode.is_some() {
                Some("a mode on a parameter of a function type")
            } else if !matches!(self.tree.pattern(param.pattern), Pattern::Name(_)) {
                Some("parameters that take a value apart")
            } else {
                None
            };
            if let Some(what) = unbuilt {
                return self.unbuilt(span, what);
            }
            let ty = match param.ty {
                Some(ty) => match self.written_type(ty) {
                    Type::Void => self.no_value_type(self.tree.type_span(ty)),
                    ty => ty,
                },
                None => self.parameter_needs_type(span),
            };
            taken.push(ty);
        }
        if result.is_ref {
            let span = self.tree.type_span(result.ty);
            return self.unbuilt(span, "a function type that returns a borrow");
        }
        let result = self.written_type(result.ty);
        if result == Type::Error || taken.contains(&Type::Error) {
            return Type::Error;
        }
        let params = taken;
        Type::Function(self.callables.of(FunctionType { params, result }))
    }

    /// The function type as it is written in code.
    pub(super) fn function_type_text(&self, ty: &FunctionType) -> String {
        let params: Vec<String> = ty.params.iter().map(|&ty| self.type_text(ty)).collect();
        format!("({}) => {}", params.join(", "), self.type_text(ty.result))
    }

    pub(super) fn callable_text(&self, callable: Callable) -> String {
        self.function_type_text(self.callables.get(callable))
    }

    /// Checks `argument` as the function a call passes where `taker` takes
    /// one of the type `expected`.
    pub(super) fn callback_argument(
        &mut self,
        body: &mut Body,
        argument: ExprId,
        expected: Callable,
        taker: Passing,
    ) {
        let passed = self.names.function_passed(self.tree, argument);
        if let (Expr::Function(function), Some(_)) = (self.tree.expr(argument), passed) {
            let params = self.callables.get(expected).params.clone();
            self.contextual.insert(*function, params);
            self.closure_checked(body, *function);
        }
        let found = match (passed, self.names.definition(argument)) {
            (Some(function), _) => {
                let wanted = self.callables.get(expected).result;
                let found = self.passed_function(argument, function, Some(wanted));
                found.map(|found| self.callables.of(found))
            }
            (None, Some(Definition::Variable(variable))) if self.is_callback(variable) => {
                let Type::Function(found) = self.variables[&variable] else {
                    unreachable!("a callback has a function type");
                };
                if self.is_from_around(body, variable) {
                    self.unbuilt(self.tree.expr_span(argument), FROM_AROUND);
                    None
                } else {
                    self.held_as(argument, found, expected)
                }
            }
            (None, _) => {
                let found = self.value(body, argument);
                match self.resolve(found) {
                    Type::Error => None,
                    Type::Function(found) => self.held_as(argument, found, expected),
                    found => {
                        let found = self.described(found);
                        self.not_a_callback(argument, expected, taker, &found, None);
                        None
                    }
                }
            }
        };
        self.exprs.insert(argument, Type::Function(expected));
        let Some(found) = found else {
            return;
        };
        if let Some(reason) = self.misfit(passed, found, expected) {
            let found = format!("a `{}`", self.callable_text(found));
            self.not_a_callback(argument, expected, taker, &found, Some(reason));
            return;
        }
        // ownership #3
        let gives = self.callables.get(expected).result != Type::Void;
        if let Some(function) = passed.filter(|_| gives) {
            self.passed_for_result.push((argument, function));
        }
    }

    /// Checks `function`, the closure that `declarator` declares with
    /// the type `written`: the type gives its parameters their types
    /// where they have none, and the closure is called as that type says.
    pub(super) fn closure_of_type(
        &mut self,
        body: &Body,
        declarator: &Declarator,
        function: FunctionId,
        written: TypeId,
    ) {
        let init = declarator
            .init
            .expect("a closure is declared with a function");
        let expected = match self.place_type(written) {
            Type::Function(expected) => expected,
            Type::Error => return,
            other => {
                let described = self.described(other);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::TypeMismatch,
                        format!("expected {described}, found a function"),
                        self.tree.expr_span(init),
                        "this is a function".to_owned(),
                    )
                    .with_secondary(
                        self.tree.type_span(written),
                        format!("declared as {described} here"),
                    ),
                );
                return;
            }
        };
        let params = self.callables.get(expected).params.clone();
        let takes = params.len();
        if let Expr::Function(_) = self.tree.expr(init) {
            self.contextual.insert(function, params);
            self.closure_checked(body, function);
        }
        let wanted = self.callables.get(expected).result;
        let Some(found) = self.passed_function(init, function, Some(wanted)) else {
            return;
        };
        let found = self.callables.of(found);
        // A closure is called by its name as its own code is written.
        let reason = match self.callables.get(found).params.len() {
            written if written < takes => Some(format!(
                "this takes {written} of the {takes} values its type names"
            )),
            _ => self.misfit(Some(function), found, expected),
        };
        if let Some(reason) = reason {
            let expected = self.callable_text(expected);
            let found = self.callable_text(found);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!("expected a `{expected}`, found a `{found}`"),
                    self.tree.expr_span(init),
                    reason,
                )
                .with_secondary(
                    self.tree.type_span(written),
                    format!("declared as a `{expected}` here"),
                ),
            );
        }
    }

    /// The type of `argument`, a function that a variable or the result
    /// of a call holds, where it is passed as an `expected`. `None` when
    /// it cannot be passed yet.
    fn held_as(
        &mut self,
        argument: ExprId,
        found: Callable,
        expected: Callable,
    ) -> Option<Callable> {
        // The code a held function runs was made to be called as its own
        // type.
        if found != expected && self.misfit(None, found, expected).is_none() {
            let what = "passing a function on as a function of another type";
            self.unbuilt(self.tree.expr_span(argument), what);
            return None;
        }
        Some(found)
    }

    /// Reports each function that returns a borrow and is passed where
    /// what it returns is used. Whether a function returns a borrow is
    /// known once its body is checked.
    // ownership #3
    pub(super) fn borrows_passed_for_result(&mut self) {
        for (argument, function) in std::mem::take(&mut self.passed_for_result) {
            if let Some(Some(_)) = self.borrowed_results.get(&function) {
                let span = self.tree.expr_span(argument);
                self.unbuilt(span, "using a function that returns a borrow as a value");
            }
        }
    }

    /// Whether `variable`, a parameter that holds a function, is one of
    /// a function around the one being checked.
    fn is_from_around(&self, body: &Body, variable: VariableId) -> bool {
        let of = self.flows.written_parameter(variable);
        of.is_some_and(|(function, _)| Some(function) != body.function)
    }

    /// The type of `value`, which a place takes to keep, when it is a
    /// function written there or the name of a closure or of a declared
    /// function: a `return` gives it, or a variable is given it.
    /// `expected` is the type of the place, when it is known.
    pub(super) fn function_to_keep(
        &mut self,
        body: &mut Body,
        value: ExprId,
        expected: Option<Type>,
    ) -> Option<Type> {
        let function = self.names.function_passed(self.tree, value)?;
        let expected = expected.map(|expected| self.resolve(expected));
        let expected = match expected {
            Some(Type::Function(expected)) => Some(expected),
            _ => None,
        };
        if let (Expr::Function(_), Some(expected)) = (self.tree.expr(value), expected) {
            let params = self.callables.get(expected).params.clone();
            self.contextual.insert(function, params);
        }
        if let Expr::Function(_) = self.tree.expr(value) {
            self.closure_checked(body, function);
        }
        let wanted = expected.map(|expected| self.callables.get(expected).result);
        let found = self.passed_function(value, function, wanted);
        let found = found.map(|found| self.callables.of(found));
        // A function may take fewer values than it is passed.
        let fits =
            |expected| found.is_some_and(|found| self.misfit(None, found, expected).is_none());
        let ty = match expected.filter(|&expected| fits(expected)) {
            Some(expected) => Type::Function(expected),
            None => found.map_or(Type::Error, Type::Function),
        };
        if let Some(Type::Function(wanted)) = Some(ty)
            && self.callables.get(wanted).result != Type::Void
        {
            self.passed_for_result.push((value, function));
        }
        self.exprs.insert(value, ty);
        Some(ty)
    }

    /// Reports `value` where it is a function or a promise and `what` is
    /// done with it, which needs text or contents: neither has any.
    /// Returns whether it is one.
    pub(super) fn not_for_function(&mut self, what: &str, (id, ty): Side) -> bool {
        let callable = match self.resolve(ty) {
            Type::Function(callable) => callable,
            // concurrency #two-ways-for-tasks-to-exchange-data
            Type::Channel(_) => {
                let described = self.described(ty);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::InvalidOperand,
                        format!("a channel cannot be {what}, and this is {described}"),
                        self.tree.expr_span(id),
                        format!("this is {described}"),
                    )
                    .with_help(
                        "a channel is a handle to a queue: `receive` gives the values in it"
                            .to_owned(),
                    ),
                );
                return true;
            }
            Type::Shared(_) | Type::Weak(_) => {
                let described = self.described(ty);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::InvalidOperand,
                        format!(
                            "a handle to a shared object cannot be {what}, and this is {described}"
                        ),
                        self.tree.expr_span(id),
                        format!("this is {described}"),
                    )
                    .with_help(
                        "`read` reaches the object, as in `shared.read((value) => value.count)`"
                            .to_owned(),
                    ),
                );
                return true;
            }
            // concurrency #starting-tasks
            Type::Promise(_) => {
                let described = self.described(ty);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::InvalidOperand,
                        format!("a promise cannot be {what}, and this is {described}"),
                        self.tree.expr_span(id),
                        format!("this is {described}"),
                    )
                    .with_help("`await` gives what its task gives".to_owned()),
                );
                return true;
            }
            _ => return false,
        };
        let described = self.described(ty);
        let mut diagnostic = Diagnostic::new(
            ErrorName::InvalidOperand,
            format!("a function cannot be {what}, and this is {described}"),
            self.tree.expr_span(id),
            format!("this is {described}"),
        );
        let gives = self.callables.get(callable);
        if let (Expr::Name(name), true, true) = (
            self.tree.expr(id),
            gives.params.is_empty(),
            gives.result != Type::Void,
        ) {
            let name = self.tree.text(*name);
            diagnostic = diagnostic.with_help(format!("`{name}()` calls it, for what it returns"));
        }
        self.diagnostics.push(diagnostic);
        true
    }

    /// Reports `value` where a part of it, at any depth, is a function
    /// or a promise, and it is compared: `===` compares what values
    /// hold, and neither holds anything to compare. Returns whether it
    /// has one.
    // objects #equality
    pub(super) fn not_with_function_in(&mut self, (id, ty): Side) -> bool {
        if !self.function_in(ty) {
            return false;
        }
        let described = self.described(ty);
        self.diagnostics.push(Diagnostic::new(
            ErrorName::InvalidOperand,
            format!("a value that holds a function cannot be compared, and this is {described}"),
            self.tree.expr_span(id),
            format!("this is {described}"),
        ));
        true
    }

    /// Whether a value of the type `ty` is a function or a promise, or
    /// holds one at any depth.
    pub(super) fn function_in(&self, ty: Type) -> bool {
        self.not_compared_in(ty).is_some()
    }

    /// What a value of the type `ty` holds, at any depth, that has
    /// nothing to compare: "a function", "a promise" or "a channel".
    pub(super) fn not_compared_in(&self, ty: Type) -> Option<&'static str> {
        match self.resolve(ty) {
            Type::Function(_) => Some("a function"),
            Type::Promise(_) => Some("a promise"),
            Type::Channel(_) => Some("a channel"),
            Type::Shared(_) | Type::Weak(_) => Some("a shared object"),
            Type::Array(array) | Type::View(array, _) => {
                self.not_compared_in(self.arrays.element(array))
            }
            Type::Object(object) => {
                let mut fields = self.objects.fields(object).iter();
                fields.find_map(|field| self.not_compared_in(field.ty))
            }
            Type::Optional(optional) => self.not_compared_in(self.optionals.inner(optional)),
            Type::Union(union) => {
                let mut members = self.unions.members(union).iter();
                members.find_map(|&member| self.not_compared_in(member))
            }
            _ => None,
        }
    }

    /// Whether `variable` holds a function.
    pub(super) fn is_callback(&self, variable: VariableId) -> bool {
        matches!(self.variables.get(&variable), Some(Type::Function(_)))
    }

    /// What `function`, which the expression `at` uses as a value, takes
    /// and returns. `None` when it has an error of its own.
    fn passed_function(
        &mut self,
        at: ExprId,
        function: FunctionId,
        wanted: Option<Type>,
    ) -> Option<FunctionType> {
        // What calls a function it holds only lends it what it passes,
        // and a task keeps that.
        // concurrency #A
        if self.tree.function(function).is_async {
            let span = self.tree.expr_span(at);
            self.unbuilt(span, "an `async` function used as a value");
            return None;
        }
        let params = self.signature(function).params.clone()?;
        let result = self.result(function)?;
        let resolve = |ty: Type| self.resolve(ty);
        let params: Vec<Type> = params.into_iter().map(resolve).collect();
        let result = self.decided_result(result, wanted);
        if result == Type::Error || params.contains(&Type::Error) {
            return None;
        }
        Some(FunctionType { params, result })
    }

    /// The type of a `result` once a function is used as a value. A number
    /// still to be decided becomes what is `wanted` where that is a number
    /// type, and is left open where nothing is wanted of the result.
    // types #numbers
    pub(super) fn decided_result(&mut self, result: Type, wanted: Option<Type>) -> Type {
        let Type::Undecided(open) = self.resolve(result) else {
            return self.resolve(result);
        };
        let integer = self.decisions.needs_integer(open);
        let ty = match wanted {
            Some(Type::Void) => return Type::Undecided(open),
            Some(wanted @ Type::Integer(_)) => wanted,
            Some(wanted @ (Type::Number | Type::F32)) if !integer => wanted,
            _ => self.decisions.unforced(open),
        };
        self.decisions.decide(open, ty);
        ty
    }

    /// Why a function that is a `found` cannot be called as a `wanted`,
    /// when it cannot. A function may take fewer values than it is passed,
    /// and what it returns is left unused where nothing is wanted.
    fn misfit(
        &self,
        function: Option<FunctionId>,
        found: Callable,
        wanted: Callable,
    ) -> Option<String> {
        let (found, wanted) = (self.callables.get(found), self.callables.get(wanted));
        if found.params.len() > wanted.params.len() {
            let (takes, passed) = (found.params.len(), wanted.params.len());
            return Some(format!("this takes {takes} values, and is passed {passed}"));
        }
        let params = found.params.iter().zip(&wanted.params).enumerate();
        for (index, (&takes, &passed)) in params {
            if takes == passed {
                continue;
            }
            let written = function.map(|function| &self.tree.function(function).params[index]);
            let name = written.and_then(|param| match self.tree.pattern(param.pattern) {
                Pattern::Name(name) => Some(self.tree.text(name.symbol)),
                _ => None,
            });
            let (takes, passed) = (self.described(takes), self.described(passed));
            return Some(match name {
                Some(name) => format!("`{name}` is {takes}, and it is passed {passed}"),
                None => format!("this takes {takes} where it is passed {passed}"),
            });
        }
        if wanted.result != Type::Void && found.result != wanted.result {
            let (gives, wanted) = (self.described(found.result), self.described(wanted.result));
            return Some(format!("this gives {gives}, and the call needs {wanted}"));
        }
        None
    }

    fn not_a_callback(
        &mut self,
        argument: ExprId,
        expected: Callable,
        taker: Passing,
        found: &str,
        reason: Option<String>,
    ) {
        let expected = self.callable_text(expected);
        let label = reason.unwrap_or_else(|| format!("this is {found}"));
        let diagnostic = Diagnostic::new(
            ErrorName::TypeMismatch,
            format!("expected a `{expected}`, found {found}"),
            self.tree.expr_span(argument),
            label,
        )
        .with_secondary(
            taker.at,
            format!("{} takes a `{expected}` here", taker.name),
        );
        self.diagnostics.push(diagnostic);
    }

    /// The type a call of `variable`, a parameter that holds a function of
    /// the type `callable`, gives.
    pub(super) fn call_callback(
        &mut self,
        body: &mut Body,
        span: Span,
        variable: VariableId,
        callable: Callable,
        args: &[Argument],
    ) -> Type {
        let tree = self.tree;
        let declared = self.names.variable(variable).name;
        let name = &format!("`{}`", tree.text(declared.symbol));
        let FunctionType { params, result } = self.callables.get(callable).clone();
        if self.is_from_around(body, variable) {
            return self.unbuilt(span, FROM_AROUND);
        }
        if let Some(spread) = args.iter().find(|argument| argument.spread) {
            let span = tree.expr_span(spread.value);
            return self.unbuilt(span, "arguments spread from an array");
        }
        for (index, argument) in args.iter().enumerate() {
            let Some(&expected) = params.get(index) else {
                self.value(body, argument.value);
                continue;
            };
            let because =
                |described: &str| (declared.span, format!("{name} takes {described} here"));
            // ownership #2
            if self.holds_object(expected) && !matches!(expected, Type::Object(_)) {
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
        }
        self.lent_to_callback(body, args);
        self.argument_count(span, (name, declared.span), &params, args);
        result
    }
}
