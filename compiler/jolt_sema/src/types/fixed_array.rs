//! Fixed-size inline arrays: `Array<T, N>`, `T[N]`, and `Array.fill(v)`.
// low-level #fixed-size-arrays

use std::collections::HashMap;

use crate::names::VariableId;
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::literal;
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{self, Argument, ArrayLength, Expr, ExprId, Name, TypeId};

use super::checker::{Body, Checker};
use super::object::Taker;
use super::ty::{FixedArray, Type, ViewKind};

const MAX_FIXED_ARRAY_LENGTH: usize = 1 << 24;

/// Every fixed-size array type of a program, keyed by `(element, length)`.
#[derive(Debug, Default)]
pub struct FixedArrays {
    items: Vec<(Type, usize)>,
    by_key: HashMap<(Type, usize), FixedArray>,
}

impl FixedArrays {
    fn of(&mut self, element: Type, length: usize) -> FixedArray {
        if let Some(&fixed) = self.by_key.get(&(element, length)) {
            return fixed;
        }
        let fixed = FixedArray::new(self.items.len());
        self.items.push((element, length));
        self.by_key.insert((element, length), fixed);
        fixed
    }

    pub(super) fn element(&self, fixed: FixedArray) -> Type {
        self.items[fixed.index()].0
    }

    pub(super) fn length(&self, fixed: FixedArray) -> usize {
        self.items[fixed.index()].1
    }
}

