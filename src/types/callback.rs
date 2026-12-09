//! Function types, and the functions that are passed for a parameter that
//! has one: a closure, a declared function, or such a parameter itself.
// ownership #6

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::names::{Definition, VariableId};
use crate::source::Span;
use crate::syntax::{self, Argument, Expr, ExprId, FunctionId, Pattern, TypeId};

use super::checker::{Body, Checker};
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
    /// The type of a parameter that is written with the type `id`. A
    /// function type is taken for a parameter and nowhere else.
    pub(super) fn parameter_type(&mut self, id: TypeId) -> Type {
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
                let found = self.passed_function(function, Some(wanted));
                found.map(|found| self.callables.of(found))
            }
            (None, Some(Definition::Variable(variable))) if self.is_callback(variable) => {
                let Type::Function(found) = self.variables[&variable] else {
                    unreachable!("a callback has a function type");
                };
                let span = self.tree.expr_span(argument);
                if self.is_from_around(body, variable) {
                    self.unbuilt(span, FROM_AROUND);
                    None
                } else if found != expected && self.misfit(None, found, expected).is_none() {
                    let what = "passing a function on as a function of another type";
                    self.unbuilt(span, what);
                    None
                } else {
                    Some(found)
                }
            }
            (None, _) => {
                let found = self.value(body, argument);
                if self.resolve(found) != Type::Error {
                    let found = self.described(found);
                    self.not_a_callback(argument, expected, taker, &found, None);
                }
                None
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

    /// Reports each function that returns a borrow and is passed where
    /// what it returns is used. Whether a function returns a borrow is
    /// known once its body is checked.
    // ownership #3
    pub(super) fn borrows_passed_for_result(&mut self) {
        for (argument, function) in std::mem::take(&mut self.passed_for_result) {
            if let Some(Some(_)) = self.borrowed_results.get(&function) {
                let span = self.tree.expr_span(argument);
                self.unbuilt(span, "passing a function that returns a borrow");
            }
        }
    }

    /// Whether `variable`, a parameter that holds a function, is one of
    /// a function around the one being checked.
    fn is_from_around(&self, body: &Body, variable: VariableId) -> bool {
        let of = self.flows.written_parameter(variable);
        of.map(|(function, _)| function) != body.function
    }

    /// Whether `variable` is a parameter that holds a function.
    pub(super) fn is_callback(&self, variable: VariableId) -> bool {
        matches!(self.variables.get(&variable), Some(Type::Function(_)))
    }

    /// What `function`, which a call passes, takes and returns. `None`
    /// when it has an error of its own.
    fn passed_function(
        &mut self,
        function: FunctionId,
        wanted: Option<Type>,
    ) -> Option<FunctionType> {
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
    fn decided_result(&mut self, result: Type, wanted: Option<Type>) -> Type {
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
