//! Type checking for `parse<T>` and `stringify` from `std/json`.
// projects #the-standard-library

use std::collections::HashSet;

use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::syntax::{Argument, ExprId, TypeId};

use super::checker::{Body, Checker};
use super::ty::{Object, Type};

/// A checked call to `parse<T>` or `stringify` from `std/json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonCall {
    Parse { target: Type, error: Type },
    Stringify { value: Type },
}

impl Checker<'_> {
    pub(super) fn json_parse_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        let [arg] = args else {
            self.wrong_argument_count(span, ("parse", None), args, 1..=1);
            return Type::Error;
        };
        if arg.spread {
            return self.unbuilt(
                self.tree.expr_span(arg.value),
                "arguments spread from an array",
            );
        }
        let arg_span = self.tree.expr_span(arg.value);
        self.expect(body, arg.value, Type::String, |_| {
            (arg_span, "the JSON text to parse".to_owned())
        });
        let [target_node] = type_args else {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeArguments,
                format!(
                    "`parse` takes 1 type argument, and {} given",
                    type_args.len()
                ),
                span,
                "write the target type, as in `parse<User>(text)`".to_owned(),
            ));
            return Type::Error;
        };
        let target_span = self.tree.type_span(*target_node);
        let target = match self.written_type(*target_node) {
            Type::Void => self.no_value_type(target_span),
            ty => ty,
        };
        if target != Type::Error && !self.is_json_type(target, true, &mut HashSet::new()) {
            let described = self.described(target);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("`parse` cannot decode {described}"),
                target_span,
                "this type cannot be parsed from JSON".to_owned(),
            ));
            return Type::Error;
        }
        let Some(error_stmt) = self.names.json_error() else {
            return Type::Error;
        };
        let error = self.declared_type(error_stmt, span);
        self.json_calls
            .insert(id, JsonCall::Parse { target, error });
        self.result_made_of(target, error, span.start)
    }

    pub(super) fn json_stringify_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        let [arg] = args else {
            self.wrong_argument_count(span, ("stringify", None), args, 1..=1);
            return Type::Error;
        };
        if arg.spread {
            return self.unbuilt(
                self.tree.expr_span(arg.value),
                "arguments spread from an array",
            );
        }
        let arg_span = self.tree.expr_span(arg.value);
        let value_ty = match type_args {
            [] => {
                let ty = self.value(body, arg.value);
                self.resolve(ty)
            }
            [expected_node] => {
                let expected = match self.written_type(*expected_node) {
                    Type::Void => self.no_value_type(self.tree.type_span(*expected_node)),
                    ty => ty,
                };
                self.expect(body, arg.value, expected, |_| {
                    (arg_span, "the value to encode as JSON".to_owned())
                });
                expected
            }
            _ => {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::TypeArguments,
                    format!(
                        "`stringify` takes at most 1 type argument, and {} given",
                        type_args.len()
                    ),
                    span,
                    "pass at most one type argument".to_owned(),
                ));
                self.value(body, arg.value);
                return Type::Error;
            }
        };
        if value_ty != Type::Error && !self.is_json_type(value_ty, false, &mut HashSet::new()) {
            let described = self.described(value_ty);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("`stringify` cannot encode {described}"),
                arg_span,
                "this type cannot be written as JSON".to_owned(),
            ));
            return Type::Error;
        }
        self.json_calls
            .insert(id, JsonCall::Stringify { value: value_ty });
        Type::String
    }

    fn is_json_type(&self, ty: Type, for_parse: bool, seen: &mut HashSet<Object>) -> bool {
        match ty {
            Type::Number
            | Type::F32
            | Type::Integer(_)
            | Type::Boolean
            | Type::String
            | Type::StringSet(_)
            | Type::Undecided(_)
            | Type::Error => true,
            Type::Null => !for_parse,
            Type::Enum(kind) => self.is_json_type(self.enums.kept_as(kind), for_parse, seen),
            Type::Optional(optional) => {
                self.is_json_type(self.optionals.inner(optional), for_parse, seen)
            }
            Type::Array(array) => self.is_json_type(self.arrays.element(array), for_parse, seen),
            Type::FixedArray(fixed) => {
                self.is_json_type(self.fixed_arrays.element(fixed), for_parse, seen)
            }
            Type::Object(object) => {
                if self.names.json_value().is_some()
                    && self.classes.of(object) == self.names.json_value()
                {
                    return true;
                }
                if self.interfaces.methods(object).is_some() {
                    return false;
                }
                if for_parse && self.classes.cleanup(object).is_some() {
                    return false;
                }
                if !seen.insert(object) {
                    return true;
                }
                let fields = self.objects.fields(object);
                fields
                    .iter()
                    .all(|field| self.is_json_type(field.ty, for_parse, seen))
            }
            Type::StringPos
            | Type::Union(_)
            | Type::View(..)
            | Type::Function(_)
            | Type::Promise(_)
            | Type::Channel(_)
            | Type::Shared(_)
            | Type::Weak(_)
            | Type::TaskGroup
            | Type::Pointer(_)
            | Type::Atomic(_)
            | Type::Arena
            | Type::Void => false,
        }
    }
}
