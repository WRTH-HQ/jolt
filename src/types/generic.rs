//! Generic functions: what a type parameter stands for, in the function
//! as it is written and in each copy of it, and the types a call uses
//! the function with.
// objects #generics

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::syntax::{Argument, Expr, ExprId, FunctionId, FunctionKind};

use super::callback::FunctionType;
use super::checker::{Body, Checker};
use super::ty::{Object, Type};

impl Checker<'_> {
    /// The type that the type parameter number `index` of `function`
    /// stands for. In a copy of a function it is the type the copy is
    /// made for. In the function as it is written it is a type of its
    /// own, of which nothing is known: a value of it can be passed on,
    /// kept and returned, and nothing else.
    pub(super) fn type_parameter(&mut self, function: FunctionId, index: usize) -> Type {
        if self.tree.is_copy(function) {
            let bound = self.bound.get(&function);
            return bound
                .and_then(|bound| bound.get(index))
                .copied()
                .unwrap_or(Type::Error);
        }
        if let Some(&known) = self.type_parameters.get(&(function, index)) {
            return known;
        }
        let written = &self.tree.function(function).type_params[index];
        // What `extends` names is what is known of the type: its fields
        // and its methods.
        let asked = written.constraint.and_then(|constraint| {
            self.interface_allowed = true;
            let asked = self.written_type(constraint);
            self.interface_allowed = false;
            match asked {
                Type::Object(asked) if self.classes.of(asked).is_none() => Some(asked),
                Type::Error => None,
                _ => {
                    let span = self.tree.type_span(constraint);
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::TypeMismatch,
                        "a type parameter extends an interface or an object type, and this is \
                         another type"
                            .to_owned(),
                        span,
                        "not a type that says what a value has".to_owned(),
                    ));
                    None
                }
            }
        });
        let fields = asked.map_or(Vec::new(), |asked| self.objects.fields(asked).to_vec());
        let object = self.objects.declare(fields, written.name.symbol);
        self.parameter_types.insert(object);
        if let Some(asked) = asked {
            self.extended.insert(object, asked);
            self.extends_interface(object, asked);
        }
        self.type_parameters
            .insert((function, index), Type::Object(object));
        Type::Object(object)
    }

    /// Reports a type parameter of `function` that the call `id` uses
    /// with a type that lacks what the parameter extends. `bound` is what
    /// each stands for in the call. Returns whether every one fits.
    fn extended_types_fit(
        &mut self,
        id: ExprId,
        function: FunctionId,
        bound: &[(Object, Type)],
    ) -> bool {
        let mut fits = true;
        for &(parameter, to) in bound {
            let Some(&asked) = self.extended.get(&parameter) else {
                continue;
            };
            let to = self.resolve(to);
            let lacks = match to {
                Type::Object(found) => self.lacks(found, asked),
                Type::Error => None,
                _ => Some("is no object".to_owned()),
            };
            let Some(lacks) = lacks else {
                continue;
            };
            fits = false;
            let Expr::Call { callee, .. } = self.tree.expr(id) else {
                unreachable!("a generic function is called by a call");
            };
            let name = self.function_name(function);
            let (parameter, asked) = (
                self.type_text(Type::Object(parameter)),
                self.type_text(Type::Object(asked)),
            );
            let found = self.type_text(to);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!(
                        "`{parameter}` of {name} extends `{asked}`, and this call uses it with \
                         {}",
                        self.described(to)
                    ),
                    self.tree.expr_span(*callee),
                    format!("`{parameter}` is `{found}` in this call"),
                )
                .with_help(format!("`{found}` {lacks}")),
            );
        }
        fits
    }

    /// Whether `object` is what a type parameter stands for in a function
    /// as it is written.
    pub(super) fn is_type_parameter(&self, object: Object) -> bool {
        self.parameter_types.contains(&object)
    }

    /// Reports how the type parameters of `function` are written, where
    /// that is not built. Returns whether all of it is.
    pub(super) fn type_parameters_built(&mut self, function: FunctionId) -> bool {
        let written = self.tree.function(function);
        let Some(first) = written.type_params.first() else {
            return true;
        };
        let is_declared = written.kind == FunctionKind::Declaration && !written.is_async;
        if !is_declared || self.names.is_local(function) {
            let what = "type parameters on anything but a function the module declares";
            self.unbuilt(first.name.span, what);
            return false;
        }
        let mut built = true;
        for param in &written.type_params {
            if let Some(written) = param.default {
                let span = self.tree.type_span(written);
                self.unbuilt(span, "a type parameter with a default");
                built = false;
            }
        }
        built
    }

    /// Whether a type parameter of a function as it is written is a
    /// part of the type.
    pub(super) fn mentions_type_parameter(&self, ty: Type) -> bool {
        match self.resolve(ty) {
            Type::Object(object) => {
                self.is_type_parameter(object)
                    || self
                        .objects
                        .fields(object)
                        .iter()
                        .any(|field| self.mentions_type_parameter(field.ty))
            }
            Type::Optional(optional) => {
                self.mentions_type_parameter(self.optionals.inner(optional))
            }
            Type::Union(union) => {
                let mut members = self.unions.members(union).iter();
                members.any(|&member| self.mentions_type_parameter(member))
            }
            Type::Function(callable) => {
                let function = self.callables.get(callable);
                let mut parts = function.params.iter().chain([&function.result]);
                parts.any(|&part| self.mentions_type_parameter(part))
            }
            _ => false,
        }
    }

    /// `ty` with each type parameter in `bound` replaced by the type it
    /// stands for in one call. `None` for a type that a type parameter
    /// is a part of in a way that is not built.
    pub(super) fn with_bound(&mut self, ty: Type, bound: &[(Object, Type)]) -> Option<Type> {
        let ty = self.resolve(ty);
        if !self.mentions_type_parameter(ty) {
            return Some(ty);
        }
        match ty {
            Type::Object(object) if self.is_type_parameter(object) => {
                let mut bound = bound.iter();
                Some(
                    bound
                        .find(|(of, _)| *of == object)
                        .map_or(ty, |&(_, to)| to),
                )
            }
            Type::Optional(optional) => {
                let inner = self.with_bound(self.optionals.inner(optional), bound)?;
                Some(self.optional(inner))
            }
            Type::Function(callable) => {
                let function = self.callables.get(callable).clone();
                let mut params = Vec::new();
                for param in function.params {
                    params.push(self.with_bound(param, bound)?);
                }
                let result = self.with_bound(function.result, bound)?;
                Some(self.function_type(FunctionType { params, result }))
            }
            // errors #returning-a-result
            Type::Union(_) => {
                let outcome = self.outcome(ty)?;
                let value = self.with_bound(outcome.value, bound)?;
                let error = self.with_bound(outcome.error, bound)?;
                Some(self.result_made_of(value, error, 0))
            }
            _ => None,
        }
    }

    /// The types that the call `id` of the generic function `function`
    /// uses it with, one for each of its type parameters: the ones
    /// written between `<` and `>`, or the types of the arguments passed
    /// where a parameter has the type of a type parameter. With an error
    /// when one cannot be told. `params` is what the function takes as
    /// it is written.
    pub(super) fn bound_by_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        function: FunctionId,
        args: &[Argument],
        params: &[Type],
    ) -> Option<Vec<(Object, Type)>> {
        let count = self.tree.function(function).type_params.len();
        let parameters: Vec<Type> = (0..count)
            .map(|index| self.type_parameter(function, index))
            .collect();
        let object_of = |ty: Type| match ty {
            Type::Object(object) => object,
            _ => unreachable!("a type parameter stands for a type of its own"),
        };
        let type_args = match self.tree.expr(id) {
            Expr::Call { type_args, .. } => type_args.clone(),
            _ => Vec::new(),
        };
        let name = self.function_name(function);
        if !type_args.is_empty() {
            if type_args.len() != count {
                let span = self.tree.type_span(type_args[0]);
                let span = span.to(self.tree.type_span(type_args[type_args.len() - 1]));
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::TypeArguments,
                    format!(
                        "{name} takes {count} type argument{}, and {} {} given",
                        if count == 1 { "" } else { "s" },
                        type_args.len(),
                        if type_args.len() == 1 { "is" } else { "are" }
                    ),
                    span,
                    "one for each type parameter".to_owned(),
                ));
                return None;
            }
            let mut bound = Vec::new();
            for (&parameter, &written) in parameters.iter().zip(&type_args) {
                bound.push((object_of(parameter), self.written_type(written)));
            }
            return self
                .extended_types_fit(id, function, &bound)
                .then_some(bound);
        }
        let mut bound: Vec<(Object, Type)> = Vec::new();
        for (&param, argument) in params.iter().zip(args) {
            let (asked, takes_null) = match self.resolve(param) {
                Type::Optional(optional) => (self.optionals.inner(optional), true),
                param => (param, false),
            };
            let Type::Object(asked) = asked else {
                continue;
            };
            let is_bound = bound.iter().any(|(of, _)| *of == asked);
            if !self.is_type_parameter(asked) || is_bound {
                continue;
            }
            // The argument is read again where the call is checked, and
            // reports there what is wrong with it.
            let reported = self.diagnostics.len();
            let found = self.value(body, argument.value);
            self.diagnostics.truncate(reported);
            let found = match self.resolve(found) {
                Type::Undecided(_) => Type::Number,
                Type::Optional(optional) if takes_null => self.optionals.inner(optional),
                Type::Null | Type::Error | Type::Void => continue,
                found => found,
            };
            bound.push((asked, found));
        }
        // A function that is passed says what it returns.
        for (&param, argument) in params.iter().zip(args) {
            let Type::Function(callable) = self.resolve(param) else {
                continue;
            };
            let asked = self.callables.get(callable).clone();
            let Type::Object(result) = self.resolve(asked.result) else {
                continue;
            };
            let is_bound = bound.iter().any(|(of, _)| *of == result);
            if !self.is_type_parameter(result) || is_bound {
                continue;
            }
            let Some(passed) = self.names.function_passed(self.tree, argument.value) else {
                continue;
            };
            let taken: Option<Vec<Type>> = asked
                .params
                .iter()
                .map(|&taken| self.with_bound(taken, &bound))
                .collect();
            let Some(taken) = taken else {
                continue;
            };
            if let Expr::Function(written) = self.tree.expr(argument.value) {
                self.contextual.insert(*written, taken);
                self.closure_checked(body, *written);
            }
            let gives = match self.result(passed).map(|gives| self.resolve(gives)) {
                Some(Type::Undecided(_)) => Type::Number,
                Some(Type::Error | Type::Void) | None => continue,
                Some(gives) => gives,
            };
            bound.push((result, gives));
        }
        let unbound = parameters
            .iter()
            .position(|&parameter| !bound.iter().any(|(of, _)| *of == object_of(parameter)));
        if let Some(unbound) = unbound {
            let written = self.tree.function(function).type_params[unbound].name;
            let text = self.tree.text(written.symbol);
            let Expr::Call { callee, .. } = self.tree.expr(id) else {
                unreachable!("a generic function is called by a call");
            };
            let callee = self.tree.expr_span(*callee);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeArguments,
                    format!("this call does not say what `{text}` is"),
                    callee,
                    format!("no argument of the call has the type `{text}`"),
                )
                .with_secondary(written.span, format!("`{text}` is declared here"))
                .with_help(format!(
                    "write the type after the name, as in `{}<number>(...)`",
                    name.trim_matches('`')
                )),
            );
            return None;
        }
        // In the order the type parameters are written.
        let in_order = parameters.iter().map(|&parameter| {
            let of = object_of(parameter);
            let found = bound.iter().find(|(known, _)| *known == of);
            (of, found.map_or(Type::Error, |&(_, to)| to))
        });
        let bound: Vec<(Object, Type)> = in_order.collect();
        self.extended_types_fit(id, function, &bound)
            .then_some(bound)
    }
}
