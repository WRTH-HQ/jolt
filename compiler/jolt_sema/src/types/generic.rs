//! Generic functions and classes: what a type parameter stands for, in
//! the code as it is written and in each copy of it, and the types a
//! call or a written type uses the function or the class with.
// objects #generics

use crate::names::Generic;
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::source::Span;
use jolt_syntax::syntax;
use jolt_syntax::syntax::{
    Argument, Expr, ExprId, FunctionId, FunctionKind, ItemKind, Stmt, StmtId, TypeId, TypeParam,
};

use super::callback::FunctionType;
use super::checker::{Body, Checker};
use super::ty::{Object, Type};

/// An interface the language has of its own: what a type parameter that
/// extends it promises of the type it stands for.
// objects #built-in-interfaces
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BuiltIn {
    Equatable,
    Comparable,
    Clone,
    Copy,
    Hashable,
}

impl BuiltIn {
    fn named(name: &str) -> Option<Self> {
        match name {
            "Equatable" => Some(Self::Equatable),
            "Comparable" => Some(Self::Comparable),
            "Clone" => Some(Self::Clone),
            "Copy" => Some(Self::Copy),
            "Hashable" => Some(Self::Hashable),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Equatable => "Equatable",
            Self::Comparable => "Comparable",
            Self::Clone => "Clone",
            Self::Copy => "Copy",
            Self::Hashable => "Hashable",
        }
    }

    fn compares(self) -> bool {
        matches!(self, Self::Equatable | Self::Comparable | Self::Hashable)
    }
}