impl Checker<'_> {
    pub(super) fn fixed_array_of(&mut self, element: Type, length: usize) -> Type {
        match self.resolve(element) {
            Type::Error => Type::Error,
            Type::Undecided(open) => {
                let decided = self.decisions.unforced(open);
                self.decisions.decide(open, decided);
                Type::FixedArray(self.fixed_arrays.of(decided, length))
            }
            element => Type::FixedArray(self.fixed_arrays.of(element, length)),
        }
    }

    pub(super) fn array_generic_type(&mut self, id: TypeId) -> Type {
        let span = self.tree.type_span(id);
        let syntax::Type::Name { args, .. } = self.tree.ty(id) else {
            unreachable!("an `Array<T, N>` type is written as a name");
        };
        let [elem_id, len_id] = args[..] else {
            let count = args.len();
            let help = if count == 1 {
                "write `T[]` for a growable array, or `Array<T, N>` for a fixed-size array"
            } else {
                "write the element type and length, as in `Array<u8, 4>`"
            };
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeArguments,
                    format!("`Array` takes 2 type arguments, and {count} given"),
                    span,
                    "expected element type and fixed length".to_owned(),
                )
                .with_help(help.to_owned()),
            );
            return Type::Error;
        };
        let elem_span = self.tree.type_span(elem_id);
        let element = match self.written_type(elem_id) {
            Type::Void => self.no_value_type(elem_span),
            ty => ty,
        };
        if self.cleanup_not_kept_in(
            elem_span,
            element,
            "a fixed-size array of objects with a cleanup",
        ) {
            return Type::Error;
        }
        let len_span = self.tree.type_span(len_id);
        let length = match self.tree.ty(len_id) {
            syntax::Type::Number(sym) => {
                self.parse_fixed_length(len_span, Some(self.tree.text(*sym)), None)
            }
            syntax::Type::Name { .. } => {
                let var = self.names.array_length(len_id);
                self.parse_fixed_length(len_span, None, var)
            }
            _ => self.parse_fixed_length(len_span, None, None),
        };
        match length {
            Some(length) => self.fixed_array_of(element, length),
            None => Type::Error,
        }
    }

    pub(super) fn fixed_array_suffix_type(
        &mut self,
        id: TypeId,
        elem_id: TypeId,
        length: &ArrayLength,
    ) -> Type {
        let elem_span = self.tree.type_span(elem_id);
        let element = match self.written_type(elem_id) {
            Type::Void => self.no_value_type(elem_span),
            ty => ty,
        };
        if self.cleanup_not_kept_in(
            elem_span,
            element,
            "a fixed-size array of objects with a cleanup",
        ) {
            return Type::Error;
        }
        let span = self.tree.type_span(id);
        let resolved = match length {
            ArrayLength::Number(sym) => {
                self.parse_fixed_length(span, Some(self.tree.text(*sym)), None)
            }
            ArrayLength::Name(name) => {
                let var = self.names.array_length(id);
                self.parse_fixed_length(name.span, None, var)
            }
        };
        match resolved {
            Some(n) => self.fixed_array_of(element, n),
            None => Type::Error,
        }
    }

    fn parse_fixed_length(
        &mut self,
        span: Span,
        text: Option<&str>,
        var: Option<VariableId>,
    ) -> Option<usize> {
        let raw = if let Some(text) = text {
            literal::whole(text)
        } else if let Some(var) = var {
            self.const_whole_length(var)
        } else {
            None
        };
        match raw.and_then(|n| usize::try_from(n).ok()) {
            Some(n) if n <= MAX_FIXED_ARRAY_LENGTH => Some(n),
            _ => {
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::InvalidOperand,
                        "fixed-size array length must be a non-negative whole-number constant"
                            .to_owned(),
                        span,
                        "expected a constant non-negative whole number".to_owned(),
                    )
                    .with_help("write a constant size such as `Array<u8, 4>`".to_owned()),
                );
                None
            }
        }
    }

    fn const_whole_length(&self, var: VariableId) -> Option<i128> {
        let expr = self.constants.get(&var).copied().flatten()?;
        if let Some(&n) = self.literals.get(&expr) {
            return Some(n);
        }
        if let Expr::Number(sym) = self.tree.expr(expr) {
            return literal::whole(self.tree.text(*sym));
        }
        None
    }

    pub(super) fn fixed_array_written(
        &mut self,
        body: &mut Body,
        span: Span,
        elements: &[Argument],
        fixed: FixedArray,
    ) -> Type {
        let elem_ty = self.fixed_arrays.element(fixed);
        let length = self.fixed_arrays.length(fixed);
        let mut has_spread = false;
        for element in elements {
            if element.spread {
                has_spread = true;
                self.value(body, element.value);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidOperand,
                    "`...` cannot be used in a fixed-size array literal".to_owned(),
                    self.tree.expr_span(element.value),
                    "write each element directly, or use `Array.fill(...)`".to_owned(),
                ));
            }
        }
        if !has_spread && elements.len() != length {
            for element in elements {
                self.value(body, element.value);
            }
            let described = self.type_text(Type::FixedArray(fixed));
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!(
                    "`{described}` needs {length} elements, and {} given",
                    elements.len()
                ),
                span,
                format!("expected {length} elements"),
            ));
            return Type::Error;
        }
        if has_spread {
            return Type::Error;
        }
        for element in elements {
            let fits = self.expect(body, element.value, elem_ty, |described| {
                (span, format!("the fixed-size array holds {described}"))
            });
            if fits {
                self.takes(element.value, elem_ty, Taker::Place);
            }
        }
        Type::FixedArray(fixed)
    }

    pub(super) fn array_fill_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        expected: Option<Type>,
    ) -> Option<Type> {
        let Expr::Call {
            callee,
            type_args,
            args,
            optional: false,
        } = self.tree.expr(id)
        else {
            return None;
        };
        let Some(("Array", name)) = self.names.library_member(self.tree, *callee) else {
            return None;
        };
        let span = self.tree.expr_span(id);
        let method = self.tree.text(name.symbol);
        if method == "from" {
            return Some(self.array_from_called(body, id, *callee, type_args, args, expected));
        }
        if method != "fill" {
            for argument in args {
                self.value(body, argument.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::UnknownMember,
                format!("`Array` has no `{method}`"),
                name.span,
                "use `Array.fill(value)` or `Array.from({ length }, fn)`".to_owned(),
            ));
            return Some(Type::Error);
        }
        let target = if !type_args.is_empty() {
            let [elem_id, len_id] = type_args[..] else {
                for argument in args {
                    self.value(body, argument.value);
                }
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::TypeArguments,
                    format!(
                        "`Array.fill` takes 2 type arguments, and {} given",
                        type_args.len()
                    ),
                    span,
                    "write element type and length, as in `Array.fill<u8, 4>(0)`".to_owned(),
                ));
                return Some(Type::Error);
            };
            let elem_span = self.tree.type_span(elem_id);
            let element = match self.written_type(elem_id) {
                Type::Void => self.no_value_type(elem_span),
                ty => ty,
            };
            let len_span = self.tree.type_span(len_id);
            let length = match self.tree.ty(len_id) {
                syntax::Type::Number(sym) => {
                    self.parse_fixed_length(len_span, Some(self.tree.text(*sym)), None)
                }
                _ => self.parse_fixed_length(len_span, None, None),
            };
            match length {
                Some(n) => match self.fixed_array_of(element, n) {
                    Type::FixedArray(fixed) => Some(fixed),
                    _ => return Some(Type::Error),
                },
                None => return Some(Type::Error),
            }
        } else {
            match expected.map(|ty| self.resolve(self.without_null(ty))) {
                Some(Type::FixedArray(fixed)) => Some(fixed),
                _ => None,
            }
        };
        let Some(fixed) = target else {
            for argument in args {
                self.value(body, argument.value);
            }
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::VariableNeedsType,
                    "`Array.fill` needs a fixed-size array type".to_owned(),
                    span,
                    "element type and length are not known here".to_owned(),
                )
                .with_help(
                    "give the variable a type, as in `const zeros: Array<u8, 16> = Array.fill(0)`, \
                     or write `Array.fill<u8, 16>(0)`"
                        .to_owned(),
                ),
            );
            return Some(Type::Error);
        };
        if args.len() != 1 || args[0].spread {
            for argument in args {
                self.value(body, argument.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`Array.fill` takes 1 argument, and {} given", args.len()),
                span,
                "pass the initial element value, as in `Array.fill(0)`".to_owned(),
            ));
            return Some(Type::Error);
        }
        let elem_ty = self.fixed_arrays.element(fixed);
        if self.cleanup_not_kept_in(
            span,
            elem_ty,
            "a fixed-size array of objects with a cleanup",
        ) {
            return Some(Type::Error);
        }
        self.expect(body, args[0].value, elem_ty, |described| {
            (span, format!("the fixed-size array holds {described}"))
        });
        Some(Type::FixedArray(fixed))
    }

    pub(super) fn fixed_array_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        callee: ExprId,
        (object, name): (ExprId, Name),
        args: &[Argument],
    ) -> Option<Type> {
        let on = self
            .exprs
            .get(&object)
            .copied()
            .map(|ty| self.resolve(ty))?;
        let Type::FixedArray(fixed) = on else {
            return None;
        };
        let elem_ty = self.fixed_arrays.element(fixed);
        let text = self.tree.text(name.symbol);
        match text {
            "view" | "slice" => {
                let array_ty = self.array_of(elem_ty);
                let view = self.view_of(array_ty, ViewKind::Reads);
                for argument in args {
                    self.expect_whole_position(body, argument.value, name.span, text);
                }
                if args.len() > 2 {
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::WrongArgumentCount,
                        format!(
                            "`{text}` takes at most 2 arguments, and {} given",
                            args.len()
                        ),
                        self.tree.expr_span(id),
                        "pass start and optional end index".to_owned(),
                    ));
                }
                self.view_given(id, callee, view);
                Some(view)
            }
            "pointer" => {
                self.library_arguments(body, id, name, &[], 0, args);
                Some(self.pointer_of(elem_ty))
            }
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                let described = self.described(on);
                let mut diagnostic = Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("{described} has no method `{text}`"),
                    name.span,
                    "not a method of a fixed-size array".to_owned(),
                );
                if matches!(
                    text,
                    "push" | "pop" | "shift" | "unshift" | "splice" | "clear"
                ) {
                    diagnostic = diagnostic.with_help(
                        "a fixed-size array cannot change length; use `T[]` for a growable array"
                            .to_owned(),
                    );
                }
                self.diagnostics.push(diagnostic);
                Some(Type::Error)
            }
        }
    }

    fn expect_whole_position(&mut self, body: &mut Body, arg: ExprId, at: Span, method: &str) {
        let found = self.value(body, arg);
        let found = self.resolve(found);
        let is_number = matches!(
            found,
            Type::Number | Type::Integer(_) | Type::Undecided(_) | Type::Error
        );
        if !is_number {
            let described = self.described(found);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!("`{method}` takes a position, and this is {described}"),
                    self.tree.expr_span(arg),
                    format!("this is {described}"),
                )
                .with_secondary(at, format!("passed to `{method}`")),
            );
        }
    }
}
