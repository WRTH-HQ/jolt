//! Lock-free inline atomic values (`Atomic<T>`) from `"std/mem"`.
// low-level #atomics

use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{self, Argument, ExprId, Name, TypeId};

use super::checker::{Body, Checker};
use super::ty::{Atomic, Type};

impl Checker<'_> {
    pub(super) fn atomic_of(&mut self, inner: Type) -> Type {
        let inner = self.resolve(inner);
        if inner == Type::Error {
            return Type::Error;
        }
        if let Some(index) = self.atomics.iter().position(|&ty| ty == inner) {
            return Type::Atomic(Atomic::new(index));
        }
        let atomic = Atomic::new(self.atomics.len());
        self.atomics.push(inner);
        Type::Atomic(atomic)
    }

    pub(super) fn atomic_inner(&self, atomic: Atomic) -> Type {
        self.atomics[atomic.index()]
    }

    fn is_atomic_element(&self, ty: Type) -> bool {
        matches!(
            self.resolve(ty),
            Type::Integer(_) | Type::Boolean | Type::Error
        )
    }

    fn reject_atomic_inner(&mut self, ty: Type, span: Span) -> Type {
        let described = self.described(ty);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::InvalidOperand,
                format!("`Atomic` cannot hold {described}"),
                span,
                "not an integer or `boolean`".to_owned(),
            )
            .with_help(
                "`Atomic<T>` supports integers (`i8`–`i64`, `u8`–`u64`, `isize`, `usize`) and \
                 `boolean`"
                    .to_owned(),
            ),
        );
        Type::Error
    }

    pub(super) fn atomic_type(&mut self, id: TypeId) -> Type {
        let span = self.tree.type_span(id);
        let syntax::Type::Name { args, .. } = self.tree.ty(id) else {
            unreachable!("an atomic type is written as a name");
        };
        let [arg] = args[..] else {
            let count = args.len();
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeArguments,
                format!("`Atomic` takes 1 type argument, and {count} given"),
                span,
                "write the element type, as in `Atomic<u64>`".to_owned(),
            ));
            return Type::Error;
        };
        let inner = self.written_type(arg);
        if !self.is_atomic_element(inner) {
            return self.reject_atomic_inner(inner, self.tree.type_span(arg));
        }
        self.atomic_of(inner)
    }

    pub(super) fn atomic_made(
        &mut self,
        body: &mut Body,
        id: ExprId,
        type_args: &[TypeId],
        args: &[Argument],
        expected: Option<Type>,
    ) -> Type {
        let span = self.tree.expr_span(id);
        let inner = match type_args {
            [arg] => {
                let ty = self.written_type(*arg);
                if !self.is_atomic_element(ty) {
                    for argument in args {
                        self.value(body, argument.value);
                    }
                    return self.reject_atomic_inner(ty, self.tree.type_span(*arg));
                }
                ty
            }
            [] => match expected.map(|ty| self.resolve(ty)) {
                Some(Type::Atomic(atomic)) => self.atomic_inner(atomic),
                _ => {
                    for argument in args {
                        self.value(body, argument.value);
                    }
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::TypeArguments,
                        "`new Atomic(...)` needs a type argument".to_owned(),
                        span,
                        "write the element type, as in `new Atomic<u64>(0)`".to_owned(),
                    ));
                    return Type::Error;
                }
            },
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::TypeArguments,
                    format!(
                        "`Atomic` takes 1 type argument, and {} given",
                        type_args.len()
                    ),
                    span,
                    "write the element type, as in `new Atomic<u64>(0)`".to_owned(),
                ));
                return Type::Error;
            }
        };
        if args.len() != 1 || args[0].spread {
            for argument in args {
                self.value(body, argument.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`new Atomic` takes 1 argument, and {} given", args.len()),
                span,
                "pass the initial value".to_owned(),
            ));
            return Type::Error;
        }
        let arg = args[0].value;
        let found = self.value_for(body, arg, Some(inner));
        if found != Type::Error && !self.fit(arg, found, inner) {
            let expected_text = self.described(inner);
            let found_text = self.described(found);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("expected {expected_text}, found {found_text}"),
                self.tree.expr_span(arg),
                format!("this is {found_text}"),
            ));
        }
        self.atomic_of(inner)
    }

    pub(super) fn atomic_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (object, name): (ExprId, Name),
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Option<Type> {
        let found = self.exprs.get(&object).copied()?;
        let Type::Atomic(atomic) = self.resolve(found) else {
            return None;
        };
        let inner = self.atomic_inner(atomic);
        let text = self.tree.text(name.symbol);
        if let Some(&first) = type_args.first() {
            self.takes_no_type_arguments(text, &[first]);
        }
        match text {
            "load" => {
                self.library_arguments(body, id, name, &[], 0, args);
                Some(inner)
            }
            "store" => {
                self.library_arguments(body, id, name, &[inner], 0, args);
                Some(Type::Void)
            }
            "exchange" => {
                self.library_arguments(body, id, name, &[inner], 0, args);
                Some(inner)
            }
            "compareExchange" => {
                self.library_arguments(body, id, name, &[inner, inner], 0, args);
                Some(Type::Boolean)
            }
            "add" | "sub" | "and" | "or" | "xor" => {
                if !matches!(inner, Type::Integer(_) | Type::Error) {
                    for argument in args {
                        self.value(body, argument.value);
                    }
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::InvalidOperand,
                        format!("`{text}` is only available on integer `Atomic<T>`"),
                        name.span,
                        format!("not supported on `Atomic<{}>`", self.type_text(inner)),
                    ));
                    return Some(Type::Error);
                }
                self.library_arguments(body, id, name, &[inner], 0, args);
                Some(inner)
            }
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                let hint = if matches!(inner, Type::Integer(_)) {
                    "an integer `Atomic` has `load`, `store`, `exchange`, `compareExchange`, \
                     `add`, `sub`, `and`, `or`, and `xor`"
                } else {
                    "`Atomic<boolean>` has `load`, `store`, `exchange`, and `compareExchange`"
                };
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("an `Atomic` has no method `{text}`"),
                    name.span,
                    hint.to_owned(),
                ));
                Some(Type::Error)
            }
        }
    }
}
