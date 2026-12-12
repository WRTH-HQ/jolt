//! `Math`: the functions it has for numbers, and the numbers `Math` and
//! `Number` hold under a name.
// types #numbers

use crate::names::Builtin;
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::library;
use jolt_syntax::syntax::{Argument, ExprId, Name};

use super::checker::{Body, Checker};
use super::ty::Type;

impl Checker<'_> {
    pub(super) fn library_number(&mut self, object: &str, name: Name) -> Type {
        let text = self.tree.text(name.symbol);
        if library::member(object, text).is_some() {
            return Type::Number;
        }
        let diagnostic = Diagnostic::new(
            ErrorName::UnknownMember,
            format!("`{object}` has no `{text}`"),
            name.span,
            format!("not a part of `{object}`"),
        );
        let diagnostic = match (object, text) {
            ("Math", "random") => diagnostic.with_help(
                "a random number comes from `std/random`: `import { random } from \
                 \"std/random\"`, then `random()` gives a `number` from 0 up to 1"
                    .to_owned(),
            ),
            _ => diagnostic,
        };
        self.diagnostics.push(diagnostic);
        Type::Error
    }

    pub(super) fn math_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Type {
        let text = self.tree.text(name.symbol);
        let number = Type::Number;
        let takes: &[Type] = match text {
            "floor" | "ceil" | "round" | "trunc" | "abs" | "sign" | "sqrt" | "cbrt" | "exp"
            | "log" | "log2" | "log10" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" => {
                &[number]
            }
            "pow" | "atan2" => &[number, number],
            "min" | "max" | "hypot" if args.is_empty() => {
                let span = self.tree.expr_span(id);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::WrongArgumentCount,
                    format!("`{text}` takes one number or more, and none is given"),
                    span,
                    "no number to work with".to_owned(),
                ));
                return number;
            }
            // Any count of numbers from one up.
            "min" | "max" | "hypot" => &[number].repeat(args.len()),
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                return self.library_number("Math", name);
            }
        };
        self.library_arguments(body, id, name, takes, 0, args);
        number
    }

    // low-level #integer-arithmetic
    pub(super) fn integer_math_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        builtin: Builtin,
        name: Name,
        args: &[Argument],
    ) -> Type {
        let text = self.tree.text(name.symbol);
        let allowed = match builtin {
            Builtin::Wrap | Builtin::Safe => matches!(text, "add" | "sub" | "mul"),
            Builtin::Clamp => matches!(text, "add" | "sub"),
            Builtin::Pointer
            | Builtin::Volatile
            | Builtin::Atomic
            | Builtin::Arena
            | Builtin::MemAlloc
            | Builtin::MemRealloc
            | Builtin::MemFree
            | Builtin::Asm
            | Builtin::SizeOf
            | Builtin::AlignOf => {
                unreachable!("std/mem calls are handled separately")
            }
        };
        if !allowed {
            for argument in args {
                self.value(body, argument.value);
            }
            let group = builtin.name();
            self.diagnostics.push(Diagnostic::new(
                ErrorName::UnknownMember,
                format!("`{group}` has no `{text}`"),
                name.span,
                format!("not a part of `{group}`"),
            ));
            return Type::Error;
        }
        let label = format!("{}.{text}", builtin.name());
        if args.len() != 2 || args.iter().any(|arg| arg.spread) {
            for argument in args {
                self.value(body, argument.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`{label}` takes 2 arguments, and {} given", args.len()),
                self.tree.expr_span(id),
                "expected 2 integers".to_owned(),
            ));
            return Type::Error;
        }
        let left_id = args[0].value;
        let right_id = args[1].value;
        let left_ty = self.value(body, left_id);
        let right_ty = self.value(body, right_id);
        let ty = self.bit_operator(&label, (left_id, left_ty), (right_id, right_ty));
        if ty == Type::Error {
            return Type::Error;
        }
        match builtin {
            Builtin::Safe => self.optional(ty),
            Builtin::Wrap | Builtin::Clamp => ty,
            Builtin::Pointer
            | Builtin::Volatile
            | Builtin::Atomic
            | Builtin::Arena
            | Builtin::MemAlloc
            | Builtin::MemRealloc
            | Builtin::MemFree
            | Builtin::Asm
            | Builtin::SizeOf
            | Builtin::AlignOf => {
                unreachable!("std/mem calls are handled separately")
            }
        }
    }
}
