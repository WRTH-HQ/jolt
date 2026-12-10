//! `Math`: the functions it has for numbers, and the numbers `Math` and
//! `Number` hold under a name.
// types #numbers

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::library;
use crate::syntax::{Argument, ExprId, Name};

use super::checker::{Body, Checker};
use super::ty::Type;

impl Checker<'_> {
    /// The type of `object.name`, where `object` is `Math` or `Number`:
    /// a number it holds under that name.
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

    /// The type of the call `id` of `Math.name(args)`.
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
}
