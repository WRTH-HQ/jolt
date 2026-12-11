//! Text from a value and a number from text: `Number`, `parseFloat`,
//! `parseInt`, `String`, `toString` and `toFixed`, with `NaN`, `Infinity`
//! and what `Number` tells about a number.
// types #numbers

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::source::Span;
use crate::syntax::{Argument, ExprId, Name};

use super::checker::{Body, Checker};
use super::ty::{Integer, Type};

/// The number type that the name `text` stands for where it is written
/// as a value, as `i32` is in `i32.parse(text)`.
pub fn number_type_named(text: &str) -> Option<Type> {
    match text {
        "number" | "f64" => Some(Type::Number),
        "f32" => Some(Type::F32),
        _ => Integer::named(text).map(Type::Integer),
    }
}

impl Checker<'_> {
    /// The type of the call `id` of `name(args)`, where `name` is a
    /// function of the library that gives a number from text or text from
    /// a value. `None` for any other function.
    pub(super) fn conversion_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Option<Type> {
        match self.tree.text(name.symbol) {
            // A number comes from text with `parse`, which says where
            // the text is no number.
            "Number" => {
                for argument in args {
                    self.value(body, argument.value);
                }
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::NotAFunction,
                        "`Number` does not make a number from a value".to_owned(),
                        name.span,
                        "called here".to_owned(),
                    )
                    .with_help(
                        "`number.parse(text)` gives a `number?`, which is `null` where the \
                         text is not a number: check it, or give a value to use in its place \
                         with `??`"
                            .to_owned(),
                    ),
                );
                Some(Type::Error)
            }
            "String" => {
                let mut sides = Vec::new();
                for argument in args {
                    sides.push((argument.value, self.value(body, argument.value)));
                }
                self.library_argument_count(id, name, 1..=1, args);
                self.joined("`String`", &sides);
                Some(Type::String)
            }
            _ => None,
        }
    }

    pub(super) fn type_as_value(&mut self, span: Span, text: &str) -> Type {
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::InvalidOperand,
                format!("`{text}` is a type, and a value is needed here"),
                span,
                "this is not a value".to_owned(),
            )
            .with_help(format!(
                "`{text}.parse(text)` is a call that gives a value: the number a string \
                 writes, or `null`"
            )),
        );
        Type::Error
    }

    /// The type of the call `id` of `target.name(args)`, where `target` is
    /// the type a number type's name stands for: `parse` gives the number
    /// that all of a string writes, or `null`. A whole number is read in
    /// base 10, or in the base passed after the string.
    pub(super) fn parse_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (target, name): (Type, Name),
        args: &[Argument],
    ) -> Type {
        let text = self.tree.text(name.symbol);
        if text != "parse" {
            for argument in args {
                self.value(body, argument.value);
            }
            let described = self.type_text(target);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::UnknownMember,
                format!("`{described}` has no `{text}`"),
                name.span,
                format!("`{described}.parse(text)` reads a number from text"),
            ));
            return Type::Error;
        }
        let takes_base = matches!(target, Type::Integer(_));
        let params: &[Type] = if takes_base {
            &[Type::String, Type::Number]
        } else {
            &[Type::String]
        };
        self.library_arguments(body, id, name, params, usize::from(takes_base), args);
        self.optional(target)
    }

    pub(super) fn number_asked(
        &mut self,
        body: &mut Body,
        id: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Type {
        let text = self.tree.text(name.symbol);
        if let "isNaN" | "isFinite" | "isInteger" = text {
            self.library_arguments(body, id, name, &[Type::Number], 0, args);
            return Type::Boolean;
        }
        for argument in args {
            self.value(body, argument.value);
        }
        self.diagnostics.push(Diagnostic::new(
            ErrorName::UnknownMember,
            format!("`Number` has no `{text}`"),
            name.span,
            "not a part of `Number`".to_owned(),
        ));
        Type::Error
    }

    /// The type of the call `id` of `object.name(args)` where `object` is
    /// a number or a `boolean`: `toString` gives its text, and `toFixed`
    /// the text of a number with so many digits after the point. `None`
    /// when `object` is neither, with it checked.
    pub(super) fn text_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (object, name): (ExprId, Name),
        args: &[Argument],
    ) -> Option<Type> {
        let found = self.exprs.get(&object).copied()?;
        let receiver = self.resolve(found);
        let is_number = matches!(
            receiver,
            Type::Number | Type::F32 | Type::Integer(_) | Type::Undecided(_)
        );
        if !is_number && receiver != Type::Boolean {
            return None;
        }
        let text = self.tree.text(name.symbol);
        match text {
            "toString" if !args.is_empty() => {
                for argument in args {
                    self.value(body, argument.value);
                }
                let span = self.tree.expr_span(args[0].value);
                return Some(self.unbuilt(span, "`toString` with the base to write a number in"));
            }
            "toString" => {
                // A whole number that nothing has decided is a `number`.
                if let Type::Undecided(_) = receiver {
                    self.fit(object, found, Type::Number);
                }
            }
            "toFixed" if is_number => {
                self.fit(object, found, Type::Number);
                self.library_arguments(body, id, name, &[Type::Number], 0, args);
            }
            "wrappingAdd" | "wrappingSub" | "wrappingMul" | "saturatingAdd" | "saturatingSub"
            | "checkedAdd" | "checkedSub" | "checkedMul"
                if is_number =>
            {
                return Some(self.integer_method_call(body, id, (object, found, name), args));
            }
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                let described = self.described(found);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("{described} has no method `{text}`"),
                    name.span,
                    format!("not a method of {described}"),
                ));
                return Some(Type::Error);
            }
        }
        Some(Type::String)
    }

    // low-level #integer-arithmetic
    fn integer_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (object, found, name): (ExprId, Type, Name),
        args: &[Argument],
    ) -> Type {
        let text = self.tree.text(name.symbol);
        let receiver = self.resolve(found);
        let Type::Integer(integer) = receiver else {
            for argument in args {
                self.value(body, argument.value);
            }
            let described = self.described(receiver);
            let diagnostic = Diagnostic::new(
                ErrorName::InvalidOperand,
                format!("`{text}` works on sized integers such as `u32`, and this is {described}"),
                self.tree.expr_span(object),
                format!("this is {described}"),
            )
            .with_help("name the size the number is in, as in `value as u32`".to_owned());
            self.diagnostics.push(diagnostic);
            return Type::Error;
        };
        let target = Type::Integer(integer);
        self.library_arguments(body, id, name, &[target], 0, args);
        if text.starts_with("checked") {
            self.optional(target)
        } else {
            target
        }
    }
}
