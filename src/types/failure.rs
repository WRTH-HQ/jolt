//! Results: the type `Result<T, E>`, `Ok` and `Err`, which make one, and
//! `try` and `catch`, which deal with one that holds an error.
// errors

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::source::Span;
use crate::syntax::{self, Argument, CatchHandler, Expr, ExprId, FunctionId, TypeId};

use super::checker::{Body, Checker};
use super::object::{Always, Field, Taker};
use super::ty::Type;

/// What a `Result<T, E>` is made of. It is a union of two objects that the
/// field `ok` tells apart.
// errors #keeping-a-result-for-later
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    /// The type of the object that holds a value: `{ ok: true, value: T }`.
    pub ok: Type,
    /// The type of the object that holds an error:
    /// `{ ok: false, error: E }`.
    pub err: Type,
    /// The `T`. It is `void` for a result that holds no value.
    pub value: Type,
    /// The `E`.
    pub error: Type,
}

/// Every `Result` type of a program, by the union it is.
#[derive(Debug, Default)]
pub struct Outcomes {
    by_type: HashMap<Type, Outcome>,
}

impl Outcomes {
    pub(super) fn of(&self, ty: Type) -> Option<Outcome> {
        self.by_type.get(&ty).copied()
    }
}

impl Checker<'_> {
    /// The type written `Result<T, E>`, where `id` is all of it.
    pub(super) fn result_type(&mut self, id: TypeId) -> Type {
        let syntax::Type::Name { args, .. } = self.tree.ty(id) else {
            unreachable!("a `Result` type is written with its name");
        };
        let span = self.tree.type_span(id);
        let [value, error] = args[..] else {
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeArguments,
                    "`Result` takes two type arguments".to_owned(),
                    span,
                    "what it holds when the call worked, and the error when it did not".to_owned(),
                )
                .with_help(
                    "write both, as in `Result<number, string>` or `Result<void, string>`"
                        .to_owned(),
                ),
            );
            return Type::Error;
        };
        let value = self.written_type(value);
        let error = match self.written_type(error) {
            Type::Void => self.no_value_type(self.tree.type_span(error)),
            error => error,
        };
        if value == Type::Error || error == Type::Error {
            return Type::Error;
        }
        self.result_made_of(value, error, span.start)
    }

    /// The `Result` type that holds a `value` when a call worked and an
    /// `error` when it did not. `at` is where it is first written.
    pub(super) fn result_made_of(&mut self, value: Type, error: Type, at: u32) -> Type {
        let tree = self.tree;
        let told = |holds: bool| Field {
            name: tree.result_field("ok"),
            ty: Type::Boolean,
            readonly: false,
            always: Some(Always::Boolean(holds)),
        };
        let held = |name: &str, ty: Type| Field {
            name: tree.result_field(name),
            ty,
            readonly: false,
            always: None,
        };
        let mut ok = vec![told(true)];
        if value != Type::Void {
            ok.push(held("value", value));
        }
        let ok = Type::Object(self.objects.listed(ok, at));
        let err = vec![told(false), held("error", error)];
        let err = Type::Object(self.objects.listed(err, at));
        let told_by = Some(tree.result_field("ok"));
        let ty = Type::Union(self.unions.intern(vec![ok, err], told_by));
        let outcome = Outcome {
            ok,
            err,
            value,
            error,
        };
        self.outcomes.by_type.insert(ty, outcome);
        ty
    }

    /// What the `Result` type `ty` is made of, when it is one.
    pub(super) fn outcome(&self, ty: Type) -> Option<Outcome> {
        self.outcomes.of(self.resolve(ty))
    }

    /// The type of the call `id` when it is `Ok(...)` or `Err(...)`, where
    /// the place it goes to takes an `expected`. `None` for any other
    /// call.
    // errors #returning-a-result
    pub(super) fn outcome_made(
        &mut self,
        body: &mut Body,
        id: ExprId,
        expected: Option<Type>,
    ) -> Option<Type> {
        let Expr::Call { callee, args, .. } = self.tree.expr(id) else {
            return None;
        };
        let word = self.names.library_called(self.tree, *callee)?;
        let holds_value = match word {
            "Ok" => true,
            "Err" => false,
            _ => return None,
        };
        let span = self.tree.expr_span(id);
        let callee_span = self.tree.expr_span(*callee);
        let Some(outcome) = expected.and_then(|expected| self.outcome(expected)) else {
            for argument in args {
                self.value(body, argument.value);
            }
            // The type it goes to has an error of its own.
            if expected.is_some_and(|expected| self.resolve(expected) == Type::Error) {
                return Some(Type::Error);
            }
            let other = if holds_value { "error" } else { "value" };
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::ResultTypeNeeded,
                    format!("the type of this `Result` is not known: `{word}` says nothing of its {other}"),
                    span,
                    "nothing here says which `Result` this is".to_owned(),
                )
                .with_help(
                    "write the type where the result goes: the result type of the function, or \
                     the type of the variable, as in `const r: Result<number, string> = ...`"
                        .to_owned(),
                ),
            );
            return Some(Type::Error);
        };
        let (taken, made) = if holds_value {
            (outcome.value, outcome.ok)
        } else {
            (outcome.error, outcome.err)
        };
        self.outcome_arguments(body, (word, callee_span), span, taken, args);
        Some(made)
    }

    /// Checks `args`, what `Ok` or `Err` is passed where the result holds
    /// a `taken` on that side.
    fn outcome_arguments(
        &mut self,
        body: &mut Body,
        (word, callee): (&str, Span),
        span: Span,
        taken: Type,
        args: &[Argument],
    ) {
        match (taken, args) {
            (Type::Void, []) => {}
            (Type::Void, [first, ..]) => {
                self.value(body, first.value);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::WrongArgumentCount,
                        format!("`{word}` takes no value here, and 1 is given"),
                        self.tree.expr_span(first.value),
                        "this `Result` holds nothing when the call worked".to_owned(),
                    )
                    .with_help(format!("write `{word}()`")),
                );
            }
            (_, [value]) if !value.spread => {
                let fits = self.expect(body, value.value, taken, |described| {
                    (callee, format!("this `Result` holds {described} here"))
                });
                if fits {
                    self.takes(value.value, taken, Taker::Place);
                }
            }
            (_, _) => {
                for argument in args {
                    self.value(body, argument.value);
                }
                let described = self.described(taken);
                let given = match args.len() {
                    0 => "none is given".to_owned(),
                    given => format!("{given} are given"),
                };
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::WrongArgumentCount,
                    format!("`{word}` takes 1 value, and {given}"),
                    Span::new(span.end.saturating_sub(1), span.end),
                    format!("this `Result` holds {described} here"),
                ));
            }
        }
    }

    /// The type of `try operand`, the expression `id`: what the result
    /// holds when the call worked. When it did not, the function returns
    /// the error.
    // errors #try-pass-the-error-up
    pub(super) fn tried(&mut self, body: &mut Body, id: ExprId, operand: ExprId) -> Type {
        let start = self.tree.expr_span(id).start;
        let keyword = Span::new(start, start + "try".len() as u32);
        let found = self.expr(body, operand);
        let operand_span = self.tree.expr_span(operand);
        let Some(outcome) = self.outcome(found) else {
            if self.is_promised_result(found) {
                self.result_not_awaited("try", "passes on", operand, found);
            } else if self.resolve(found) != Type::Error {
                let described = self.described(found);
                let edit = Edit {
                    span: Span::new(start, operand_span.start),
                    replacement: String::new(),
                };
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::InvalidOperand,
                        format!("`try` passes on the error of a `Result`, and this is {described}"),
                        operand_span,
                        format!("this is {described}, which cannot fail"),
                    )
                    .with_fix("remove the `try`".to_owned(), vec![edit]),
                );
            }
            return Type::Error;
        };
        let name = match body.function {
            Some(function) => self.function_name(function),
            None => "the module".to_owned(),
        };
        let returned = body.result.and_then(|result| self.outcome(result));
        let Some(returned) = returned else {
            let failing = self.type_text(outcome.error);
            let is_async = body
                .function
                .is_some_and(|function| self.tree.function(function).is_async);
            let written = if is_async {
                format!("Promise<Result<..., {failing}>>")
            } else {
                format!("Result<..., {failing}>")
            };
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TryOutsideResult,
                    format!("`try` is used in {name}, which does not return a `Result`"),
                    keyword,
                    "the error has nowhere to go from here".to_owned(),
                )
                .with_help(format!(
                    "write `{written}` as the result type of {name}, or deal with the error here \
                     with `catch`"
                )),
            );
            return outcome.value;
        };
        if !self.error_fits(outcome.error, returned.error) {
            let (found, taken) = (
                self.described(outcome.error),
                self.described(returned.error),
            );
            let mut diagnostic = Diagnostic::new(
                ErrorName::TypeMismatch,
                format!(
                    "this call fails with {found}, and {name} returns an error that is {taken}"
                ),
                operand_span,
                format!("`try` would return {found} from {name}"),
            );
            if let Some(source) = body.result_source {
                diagnostic =
                    diagnostic.with_secondary(source, format!("the error of {name} is {taken}"));
            }
            let failing = self.type_text(outcome.error);
            self.diagnostics.push(diagnostic.with_help(format!(
                "add `{failing}` to the error type of {name}, or deal with the error here with \
                 `catch`"
            )));
        }
        self.tried.insert(id, (outcome.error, returned.error));
        outcome.value
    }

    /// Whether a `found` is a promise of a `Result`.
    fn is_promised_result(&self, found: Type) -> bool {
        match self.resolve(found) {
            Type::Promise(promise) => self.outcome(self.promises.awaited(promise)).is_some(),
            _ => false,
        }
    }

    /// Reports `operand`, a promise of a `Result` that `word` is written
    /// with: the task has to be waited for before its result is there.
    // errors #try-pass-the-error-up
    fn result_not_awaited(&mut self, word: &str, does: &str, operand: ExprId, found: Type) {
        let described = self.described(found);
        let span = self.tree.expr_span(operand);
        let edit = Edit {
            span: Span::new(span.start, span.start),
            replacement: "await ".to_owned(),
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::InvalidOperand,
                format!("`{word}` {does} the error of a `Result`, and this is {described}"),
                span,
                "the `Result` is there once this is awaited".to_owned(),
            )
            .with_fix("wait for it first".to_owned(), vec![edit]),
        );
    }

    /// Whether an error of type `found` can be returned as one of type
    /// `expected`: it is that type, or one of the types of that union.
    // errors #try-pass-the-error-up
    fn error_fits(&self, found: Type, expected: Type) -> bool {
        let (found, expected) = (self.resolve(found), self.resolve(expected));
        match (found, expected) {
            _ if found == expected => true,
            (Type::Union(part), Type::Union(whole)) => self.is_part_of_union(part, whole),
            (Type::StringSet(part), Type::StringSet(whole)) => self.is_part_of(part, whole),
            (_, Type::Union(whole)) => {
                let member = self.unions.member_for(whole, found);
                member.is_some_and(|member| self.error_fits(found, member))
            }
            _ => false,
        }
    }

    /// The type of `call catch handler`, the expression `id`: what the
    /// result holds when the call worked, which the handler stands in
    /// for when it did not.
    // errors #catch-deal-with-it-here
    pub(super) fn caught(
        &mut self,
        body: &mut Body,
        id: ExprId,
        call: ExprId,
        handler: &CatchHandler,
    ) -> Type {
        let found = self.expr(body, call);
        let call_span = self.tree.expr_span(call);
        let outcome = self.outcome(found);
        if self.is_promised_result(found) {
            self.result_not_awaited("catch", "deals with", call, found);
        } else if outcome.is_none() && self.resolve(found) != Type::Error {
            let described = self.described(found);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::InvalidOperand,
                format!("`catch` deals with the error of a `Result`, and this is {described}"),
                call_span,
                format!("this is {described}, which cannot fail"),
            ));
        }
        let before = body.known.clone();
        let mut carries_on = true;
        match handler {
            CatchHandler::Fallback(value) if self.is_panic(*value) => {
                self.expr(body, *value);
            }
            CatchHandler::Fallback(value) => match outcome.map(|outcome| outcome.value) {
                Some(Type::Void) => {
                    self.value(body, *value);
                    self.diagnostics.push(
                        Diagnostic::new(
                            ErrorName::TypeMismatch,
                            "this call gives nothing when it works, so there is nothing to fall \
                             back to"
                                .to_owned(),
                            self.tree.expr_span(*value),
                            "this value has nowhere to go".to_owned(),
                        )
                        .with_help("to carry on after a failure, write `catch {}`".to_owned()),
                    );
                }
                Some(taken) => {
                    let fits = self.expect(body, *value, taken, |described| {
                        (
                            call_span,
                            format!("this call gives {described} when it works"),
                        )
                    });
                    if fits {
                        self.takes(*value, taken, Taker::Place);
                    }
                }
                None => {
                    self.value(body, *value);
                }
            },
            CatchHandler::Block { body: block, .. } => {
                if let (Some(error), Some(outcome)) = (self.names.caught(id), outcome) {
                    self.variables.insert(error, outcome.error);
                }
                carries_on = self.stmt(body, *block);
                let gives_value = outcome.is_some_and(|outcome| outcome.value != Type::Void);
                if carries_on && gives_value {
                    let end = self.tree.stmt_span(*block).end;
                    self.diagnostics.push(
                        Diagnostic::new(
                            ErrorName::MissingReturn,
                            "this `catch` block can end without leaving, and the call has no \
                             value then"
                                .to_owned(),
                            Span::new(end.saturating_sub(1), end),
                            "the code after the `catch` would run with no value".to_owned(),
                        )
                        .with_help(
                            "end the block with `return`, `break`, `continue` or `panic(...)`, or \
                             give a value to fall back to, as in `catch 0`"
                                .to_owned(),
                        ),
                    );
                }
            }
            CatchHandler::Arrow(function) => {
                if let Some(outcome) = outcome {
                    self.handler_called(body, id, *function, outcome);
                }
            }
        }
        // What the handler showed holds only where the call failed.
        body.known = if carries_on {
            before
                .into_iter()
                .filter(|fact| body.known.contains(fact))
                .collect()
        } else {
            before
        };
        outcome.map_or(Type::Error, |outcome| outcome.value)
    }

    /// Checks `function`, the arrow written after the `catch` that ends
    /// `id`: it is called with the error, and what it returns is what the
    /// `catch` falls back to. Its one parameter is a name with no type,
    /// and its result is not written.
    // errors #catch-deal-with-it-here
    fn handler_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        function: FunctionId,
        outcome: Outcome,
    ) {
        self.contextual.insert(function, vec![outcome.error]);
        if outcome.value != Type::Void {
            let Expr::Catch { call, .. } = self.tree.expr(id) else {
                unreachable!("a handler is written after a `catch`");
            };
            let by = self.tree.expr_span(*call);
            self.result_wanted(function, outcome.value, by);
        }
        self.closure_checked(body, function);
        self.handler_ran(body, id, function);
    }

    /// Whether `id` is a call of `panic`, which stops the program.
    pub(super) fn is_panic(&self, id: ExprId) -> bool {
        self.names.is_panic(self.tree, id)
    }

    /// Checks `panic(args)`, the call `id`: it takes the message to stop
    /// with.
    // errors #errors-and-bugs-are-different-things
    pub(super) fn panic_called(&mut self, body: &mut Body, id: ExprId, args: &[Argument]) -> Type {
        let span = self.tree.expr_span(id);
        match args {
            [message] if !message.spread => {
                self.expect(body, message.value, Type::String, |described| {
                    (span, format!("`panic` stops the program with {described}"))
                });
            }
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                let given = match args.len() {
                    0 => "none is given".to_owned(),
                    given => format!("{given} are given"),
                };
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::WrongArgumentCount,
                    format!("`panic` takes 1 argument, and {given}"),
                    Span::new(span.end.saturating_sub(1), span.end),
                    "the message to stop with goes here".to_owned(),
                ));
            }
        }
        Type::Void
    }

    /// Reports the statement `id` when its value is a `Result`: nothing
    /// looks at whether the call failed.
    // errors #a-result-cannot-be-ignored
    pub(super) fn unused_result(&mut self, id: ExprId, ty: Type) {
        if self.outcome(ty).is_none() {
            return;
        }
        let span = self.tree.expr_span(id);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::UnusedResult,
                "this can fail, and nothing looks at whether it did".to_owned(),
                span,
                "the `Result` is dropped here".to_owned(),
            )
            .with_help(
                "pass the error on with `try` in front, or deal with it with `catch` after, as \
                 in `catch {}`"
                    .to_owned(),
            ),
        );
    }
}
