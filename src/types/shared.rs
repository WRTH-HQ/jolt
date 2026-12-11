//! Shared objects: the types `Shared<T>` and `Weak<T>`, making a shared
//! object with `new`, and reaching it through `read` and `update`.
// concurrency #two-ways-for-tasks-to-exchange-data

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::flow::Effect;
use crate::source::Span;
use crate::syntax::{self, Argument, Expr, ExprId, FunctionId, Name, TypeId};

use super::checker::{Body, Checker};
use super::object::Taker;
use super::ty::{Shared, Type};

/// Every type of shared object in a program, each by the type of the
/// object.
#[derive(Debug, Default)]
pub struct Shareds {
    /// The object each holds, and a handle to it that may be `null`:
    /// what a weak handle gives.
    held: Vec<(Type, Type)>,
    by_held: HashMap<Type, Shared>,
}

impl Shareds {
    pub(super) fn held(&self, shared: Shared) -> Type {
        self.held[shared.index()].0
    }

    pub(super) fn or_null(&self, shared: Shared) -> Type {
        self.held[shared.index()].1
    }
}

/// A function that `read` or `update` of a shared object is passed.
#[derive(Debug, Clone, Copy)]
pub struct SharedCall {
    pub function: FunctionId,
    pub passed: ExprId,
    pub changes: bool,
}