impl Checker<'_> {
    pub(super) fn built_in(&self, constraint: TypeId) -> Option<BuiltIn> {
        match self.tree.ty(constraint) {
            syntax::Type::Name { path, args } if args.is_empty() => match &path[..] {
                [name] => BuiltIn::named(self.tree.text(name.symbol)),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn promised_of(&self, ty: Type) -> Option<BuiltIn> {
        match self.resolve(ty) {
            Type::Object(object) => self.promised.get(&object).copied(),
            _ => None,
        }
    }

    pub(super) fn is_not_compared(&self, ty: Type) -> bool {
        match self.resolve(ty) {
            Type::Object(object) if self.is_type_parameter(object) => {
                !self.promised_of(ty).is_some_and(BuiltIn::compares)
            }
            _ => false,
        }
    }

    pub(super) fn are_ordered(&self, types: (Type, Type)) -> bool {
        let (left, right) = (self.resolve(types.0), self.resolve(types.1));
        left == right && self.promised_of(left) == Some(BuiltIn::Comparable)
    }

    pub(super) fn is_not_cloned(&self, ty: Type) -> bool {
        match self.resolve(ty) {
            Type::Object(object) if self.is_type_parameter(object) => {
                !matches!(self.promised_of(ty), Some(BuiltIn::Clone | BuiltIn::Copy))
            }
            _ => false,
        }
    }

    fn lacks_built_in(&self, to: Type, asked: BuiltIn) -> Option<&'static str> {
        // A type parameter has what it is written to extend.
        if let Some(promised) = self.promised_of(to) {
            let has = promised == asked
                || (asked.compares() && promised.compares())
                || (asked == BuiltIn::Clone && promised == BuiltIn::Copy);
            return (!has).then_some("is a type parameter that does not extend it");
        }
        if let Type::Object(object) = self.resolve(to)
            && self.is_type_parameter(object)
        {
            return Some("is a type parameter that extends nothing");
        }
        match asked {
            BuiltIn::Equatable | BuiltIn::Hashable => match self.not_compared_in(to)? {
                "a promise" => Some("holds a promise, which has nothing to compare"),
                "a channel" => Some("holds a channel, which has nothing to compare"),
                "a shared object" => {
                    Some("holds a handle to a shared object, which has nothing to compare")
                }
                _ => Some("holds a function, which has nothing to compare"),
            },
            BuiltIn::Comparable => {
                let ordered = self.resolve(to).is_number() || self.resolve(to) == Type::String;
                (!ordered).then_some("is no number and no string, which `<` and `>` put in order")
            }
            BuiltIn::Clone => self
                .has_cleanup(to)
                .then_some("holds an object with a cleanup, which is not copied"),
            BuiltIn::Copy => self
                .holds_object(to)
                .then_some("is an owned type that moves rather than copies"),
        }
    }

    fn type_params_of(&self, of: Generic) -> &[TypeParam] {
        match of {
            Generic::Function(function) => &self.tree.function(function).type_params,
            Generic::Class(declared) | Generic::Type(declared) => match self.tree.stmt(declared) {
                Stmt::Item(item) => match &item.kind {
                    ItemKind::Class(class) => &class.type_params,
                    ItemKind::Interface { type_params, .. }
                    | ItemKind::TypeAlias { type_params, .. } => type_params,
                    _ => &[],
                },
                _ => &[],
            },
        }
    }

    fn generic_name(&self, of: Generic) -> String {
        match of {
            Generic::Function(function) => self.function_name(function),
            Generic::Class(declared) | Generic::Type(declared) => match self.tree.stmt(declared) {
                Stmt::Item(item) => match &item.kind {
                    ItemKind::Class(class) => format!("`{}`", self.tree.text(class.name.symbol)),
                    ItemKind::Interface { name, .. } | ItemKind::TypeAlias { name, .. } => {
                        format!("`{}`", self.tree.text(name.symbol))
                    }
                    _ => "the type".to_owned(),
                },
                _ => "the type".to_owned(),
            },
        }
    }

    /// The type that the type parameter number `index` of `of` stands
    /// for. In a copy of a function or of a class it is the type the
    /// copy is made for. In the code as it is written it is a type of
    /// its own, of which nothing is known: a value of it can be passed
    /// on, kept and returned, and nothing else.
    pub(super) fn type_parameter(&mut self, of: Generic, index: usize) -> Type {
        let bound = match of {
            Generic::Function(function) if self.tree.is_copy(function) => {
                Some(self.bound.get(&function))
            }
            Generic::Class(class) if self.tree.class_copied(class).is_some() => {
                Some(self.bound_classes.get(&class))
            }
            // A type is read once for each set of types it is used with.
            Generic::Type(declared) => {
                let mut read = self.types_read.iter().rev();
                let read = read.find(|(of, _)| *of == declared);
                read.map(|(_, types)| Some(types))
            }
            _ => None,
        };
        if let Some(bound) = bound {
            let bound = bound.and_then(|bound| bound.get(index));
            return bound.copied().unwrap_or(Type::Error);
        }
        if let Some(&known) = self.type_parameters.get(&(of, index)) {
            return known;
        }
        let written = self.type_params_of(of)[index].clone();
        let promised = written
            .constraint
            .and_then(|constraint| self.built_in(constraint));
        let constraint = written.constraint.filter(|_| promised.is_none());
        // What `extends` names is what is known of the type: its fields
        // and its methods.
        let asked = constraint.and_then(|constraint| {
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
        if let Some(promised) = promised {
            self.promised.insert(object, promised);
            if promised == BuiltIn::Copy {
                self.copy_parameters.insert(object);
            }
        }
        if let Some(asked) = asked {
            self.extended.insert(object, asked);
            self.extends_interface(object, asked);
        }
        self.type_parameters
            .insert((of, index), Type::Object(object));
        Type::Object(object)
    }

    fn extended_types_fit(&mut self, id: ExprId, of: Generic, bound: &[(Object, Type)]) -> bool {
        let mut fits = true;
        for &(parameter, to) in bound {
            if let Some(&asked) = self.promised.get(&parameter) {
                fits &= self.has_built_in(id, of, (parameter, to), asked);
                continue;
            }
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
            let (Expr::Call { callee, .. } | Expr::New { callee, .. }) = self.tree.expr(id) else {
                unreachable!("a type parameter is given its type by a call");
            };
            let name = self.generic_name(of);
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

    fn has_built_in(
        &mut self,
        id: ExprId,
        of: Generic,
        (parameter, to): (Object, Type),
        asked: BuiltIn,
    ) -> bool {
        let to = self.resolve(to);
        let Some(lacks) = self.lacks_built_in(to, asked).filter(|_| to != Type::Error) else {
            return true;
        };
        let at = match self.tree.expr(id) {
            Expr::Call { callee, .. } | Expr::New { callee, .. } => self.tree.expr_span(*callee),
            _ => self.tree.expr_span(id),
        };
        let name = self.generic_name(of);
        let parameter = self.type_text(Type::Object(parameter));
        let (asked, found) = (asked.name(), self.type_text(to));
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::TypeMismatch,
                format!(
                    "`{parameter}` of {name} extends `{asked}`, and this uses it with {}",
                    self.described(to)
                ),
                at,
                format!("`{parameter}` is `{found}` here"),
            )
            .with_help(format!("`{found}` {lacks}")),
        );
        false
    }

    pub(super) fn class_types_fit(&mut self, class: StmtId, types: &[Type], span: Span) -> bool {
        let of = Generic::Class(class);
        let mut fits = true;
        for (index, &to) in types.iter().enumerate() {
            let written = self.type_params_of(of).get(index).cloned();
            let asked = written
                .as_ref()
                .and_then(|written| written.constraint)
                .and_then(|constraint| self.built_in(constraint));
            let (Some(written), Some(asked)) = (written, asked) else {
                continue;
            };
            let to = self.resolve(to);
            let Some(lacks) = self.lacks_built_in(to, asked).filter(|_| to != Type::Error) else {
                continue;
            };
            fits = false;
            let name = self.generic_name(of);
            let parameter = self.tree.text(written.name.symbol).to_owned();
            let (asked, found) = (asked.name(), self.type_text(to));
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!(
                        "`{parameter}` of {name} extends `{asked}`, and this uses it with {}",
                        self.described(to)
                    ),
                    span,
                    format!("`{parameter}` is `{found}` here"),
                )
                .with_help(format!("`{found}` {lacks}")),
            );
        }
        fits
    }

    pub(super) fn is_type_parameter(&self, object: Object) -> bool {
        self.parameter_types.contains(&object)
    }

    pub(super) fn type_parameters_built(&mut self, function: FunctionId) -> bool {
        let written = self.tree.function(function);
        let Some(first) = written.type_params.first() else {
            return true;
        };
        let allowed = matches!(
            written.kind,
            FunctionKind::Declaration
                | FunctionKind::Method
                | FunctionKind::Arrow
                | FunctionKind::Expression
        );
        if !allowed {
            let what = "type parameters on this kind of function";
            self.unbuilt(first.name.span, what);
            return false;
        }
        true
    }

    pub(super) fn mentions_type_parameter(&self, ty: Type) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.mentions_type_parameter_seen(ty, &mut seen)
    }

    fn mentions_type_parameter_seen(
        &self,
        ty: Type,
        seen: &mut std::collections::HashSet<Object>,
    ) -> bool {
        match self.resolve(ty) {
            Type::Object(object) => {
                if self.is_type_parameter(object) {
                    return true;
                }
                if !seen.insert(object) {
                    return false;
                }
                let of_class = self.class_args.get(&object);
                let in_class = of_class.is_some_and(|(_, args)| {
                    let mut args = args.iter();
                    args.any(|&arg| self.mentions_type_parameter_seen(arg, seen))
                });
                in_class
                    || self
                        .objects
                        .fields(object)
                        .iter()
                        .any(|field| self.mentions_type_parameter_seen(field.ty, seen))
            }
            Type::Optional(optional) => {
                self.mentions_type_parameter_seen(self.optionals.inner(optional), seen)
            }
            Type::Array(array) | Type::View(array, _) => {
                self.mentions_type_parameter_seen(self.arrays.element(array), seen)
            }
            Type::FixedArray(fixed) => {
                self.mentions_type_parameter_seen(self.fixed_arrays.element(fixed), seen)
            }
            Type::Pointer(pointer) => {
                self.mentions_type_parameter_seen(self.pointee(pointer), seen)
            }
            Type::Atomic(atomic) => {
                self.mentions_type_parameter_seen(self.atomic_inner(atomic), seen)
            }
            Type::Union(union) => {
                let mut members = self.unions.members(union).iter();
                members.any(|&member| self.mentions_type_parameter_seen(member, seen))
            }
            Type::Function(callable) => {
                let function = self.callables.get(callable);
                let mut parts = function.params.iter().chain([&function.result]);
                parts.any(|&part| self.mentions_type_parameter_seen(part, seen))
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
            // types #arrays-map-and-set
            Type::Array(array) => {
                let element = self.with_bound(self.arrays.element(array), bound)?;
                Some(self.array_of(element))
            }
            Type::FixedArray(fixed) => {
                let length = self.fixed_arrays.length(fixed);
                let element = self.with_bound(self.fixed_arrays.element(fixed), bound)?;
                Some(self.fixed_array_of(element, length))
            }
            // types #a-part-of-an-array-is-a-view
            Type::View(array, kind) => {
                let element = self.with_bound(self.arrays.element(array), bound)?;
                let Type::Array(array) = self.array_of(element) else {
                    unreachable!("an array type is one");
                };
                Some(Type::View(array, kind))
            }
            Type::Pointer(pointer) => {
                let inner = self.with_bound(self.pointee(pointer), bound)?;
                Some(self.pointer_of(inner))
            }
            Type::Atomic(atomic) => {
                let inner = self.with_bound(self.atomic_inner(atomic), bound)?;
                Some(self.atomic_of(inner))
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
            // An object type written with a type parameter in a field.
            Type::Object(object)
                if !self.class_args.contains_key(&object) && !self.is_made_by_class(object) =>
            {
                let mut fields = self.objects.fields(object).to_vec();
                for field in &mut fields {
                    field.ty = self.with_bound(field.ty, bound)?;
                }
                Some(Type::Object(self.objects.listed(fields, 0)))
            }
            // A class with type parameters, used with other types.
            Type::Object(object) => {
                let (class, args) = self.class_args.get(&object)?.clone();
                let mut types = Vec::new();
                for arg in args {
                    types.push(self.with_bound(arg, bound)?);
                }
                Some(self.class_for(class, types, Span::new(0, 0)))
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

    fn bound_by_array(&mut self, id: ExprId, of: Generic) -> Vec<(Object, Type)> {
        let Generic::Function(function) = of else {
            return Vec::new();
        };
        let (Expr::Call { callee, .. }, Some(this)) =
            (self.tree.expr(id), self.names.receiver(function))
        else {
            return Vec::new();
        };
        let Expr::Member { object, .. } = self.tree.expr(*callee) else {
            return Vec::new();
        };
        if !self.tree.is_library(function) {
            return Vec::new();
        }
        self.signature(function);
        let asked = self.variables.get(&this).copied();
        let asked = asked.and_then(|asked| self.elements_of(asked));
        let found = self.exprs.get(object).copied();
        let found = found.and_then(|found| self.elements_of(found));
        match (asked.map(|asked| self.resolve(asked)), found) {
            (Some(Type::Object(wanted)), Some(element)) if self.is_type_parameter(wanted) => {
                vec![(wanted, element)]
            }
            _ => Vec::new(),
        }
    }

    /// The types that the call `id` uses `of` with, one for each of its
    /// type parameters: the ones written between `<` and `>`, or the
    /// types of the arguments passed where a parameter has the type of a
    /// type parameter. With an error when one cannot be told. `params`
    /// is what the function, or the constructor of the class, takes as it
    /// is written.
    pub(super) fn bound_by_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        of: Generic,
        args: &[Argument],
        params: &[Type],
    ) -> Option<Vec<(Object, Type)>> {
        let count = self.type_params_of(of).len();
        let parameters: Vec<Type> = (0..count)
            .map(|index| self.type_parameter(of, index))
            .collect();
        let object_of = |ty: Type| match ty {
            Type::Object(object) => object,
            _ => unreachable!("a type parameter stands for a type of its own"),
        };
        let type_args = match self.tree.expr(id) {
            Expr::Call { type_args, .. } | Expr::New { type_args, .. } => type_args.clone(),
            _ => Vec::new(),
        };
        let name = self.generic_name(of);
        // The array a method is called on says what the type of its
        // elements is, and the call writes the other types.
        let mut bound = self.bound_by_array(id, of);
        if !type_args.is_empty() {
            let open_indices: Vec<usize> = (0..parameters.len())
                .filter(|&index| {
                    !bound
                        .iter()
                        .any(|(known, _)| *known == object_of(parameters[index]))
                })
                .collect();
            let written_params = self.type_params_of(of).to_vec();
            let required = open_indices
                .iter()
                .rposition(|&index| written_params[index].default.is_none())
                .map_or(0, |last| last + 1);
            let max = open_indices.len();
            if type_args.len() < required || type_args.len() > max {
                let span = self.tree.type_span(type_args[0]);
                let span = span.to(self.tree.type_span(type_args[type_args.len() - 1]));
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::TypeArguments,
                    format!(
                        "{name} takes {max} type argument{}, and {} {} given",
                        if max == 1 { "" } else { "s" },
                        type_args.len(),
                        if type_args.len() == 1 { "is" } else { "are" }
                    ),
                    span,
                    "one for each type parameter".to_owned(),
                ));
                return None;
            }
            for (&index, &written) in open_indices.iter().zip(&type_args) {
                bound.push((object_of(parameters[index]), self.written_type(written)));
            }
            for &index in open_indices.iter().skip(type_args.len()) {
                if let Some(default_id) = written_params[index].default {
                    let default_ty = self.written_type(default_id);
                    let resolved = self.with_bound(default_ty, &bound).unwrap_or(default_ty);
                    bound.push((object_of(parameters[index]), resolved));
                }
            }
            let in_order = parameters.iter().map(|&parameter| {
                let of = object_of(parameter);
                let found = bound.iter().find(|(known, _)| *known == of);
                (of, found.map_or(Type::Error, |&(_, to)| to))
            });
            let bound: Vec<(Object, Type)> = in_order.collect();
            return self.extended_types_fit(id, of, &bound).then_some(bound);
        }
        for (index, (&param, argument)) in params.iter().zip(args).enumerate() {
            let (asked, takes_null) = match self.resolve(param) {
                Type::Optional(optional) => (self.optionals.inner(optional), true),
                param => (param, false),
            };
            // An array says what the type parameter its elements have is.
            // So does a view, where a view is asked for.
            if let Type::Array(array) | Type::View(array, _) = asked {
                let takes_view = matches!(asked, Type::View(..));
                let Type::Object(wanted) = self.resolve(self.arrays.element(array)) else {
                    continue;
                };
                let is_bound = bound.iter().any(|(of, _)| *of == wanted);
                if !self.is_type_parameter(wanted) || is_bound {
                    continue;
                }
                let is_rest = matches!(
                    of,
                    Generic::Function(f)
                        if self.tree.function(f).params.get(index).is_some_and(|p| p.rest)
                );
                let reported = self.diagnostics.len();
                let found = self.value(body, argument.value);
                self.diagnostics.truncate(reported);
                let element = if is_rest && !argument.spread {
                    match self.resolve(found) {
                        Type::Undecided(_) => Some(Type::Number),
                        Type::Error => None,
                        found => Some(found),
                    }
                } else {
                    match self.resolve(found) {
                        Type::View(given, _) if takes_view => Some(self.arrays.element(given)),
                        found => self.element_of(found),
                    }
                };
                if let Some(element) = element {
                    bound.push((wanted, element));
                }
                continue;
            }
            if let Type::Pointer(pointer) = asked {
                let Type::Object(wanted) = self.resolve(self.pointee(pointer)) else {
                    continue;
                };
                let is_bound = bound.iter().any(|(of, _)| *of == wanted);
                if !self.is_type_parameter(wanted) || is_bound {
                    continue;
                }
                let reported = self.diagnostics.len();
                let found = self.value(body, argument.value);
                self.diagnostics.truncate(reported);
                let found = match self.resolve(found) {
                    Type::Optional(optional) if takes_null => self.optionals.inner(optional),
                    found => found,
                };
                if let Type::Pointer(given) = self.resolve(found) {
                    bound.push((wanted, self.pointee(given)));
                }
                continue;
            }
            if let Type::Atomic(atomic) = asked {
                let Type::Object(wanted) = self.resolve(self.atomic_inner(atomic)) else {
                    continue;
                };
                let is_bound = bound.iter().any(|(of, _)| *of == wanted);
                if !self.is_type_parameter(wanted) || is_bound {
                    continue;
                }
                let reported = self.diagnostics.len();
                let found = self.value(body, argument.value);
                self.diagnostics.truncate(reported);
                let found = match self.resolve(found) {
                    Type::Optional(optional) if takes_null => self.optionals.inner(optional),
                    found => found,
                };
                if let Type::Atomic(given) = self.resolve(found) {
                    bound.push((wanted, self.atomic_inner(given)));
                }
                continue;
            }
            let Type::Object(asked) = asked else {
                continue;
            };
            // A class with type parameters says what they are where the
            // argument is the same class with types of its own.
            if let Some((class, wanted)) = self.class_args.get(&asked).cloned() {
                let reported = self.diagnostics.len();
                let found = self.value(body, argument.value);
                self.diagnostics.truncate(reported);
                let found = match self.resolve(found) {
                    Type::Optional(optional) if takes_null => self.optionals.inner(optional),
                    found => found,
                };
                let Type::Object(found) = found else {
                    continue;
                };
                let Some((of, given)) = self.class_args.get(&found).cloned() else {
                    continue;
                };
                if of != class {
                    continue;
                }
                for (wanted, given) in wanted.into_iter().zip(given) {
                    let Type::Object(wanted) = self.resolve(wanted) else {
                        continue;
                    };
                    let is_bound = bound.iter().any(|(of, _)| *of == wanted);
                    if self.is_type_parameter(wanted) && !is_bound {
                        bound.push((wanted, given));
                    }
                }
                continue;
            }
            // An object type says what the type parameters in its fields
            // are where the argument has those fields.
            if !self.is_type_parameter(asked) && self.mentions_type_parameter(Type::Object(asked)) {
                let reported = self.diagnostics.len();
                let found = self.value(body, argument.value);
                self.diagnostics.truncate(reported);
                let Type::Object(found) = self.resolve(found) else {
                    continue;
                };
                for field in self.objects.fields(asked).to_vec() {
                    let Type::Object(wanted) = self.resolve(field.ty) else {
                        continue;
                    };
                    let is_bound = bound.iter().any(|(of, _)| *of == wanted);
                    let given = self.objects.field(found, field.name);
                    if let (true, false, Some(given)) =
                        (self.is_type_parameter(wanted), is_bound, given)
                    {
                        let given = match self.resolve(given.ty) {
                            Type::Undecided(_) => Type::Number,
                            given => given,
                        };
                        bound.push((wanted, given));
                    }
                }
                continue;
            }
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
        let written_params = self.type_params_of(of).to_vec();
        for (index, &parameter) in parameters.iter().enumerate() {
            let param_obj = object_of(parameter);
            if bound.iter().any(|(known, _)| *known == param_obj) {
                continue;
            }
            if let Some(default_id) = written_params[index].default {
                let default_ty = self.written_type(default_id);
                let resolved = self.with_bound(default_ty, &bound).unwrap_or(default_ty);
                bound.push((param_obj, resolved));
            }
        }
        let unbound = parameters
            .iter()
            .position(|&parameter| !bound.iter().any(|(of, _)| *of == object_of(parameter)));
        if let Some(unbound) = unbound {
            let written = self.type_params_of(of)[unbound].name;
            let text = self.tree.text(written.symbol);
            let (Expr::Call { callee, .. } | Expr::New { callee, .. }) = self.tree.expr(id) else {
                unreachable!("a type parameter is given its type by a call");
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
                    "write the type after the name, as in `{}{}<number>(...)`",
                    if matches!(of, Generic::Class(_)) {
                        "new "
                    } else {
                        ""
                    },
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
        // What a type parameter stands for can be kept, and a view cannot.
        let view = bound
            .iter()
            .position(|&(_, to)| matches!(self.resolve(to), Type::View(..)));
        if let Some(view) = view {
            let written = self.type_params_of(of)[view].name;
            let text = self.tree.text(written.symbol);
            let (Expr::Call { callee, .. } | Expr::New { callee, .. }) = self.tree.expr(id) else {
                unreachable!("a type parameter is given its type by a call");
            };
            let found = self.described(bound[view].1);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeArguments,
                    format!("`{text}` cannot stand for a view, and this call gives it {found}"),
                    self.tree.expr_span(*callee),
                    format!("`{text}` would be {found} here"),
                )
                .with_help(
                    "a view borrows its array, and a value of the type `T` can be kept: \
                     `.clone()` gives an array of the same elements to pass"
                        .replace("`T`", &format!("`{text}`")),
                ),
            );
            return None;
        }
        // concurrency #tasks-cannot-outlive-their-owner
        // What a type parameter stands for can be held twice, and a
        // promise has one owner.
        let of_library =
            matches!(of, Generic::Function(function) if self.tree.is_library(function));
        if !of_library && bound.iter().any(|&(_, to)| self.holds_promise(to)) {
            let (Expr::Call { callee, .. } | Expr::New { callee, .. }) = self.tree.expr(id) else {
                unreachable!("a type parameter is given its type by a call");
            };
            self.unbuilt(
                self.tree.expr_span(*callee),
                "a type parameter that stands for a promise",
            );
            return None;
        }
        self.extended_types_fit(id, of, &bound).then_some(bound)
    }

    fn resolve_written_type_args(
        &mut self,
        of: Generic,
        args: &[TypeId],
        span: Span,
    ) -> Option<Vec<Type>> {
        let params = self.type_params_of(of).to_vec();
        let count = params.len();
        let required = params
            .iter()
            .rposition(|param| param.default.is_none())
            .map_or(0, |last| last + 1);
        if args.len() < required || args.len() > count {
            let name = self.generic_name(of);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeArguments,
                format!(
                    "{name} takes {count} type argument{}, and {} {} given",
                    if count == 1 { "" } else { "s" },
                    args.len(),
                    if args.len() == 1 { "is" } else { "are" }
                ),
                span,
                "one for each type parameter".to_owned(),
            ));
            return None;
        }
        let mut types: Vec<Type> = args.iter().map(|&arg| self.written_type(arg)).collect();
        if types.len() < count {
            let mut bound: Vec<(Object, Type)> = types
                .iter()
                .enumerate()
                .filter_map(|(index, &ty)| match self.type_parameter(of, index) {
                    Type::Object(param) => Some((param, ty)),
                    _ => None,
                })
                .collect();
            for (index, param) in params.iter().enumerate().skip(types.len()) {
                let default_ty = param
                    .default
                    .map_or(Type::Error, |default| self.written_type(default));
                let resolved = self.with_bound(default_ty, &bound).unwrap_or(default_ty);
                if let Type::Object(param_obj) = self.type_parameter(of, index) {
                    bound.push((param_obj, resolved));
                }
                types.push(resolved);
            }
        }
        Some(types)
    }

    pub(super) fn class_used_with(&mut self, class: StmtId, args: &[TypeId], span: Span) -> Type {
        let Some(types) = self.resolve_written_type_args(Generic::Class(class), args, span) else {
            return Type::Error;
        };
        if !self.class_types_fit(class, &types, span) {
            return Type::Error;
        }
        self.class_for(class, types, span)
    }

    /// The type alias or the interface that `declared` declares with type
    /// parameters, used with the types written as `args`:
    /// `Pair<number, string>`. Its own code is read with each type
    /// parameter standing for the type written. `span` is where the
    /// whole type is written.
    pub(super) fn type_used_with(&mut self, declared: StmtId, args: &[TypeId], span: Span) -> Type {
        let Some(types) = self.resolve_written_type_args(Generic::Type(declared), args, span)
        else {
            return Type::Error;
        };
        if types.contains(&Type::Error) {
            return Type::Error;
        }
        let read = (declared, types);
        if let Some(&made) = self.types_made.get(&read) {
            return made;
        }
        if self.types_read.contains(&read) {
            return self.part_of_itself(declared, span);
        }
        self.types_read.push(read.clone());
        let made = self.generic_type_read(declared);
        self.types_read.pop();
        self.types_made.insert(read, made);
        made
    }

    pub(super) fn generic_type_read(&mut self, declared: StmtId) -> Type {
        let Stmt::Item(item) = self.tree.stmt(declared) else {
            return Type::Error;
        };
        for param in self.type_params_of(Generic::Type(declared)).to_vec() {
            if let Some(written) = param.constraint {
                return self.unbuilt(
                    self.tree.type_span(written),
                    "a type parameter of a type with `extends`",
                );
            }
        }
        match &item.kind {
            ItemKind::TypeAlias { ty, .. } => self.written_type(*ty),
            ItemKind::Interface {
                name,
                extends,
                members,
                ..
            } => self.interface_type(*name, extends, members),
            _ => Type::Error,
        }
    }

    /// The class that `class` declares with type parameters, where those
    /// stand for `types`: the type of the copy of the class that is made
    /// for them. Where the copy is not made yet, it is noted as wanted,
    /// and the file is read again with it.
    pub(super) fn class_for(&mut self, class: StmtId, types: Vec<Type>, span: Span) -> Type {
        if types.contains(&Type::Error) {
            return Type::Error;
        }
        // Inside the class as it is written, the class with its own type
        // parameters is the class itself.
        let own: Vec<Type> = (0..types.len())
            .map(|index| self.type_parameter(Generic::Class(class), index))
            .collect();
        if own == types && self.tree.class_copied(class).is_none() {
            return self.declared_type(class, span);
        }
        let key = self.key_of(&types);
        let Some(copy) = self.tree.class_instance_for(class, &key) else {
            self.class_instances_wanted.push((class, key));
            return Type::Error;
        };
        self.bound_classes.insert(copy, types.clone());
        let ty = self.declared_type(copy, span);
        if let Type::Object(object) = ty {
            self.class_args.insert(object, (class, types));
            self.receivers_of(copy, ty);
        }
        ty
    }

    fn key_of(&self, types: &[Type]) -> String {
        let texts: Vec<String> = types
            .iter()
            .map(|&ty| {
                let mut text = self.type_text(ty);
                let mut owners = Vec::new();
                self.parameters_in(ty, &mut owners);
                for (of, index) in owners {
                    text.push_str(&format!(" #{of:?}.{index}"));
                }
                text
            })
            .collect();
        texts.join(", ")
    }

    fn parameters_in(&self, ty: Type, found: &mut Vec<(Generic, usize)>) {
        let mut seen = std::collections::HashSet::new();
        self.parameters_in_seen(ty, found, &mut seen);
    }

    fn parameters_in_seen(
        &self,
        ty: Type,
        found: &mut Vec<(Generic, usize)>,
        seen: &mut std::collections::HashSet<Object>,
    ) {
        match self.resolve(ty) {
            Type::Object(object) if self.is_type_parameter(object) => {
                let declared = self.type_parameters.iter();
                let mut declared: Vec<(Generic, usize)> = declared
                    .filter(|&(_, &known)| known == Type::Object(object))
                    .map(|(&of, _)| of)
                    .collect();
                declared.sort_by_key(|&(of, index)| (format!("{of:?}"), index));
                found.extend(declared);
            }
            Type::Object(object) => {
                if !seen.insert(object) {
                    return;
                }
                match self.class_args.get(&object) {
                    Some((_, args)) => {
                        for &arg in args {
                            self.parameters_in_seen(arg, found, seen);
                        }
                    }
                    None => {
                        for field in self.objects.fields(object) {
                            self.parameters_in_seen(field.ty, found, seen);
                        }
                    }
                }
            }
            Type::Optional(optional) => {
                self.parameters_in_seen(self.optionals.inner(optional), found, seen)
            }
            Type::Array(array) | Type::View(array, _) => {
                self.parameters_in_seen(self.arrays.element(array), found, seen)
            }
            Type::FixedArray(fixed) => {
                self.parameters_in_seen(self.fixed_arrays.element(fixed), found, seen)
            }
            Type::Union(union) => {
                for &member in self.unions.members(union) {
                    self.parameters_in_seen(member, found, seen);
                }
            }
            Type::Function(callable) => {
                let function = self.callables.get(callable);
                for &part in function.params.iter().chain([&function.result]) {
                    self.parameters_in_seen(part, found, seen);
                }
            }
            _ => {}
        }
    }

    /// The type of `new Class<...>(args)`, the expression `id`, where the
    /// class that `class` declares has type parameters: the copy of the
    /// class for the types written, or for the types of what its
    /// constructor is passed. `None` when those cannot be told, with the
    /// arguments checked.
    pub(super) fn generic_class_made(
        &mut self,
        body: &mut Body,
        id: ExprId,
        class: StmtId,
        args: &[Argument],
        expected: Option<Type>,
    ) -> Option<Type> {
        let span = self.tree.expr_span(id);
        // Where the `new` writes no types and passes nothing that says
        // them, the place its object goes to does, as in
        // `const seen: Set<string> = new Set()`.
        let says_types = !args.is_empty()
            || matches!(
                self.tree.expr(id),
                Expr::New { type_args, .. } if !type_args.is_empty()
            );
        let wanted = expected.map(|expected| self.without_null(expected));
        if let (false, Some(Type::Object(wanted))) = (says_types, wanted)
            && let Some((of, types)) = self.class_args.get(&wanted).cloned()
            && of == class
        {
            return Some(self.class_for(class, types, span));
        }
        let written = self.declared_type(class, span);
        let constructor = match written {
            Type::Object(object) => self.classes.constructor(object),
            _ => None,
        };
        let params = match constructor {
            Some(constructor) => self.signature(constructor).params.clone()?,
            None => Vec::new(),
        };
        let bound = self.bound_by_call(body, id, Generic::Class(class), args, &params);
        let Some(bound) = bound else {
            for argument in args {
                self.value(body, argument.value);
            }
            return None;
        };
        let types = bound.into_iter().map(|(_, to)| to).collect();
        Some(self.class_for(class, types, span))
    }
}
