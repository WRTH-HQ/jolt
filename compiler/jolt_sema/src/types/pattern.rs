//! Destructuring patterns: binding fields of objects and elements of arrays
//! in variable declarations and `for...of` loops.
// objects #objects

use crate::flow::Effect;
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{Declarator, Expr, ExprId, Pattern, PatternId, Symbol, VariableKind};

use super::checker::{Body, Checker};
use super::object::{Field, Listed, Taker};
use super::ty::{Type, ViewKind};

impl Checker<'_> {
    pub(super) fn destructured_declaration(
        &mut self,
        body: &mut Body,
        kind: VariableKind,
        declarator: &Declarator,
    ) {
        let span = self.tree.pattern_span(declarator.pattern);
        if body.function.is_none() {
            if let Some(init) = declarator.init {
                self.value(body, init);
            }
            self.unbuilt(span, "destructuring outside a function");
            self.bind_pattern_error(declarator.pattern);
            return;
        }
        let Some(init) = declarator.init else {
            let (error, message) = if kind == VariableKind::Const {
                (
                    ErrorName::ConstWithoutValue,
                    "a `const` declaration needs a value".to_owned(),
                )
            } else {
                (
                    ErrorName::VariableNeedsType,
                    "a destructuring declaration needs a value".to_owned(),
                )
            };
            self.diagnostics.push(Diagnostic::new(
                error,
                message,
                span,
                "nothing to take apart here".to_owned(),
            ));
            self.bind_pattern_error(declarator.pattern);
            return;
        };
        if matches!(self.tree.expr(init), Expr::Array(_) | Expr::Call { .. }) {
            self.promise_arrays_used.insert(init);
        }
        let written = declarator.ty.map(|ty| {
            let type_span = self.tree.type_span(ty);
            match self.place_type(ty) {
                Type::Void => (self.no_value_type(type_span), type_span),
                written => (written, type_span),
            }
        });
        let source_ty = match written {
            Some((expected, type_span)) => {
                self.expect(body, init, expected, |described| {
                    (type_span, format!("declared as {described}"))
                });
                expected
            }
            None => self.value(body, init),
        };
        let source_ty = self.resolve(source_ty);
        self.check_pattern(body, declarator.pattern, source_ty, true);
        let needs_owned = kind == VariableKind::Let || self.pattern_needs_owned(declarator.pattern);
        let takes_object = self.pattern_takes_object(declarator.pattern, source_ty);
        if takes_object && (needs_owned || self.borrowed_call_in(init).is_some()) {
            self.takes(init, source_ty, Taker::Place);
            if needs_owned {
                let effect = Effect {
                    takes: true,
                    ..Effect::default()
                };
                self.effects.insert(init, effect);
            }
        }
    }

    pub(super) fn check_pattern(
        &mut self,
        body: &mut Body,
        pattern: PatternId,
        source_ty: Type,
        allow_cleanup_move: bool,
    ) {
        let source_ty = self.resolve(source_ty);
        let span = self.tree.pattern_span(pattern);
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This => {}
            Pattern::Name(_) => {
                if let Some(variable) = self.names.binding(pattern) {
                    self.variables.insert(variable, source_ty);
                }
            }
            Pattern::Object { fields, rest } => {
                let object = match source_ty {
                    Type::Object(object) if !self.objects.is_tuple(object) => object,
                    Type::Error => {
                        self.bind_pattern_error(pattern);
                        return;
                    }
                    _ => {
                        let described = self.described(source_ty);
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::InvalidOperand,
                            format!(
                                "only an object can be taken apart with `{{ ... }}`, and this is \
                                 {described}"
                            ),
                            span,
                            format!("this is {described}"),
                        ));
                        self.bind_pattern_error(pattern);
                        return;
                    }
                };
                if rest.is_some() && self.has_cleanup(source_ty) {
                    let described = self.described(source_ty);
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::InvalidOperand,
                        format!(
                            "{described} has a cleanup, so it cannot be taken apart with `...`"
                        ),
                        span,
                        "an object with a cleanup stands for one thing, and cannot be taken apart"
                            .to_owned(),
                    ));
                    self.bind_pattern_error(pattern);
                    return;
                }
                if !allow_cleanup_move && rest.is_some() && self.has_cleanup(source_ty) {
                    self.bind_pattern_error(pattern);
                    return;
                }
                let mut seen: Vec<(Symbol, Span)> = Vec::new();
                for field in fields {
                    if let Some(&(_, first)) =
                        seen.iter().find(|&&(sym, _)| sym == field.key.symbol)
                    {
                        self.duplicate_field(field.key, first);
                    } else {
                        seen.push((field.key.symbol, field.key.span));
                    }
                    self.private_field_used(body, object, field.key);
                    let field_ty = match self.objects.field(object, field.key.symbol) {
                        Some(found) => self.resolve(found.ty),
                        None => {
                            self.no_such_field(object, field.key);
                            Type::Error
                        }
                    };
                    let bound_ty = match field.default {
                        Some(default_expr) => {
                            self.default_value(body, field.key.span, field_ty, default_expr, false)
                        }
                        None => field_ty,
                    };
                    match field.value {
                        Some(sub) => self.check_pattern(body, sub, bound_ty, allow_cleanup_move),
                        None => {
                            if let Some(variable) = self.names.name_binding(pattern, field.key) {
                                self.variables.insert(variable, bound_ty);
                            }
                        }
                    }
                }
                if let Some(rest_name) = rest {
                    if self.has_private_outside(body, object) {
                        let described = self.described(source_ty);
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::PrivateMember,
                            format!(
                                "{described} has private fields and cannot be taken apart with \
                                 `...` here"
                            ),
                            rest_name.span,
                            "only the methods of its class can read its private fields".to_owned(),
                        ));
                        if let Some(variable) = self.names.name_binding(pattern, *rest_name) {
                            self.variables.insert(variable, Type::Error);
                        }
                        return;
                    }
                    let remaining: Vec<Field> = self
                        .objects
                        .fields(object)
                        .iter()
                        .filter(|field| !seen.iter().any(|&(sym, _)| sym == field.name))
                        .map(|field| Field {
                            name: field.name,
                            ty: field.ty,
                            readonly: false,
                            always: None,
                        })
                        .collect();
                    let rest_obj = self
                        .objects
                        .intern(remaining, Listed::Object(rest_name.span.start));
                    if let Some(variable) = self.names.name_binding(pattern, *rest_name) {
                        self.variables.insert(variable, Type::Object(rest_obj));
                    }
                }
            }
            Pattern::Array { elements, rest } => {
                if let Type::Object(tuple) = source_ty
                    && self.objects.is_tuple(tuple)
                {
                    let fields = self.objects.fields(tuple).to_vec();
                    if elements.len() > fields.len() {
                        let described = self.described(source_ty);
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::TypeMismatch,
                            format!(
                                "{described} has {} elements, and this pattern asks for {}",
                                fields.len(),
                                elements.len()
                            ),
                            span,
                            format!("only {} elements exist", fields.len()),
                        ));
                        self.bind_pattern_error(pattern);
                        return;
                    }
                    for (index, maybe_elem) in elements.iter().enumerate() {
                        let Some(element) = maybe_elem else {
                            continue;
                        };
                        let elem_span = self.tree.pattern_span(element.pattern);
                        let slot_ty = self.resolve(fields[index].ty);
                        let bound_ty = match element.default {
                            Some(default_expr) => {
                                self.default_value(body, elem_span, slot_ty, default_expr, false)
                            }
                            None => slot_ty,
                        };
                        self.check_pattern(body, element.pattern, bound_ty, allow_cleanup_move);
                    }
                    if let Some(rest_pattern) = rest {
                        let rest_types: Vec<Type> =
                            fields[elements.len()..].iter().map(|f| f.ty).collect();
                        let rest_ty = self.tuple_of(&rest_types);
                        self.check_pattern(body, *rest_pattern, rest_ty, allow_cleanup_move);
                    }
                    return;
                }
                if let Type::View(_, ViewKind::Picks) = source_ty {
                    self.not_of_lazy_view(span, "elements to take apart");
                    self.bind_pattern_error(pattern);
                    return;
                }
                let element_ty = match self.elements_of(source_ty) {
                    Some(elem) => self.resolve(elem),
                    None if source_ty == Type::Error => {
                        self.bind_pattern_error(pattern);
                        return;
                    }
                    None => {
                        let described = self.described(source_ty);
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::InvalidOperand,
                            format!(
                                "only an array or tuple can be taken apart with `[ ... ]`, and \
                                 this is {described}"
                            ),
                            span,
                            format!("this is {described}"),
                        ));
                        self.bind_pattern_error(pattern);
                        return;
                    }
                };
                for element in elements.iter().flatten() {
                    let elem_span = self.tree.pattern_span(element.pattern);
                    let bound_ty = match element.default {
                        Some(default_expr) => {
                            self.default_value(body, elem_span, element_ty, default_expr, true)
                        }
                        None => element_ty,
                    };
                    self.check_pattern(body, element.pattern, bound_ty, allow_cleanup_move);
                }
                if let Some(rest_pattern) = rest {
                    let rest_ty = self.array_of(element_ty);
                    self.check_pattern(body, *rest_pattern, rest_ty, allow_cleanup_move);
                }
            }
        }
    }

    fn default_value(
        &mut self,
        body: &mut Body,
        target_span: Span,
        found_ty: Type,
        default_expr: ExprId,
        for_array: bool,
    ) -> Type {
        let found_ty = self.resolve(found_ty);
        if found_ty == Type::Error {
            self.value(body, default_expr);
            return Type::Error;
        }
        let expected = match found_ty {
            Type::Optional(optional) => self.optionals.inner(optional),
            ty if for_array => ty,
            ty => {
                self.value(body, default_expr);
                let described = self.described(ty);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::NeverNull,
                        format!("a default applies to `null`, and this field is {described}"),
                        self.tree.expr_span(default_expr),
                        "this field is never `null`".to_owned(),
                    )
                    .with_help("remove the default".to_owned()),
                );
                return ty;
            }
        };
        let fits = self.expect(body, default_expr, expected, |described| {
            (target_span, format!("expected {described}"))
        });
        if fits {
            self.takes(default_expr, expected, Taker::Place);
        }
        expected
    }

    pub(super) fn pattern_needs_owned(&self, pattern: PatternId) -> bool {
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This | Pattern::Name(_) => false,
            Pattern::Object { fields, rest } => {
                if rest.is_some() {
                    return true;
                }
                fields.iter().any(|field| {
                    let has_default_object = field.default.is_some()
                        && match field.value {
                            Some(sub) => self.pattern_binds_object(sub),
                            None => self
                                .names
                                .name_binding(pattern, field.key)
                                .and_then(|var| self.variables.get(&var).copied())
                                .is_some_and(|ty| self.holds_object(ty)),
                        };
                    has_default_object
                        || field.value.is_some_and(|sub| self.pattern_needs_owned(sub))
                })
            }
            Pattern::Array { elements, rest } => {
                if rest.is_some() {
                    return true;
                }
                elements.iter().flatten().any(|element| {
                    (element.default.is_some() && self.pattern_binds_object(element.pattern))
                        || self.pattern_needs_owned(element.pattern)
                })
            }
        }
    }

    fn pattern_binds_object(&self, pattern: PatternId) -> bool {
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This => false,
            Pattern::Name(_) => self
                .names
                .binding(pattern)
                .and_then(|var| self.variables.get(&var).copied())
                .is_some_and(|ty| self.holds_object(ty)),
            Pattern::Object { fields, rest } => {
                let in_fields = fields.iter().any(|field| match field.value {
                    Some(sub) => self.pattern_binds_object(sub),
                    None => self
                        .names
                        .name_binding(pattern, field.key)
                        .and_then(|var| self.variables.get(&var).copied())
                        .is_some_and(|ty| self.holds_object(ty)),
                });
                let in_rest = rest
                    .and_then(|rest_name| self.names.name_binding(pattern, rest_name))
                    .and_then(|var| self.variables.get(&var).copied())
                    .is_some_and(|ty| match self.resolve(ty) {
                        Type::Object(obj) => self
                            .objects
                            .fields(obj)
                            .iter()
                            .any(|field| self.holds_object(field.ty)),
                        other => self.holds_object(other),
                    });
                in_fields || in_rest
            }
            Pattern::Array { elements, rest } => {
                elements
                    .iter()
                    .flatten()
                    .any(|elem| self.pattern_binds_object(elem.pattern))
                    || rest.is_some_and(|sub| self.pattern_binds_object(sub))
            }
        }
    }

    pub(super) fn pattern_takes_object(&self, pattern: PatternId, source_ty: Type) -> bool {
        let source_ty = self.resolve(source_ty);
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This => false,
            Pattern::Name(_) => self.holds_object(source_ty),
            Pattern::Object { fields, rest } => {
                let Type::Object(object) = source_ty else {
                    return false;
                };
                let taken_in_fields = fields.iter().any(|field| {
                    let Some(found) = self.objects.field(object, field.key.symbol) else {
                        return false;
                    };
                    match field.value {
                        Some(sub) => self.pattern_takes_object(sub, found.ty),
                        None => self.holds_object(found.ty),
                    }
                });
                let taken_in_rest = rest.is_some()
                    && self.objects.fields(object).iter().any(|field| {
                        !fields.iter().any(|f| f.key.symbol == field.name)
                            && self.holds_object(field.ty)
                    });
                taken_in_fields || taken_in_rest
            }
            Pattern::Array { elements, rest } => {
                if let Type::Object(tuple) = source_ty
                    && self.objects.is_tuple(tuple)
                {
                    let fields = self.objects.fields(tuple);
                    let taken_in_elems = elements.iter().enumerate().any(|(idx, maybe_elem)| {
                        let (Some(elem), Some(field)) = (maybe_elem, fields.get(idx)) else {
                            return false;
                        };
                        self.pattern_takes_object(elem.pattern, field.ty)
                    });
                    let taken_in_rest = rest.is_some()
                        && fields
                            .get(elements.len()..)
                            .is_some_and(|tail| tail.iter().any(|f| self.holds_object(f.ty)));
                    return taken_in_elems || taken_in_rest;
                }
                let Some(elem_ty) = self.elements_of(source_ty) else {
                    return false;
                };
                if !self.holds_object(elem_ty) {
                    return false;
                }
                rest.is_some() || elements.iter().any(Option::is_some)
            }
        }
    }

    fn bind_pattern_error(&mut self, pattern: PatternId) {
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This => {}
            Pattern::Name(_) => {
                if let Some(variable) = self.names.binding(pattern) {
                    self.variables.insert(variable, Type::Error);
                }
            }
            Pattern::Object { fields, rest } => {
                for field in fields {
                    match field.value {
                        Some(sub) => self.bind_pattern_error(sub),
                        None => {
                            if let Some(variable) = self.names.name_binding(pattern, field.key) {
                                self.variables.insert(variable, Type::Error);
                            }
                        }
                    }
                }
                if let Some(rest_name) = rest
                    && let Some(variable) = self.names.name_binding(pattern, *rest_name)
                {
                    self.variables.insert(variable, Type::Error);
                }
            }
            Pattern::Array { elements, rest } => {
                for element in elements.iter().flatten() {
                    self.bind_pattern_error(element.pattern);
                }
                if let Some(rest_pattern) = rest {
                    self.bind_pattern_error(*rest_pattern);
                }
            }
        }
    }
}