impl Checker<'_> {
    /// Whether the expression `id`, which has been checked, is a handle
    /// to a shared object, or a weak one.
    pub(super) fn is_shared(&self, id: ExprId) -> bool {
        let found = self.exprs.get(&id).map(|&found| self.resolve(found));
        matches!(found, Some(Type::Shared(_) | Type::Weak(_)))
    }

    /// The type of a handle to a shared object of the type `held`,
    /// written at `at`. The object is one that is lent to a function.
    fn shared_of(&mut self, held: Type, at: Span) -> Type {
        let held = self.resolve(held);
        if held == Type::Error {
            return Type::Error;
        }
        if !matches!(held, Type::Object(_) | Type::Array(_)) {
            let found = self.described(held);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeArguments,
                    format!("a `Shared` holds an object or an array, and this is {found}"),
                    at,
                    format!("this is {found}"),
                )
                .with_help(
                    "put the value in an object, as in `new Shared({ count: 0 })`".to_owned(),
                ),
            );
            return Type::Error;
        }
        if self.has_cleanup(held) {
            return self.unbuilt(at, "a `Shared` of an object with a cleanup");
        }
        if let Some(&shared) = self.shareds.by_held.get(&held) {
            return Type::Shared(shared);
        }
        let shared = Shared::new(self.shareds.held.len());
        self.shareds.held.push((held, Type::Error));
        self.shareds.by_held.insert(held, shared);
        let or_null = self.optional(Type::Shared(shared));
        self.shareds.held[shared.index()].1 = or_null;
        Type::Shared(shared)
    }

    /// The type written `Shared<T>` or `Weak<T>`, where `id` is all of
    /// it.
    pub(super) fn shared_type(&mut self, id: TypeId, is_weak: bool) -> Type {
        let syntax::Type::Name { args, .. } = self.tree.ty(id) else {
            unreachable!("the type of a shared object is written with its name");
        };
        let name = if is_weak { "Weak" } else { "Shared" };
        let [held] = args[..] else {
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeArguments,
                    format!("`{name}` takes one type argument"),
                    self.tree.type_span(id),
                    "the type of the object that is shared".to_owned(),
                )
                .with_help(format!("write it, as in `{name}<Config>`")),
            );
            return Type::Error;
        };
        let at = self.tree.type_span(held);
        let held = self.written_type(held);
        match (self.shared_of(held, at), is_weak) {
            (Type::Shared(shared), true) => Type::Weak(shared),
            (shared, _) => shared,
        }
    }

    /// The type of `new Shared<T>(args)`, the expression `id`: a handle
    /// to the object it is passed, which moves into the shared block.
    pub(super) fn shared_made(
        &mut self,
        body: &mut Body,
        id: ExprId,
        type_args: &[TypeId],
        args: &[Argument],
        expected: Option<Type>,
    ) -> Type {
        let span = self.tree.expr_span(id);
        let [object] = args else {
            for argument in args {
                self.value(body, argument.value);
            }
            self.wrong_argument_count(span, ("Shared", None), args, 1..=1);
            return Type::Error;
        };
        let at = self.tree.expr_span(object.value);
        let held = match type_args {
            [written] => {
                let written_span = self.tree.type_span(*written);
                let held = self.written_type(*written);
                let fits = self.expect(body, object.value, held, |described| {
                    (written_span, format!("the `Shared` holds {described}"))
                });
                if !fits {
                    return Type::Error;
                }
                held
            }
            // The place the handle goes to says what it holds.
            _ => match expected.map(|expected| self.resolve(expected)) {
                Some(Type::Shared(wanted)) => {
                    let held = self.shareds.held(wanted);
                    let fits = self.expect(body, object.value, held, |described| {
                        (at, format!("the `Shared` holds {described}"))
                    });
                    if !fits {
                        return Type::Error;
                    }
                    held
                }
                _ => self.value(body, object.value),
            },
        };
        let shared = self.shared_of(held, at);
        if shared != Type::Error {
            self.takes(object.value, held, Taker::Place);
        }
        shared
    }

    /// The type of the call `id` of `object.name(args)` where `object`
    /// is a handle to a shared object, or a weak one. `None` when it is
    /// neither, with nothing checked.
    pub(super) fn shared_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (object, name): (ExprId, Name),
        callee: ExprId,
        args: &[Argument],
    ) -> Option<Type> {
        let found = self.exprs.get(&object).copied()?;
        let found = self.resolve(found);
        let span = self.tree.expr_span(id);
        let text = self.tree.text(name.symbol);
        if let (Type::Shared(shared), "read" | "update") = (found, text) {
            return Some(self.shared_reached(body, id, shared, (name, callee), args));
        }
        if !matches!(found, Type::Shared(_) | Type::Weak(_)) {
            return None;
        }
        if !args.is_empty() {
            self.wrong_argument_count(span, (text, None), args, 0..=0);
        }
        for argument in args {
            self.value(body, argument.value);
        }
        let result = match (found, text) {
            (Type::Shared(shared), "weak") => Type::Weak(shared),
            (Type::Weak(shared), "deref") => self.shareds.or_null(shared),
            _ => {
                let described = self.described(found);
                let has = match found {
                    Type::Shared(_) => "a `Shared` has `read`, `update` and `weak`",
                    _ => "a `Weak` has `deref`, which gives the `Shared` or `null`",
                };
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("{described} has no method `{text}`"),
                    name.span,
                    has.to_owned(),
                ));
                Type::Error
            }
        };
        self.effects.insert(callee, Effect::default());
        Some(result)
    }

    /// The type of `shared.read(args)` or `shared.update(args)`, the
    /// call `id`: what the function it is passed returns. The function
    /// is written in the call, and takes the shared object.
    fn shared_reached(
        &mut self,
        body: &mut Body,
        id: ExprId,
        shared: Shared,
        (name, callee): (Name, ExprId),
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        let text = self.tree.text(name.symbol);
        let [passed] = args else {
            for argument in args {
                self.value(body, argument.value);
            }
            self.wrong_argument_count(span, (text, None), args, 1..=1);
            return Type::Error;
        };
        let at = self.tree.expr_span(passed.value);
        let Expr::Function(function) = self.tree.expr(passed.value) else {
            self.value(body, passed.value);
            let what = format!("`{text}` with a function that is not written in the call");
            return self.unbuilt(at, &what);
        };
        let function = *function;
        let written = self.tree.function(function);
        if written.is_async {
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!("the function `{text}` is passed cannot wait, and this one is `async`"),
                    at,
                    "the object is locked while this function runs".to_owned(),
                )
                .with_help(
                    "copy what is needed out of the object, and `await` after the call".to_owned(),
                ),
            );
            return Type::Error;
        }
        if written.params.len() != 1 {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!(
                    "the function `{text}` is passed takes the shared object, and nothing else"
                ),
                at,
                format!("this takes {} values", written.params.len()),
            ));
            return Type::Error;
        }
        let held = self.shareds.held(shared);
        self.contextual.insert(function, vec![held]);
        self.closure_checked(body, function);
        let effect = Effect {
            runs: true,
            ..Effect::default()
        };
        self.effects.insert(callee, effect);
        self.shared_calls.push(SharedCall {
            function,
            passed: passed.value,
            changes: text == "update",
        });
        match self.result(function) {
            Some(result) => self.decided_result(result, None),
            None => self.result_type_needed(span, function),
        }
    }

    /// Reports each function passed to `read` or `update` that returns
    /// what it borrows of the shared object: nothing borrowed leaves the
    /// lock. Whether a function returns a borrow is known once its body
    /// is checked.
    pub(super) fn shared_results_owned(&mut self) {
        for call in 0..self.shared_calls.len() {
            let SharedCall {
                function, passed, ..
            } = self.shared_calls[call];
            let Some(&Some(returned)) = self.borrowed_results.get(&function) else {
                continue;
            };
            let _ = passed;
            let span = self.tree.expr_span(returned);
            let end = Span::new(span.end, span.end);
            let copy = crate::diagnostic::Edit {
                span: end,
                replacement: ".clone()".to_owned(),
            };
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::MovedOutOfBorrow,
                    "this is borrowed from the shared object, and a borrow cannot leave the lock"
                        .to_owned(),
                    span,
                    "it would be reached after the lock is given back".to_owned(),
                )
                .with_fix(
                    "return a copy of it, which the caller owns".to_owned(),
                    vec![copy],
                ),
            );
        }
    }
}
