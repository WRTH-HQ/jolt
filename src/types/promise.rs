//! Promises: `Promise<T>`, the `async` functions and the `spawn` whose
//! calls give one, and `await`, which waits for one.
// concurrency #starting-tasks

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::names::{Definition, GlobalType, TypeDefinition};
use crate::source::Span;
use crate::syntax::{self, Argument, Expr, ExprId, FunctionId, TypeId};

use super::checker::{Body, Checker};
use super::ty::{Promise, Type};

/// Every promise type of a program, each by the type its task gives.
#[derive(Debug, Default)]
pub struct Promises {
    awaited: Vec<Type>,
    by_awaited: HashMap<Type, Promise>,
}

impl Promises {
    fn of(&mut self, awaited: Type) -> Promise {
        if let Some(&promise) = self.by_awaited.get(&awaited) {
            return promise;
        }
        let promise = Promise::new(self.awaited.len());
        self.awaited.push(awaited);
        self.by_awaited.insert(awaited, promise);
        promise
    }

    pub(super) fn awaited(&self, promise: Promise) -> Type {
        self.awaited[promise.index()]
    }
}

impl Checker<'_> {
    /// The type of a promise whose task gives an `awaited`.
    fn promise(&mut self, awaited: Type) -> Type {
        match self.resolve(awaited) {
            Type::Error => Type::Error,
            awaited => Type::Promise(self.promises.of(awaited)),
        }
    }

    /// Whether a value of the type `ty` is a promise or holds one: a
    /// promise, one that may be `null`, or an array of either.
    pub(super) fn holds_promise(&self, ty: Type) -> bool {
        match self.resolve(ty) {
            Type::Promise(_) => true,
            Type::Optional(optional) => self.holds_promise(self.optionals.inner(optional)),
            Type::Array(array) => self.holds_promise(self.arrays.element(array)),
            _ => false,
        }
    }

    /// Whether `id` is written `Promise<...>`.
    pub(super) fn is_written_promise(&self, id: TypeId) -> bool {
        let syntax::Type::Name { path, .. } = self.tree.ty(id) else {
            return false;
        };
        let [name] = path[..] else {
            return false;
        };
        let is_library =
            self.names.type_definition(id) == Some(TypeDefinition::Global(GlobalType::Library));
        is_library && self.tree.text(name.symbol) == "Promise"
    }

    /// The type written as `Promise<T>`, where `id` is all of it.
    pub(super) fn promise_type(&mut self, id: TypeId) -> Type {
        let syntax::Type::Name { args, .. } = self.tree.ty(id) else {
            unreachable!("a promise type is written with its name");
        };
        let [awaited] = &args[..] else {
            let span = match (args.first(), args.last()) {
                (Some(&first), Some(&last)) => {
                    self.tree.type_span(first).to(self.tree.type_span(last))
                }
                _ => self.tree.type_span(id),
            };
            let label = if args.is_empty() {
                "the type that the task gives is missing"
            } else {
                "a task gives one value"
            };
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeArguments,
                    "`Promise` takes one type argument".to_owned(),
                    span,
                    label.to_owned(),
                )
                .with_help(
                    "write what the task gives, as in `Promise<number>` or `Promise<void>`"
                        .to_owned(),
                ),
            );
            return Type::Error;
        };
        let awaited = self.written_type(*awaited);
        self.promise(awaited)
    }

    /// What a `return` in the body of `function` gives, where a call of
    /// the function gives a `result`: for an `async` function, what its
    /// promise is waited for.
    pub(super) fn returned_in(&self, function: FunctionId, result: Type) -> Type {
        if !self.tree.function(function).is_async {
            return result;
        }
        match self.resolve(result) {
            Type::Promise(promise) => self.promises.awaited(promise),
            _ => Type::Error,
        }
    }

    /// What a call of `function` gives, where a `return` in its body
    /// gives a `returned`: for an `async` function, a promise of it.
    pub(super) fn given_by_call(&mut self, function: FunctionId, returned: Type) -> Type {
        if self.tree.function(function).is_async {
            self.promise(returned)
        } else {
            returned
        }
    }

    /// The type of `value`, a `found`, as the first `return` of `function`
    /// gives it where no result type is written. A promise that an
    /// `async` function returns is an error: its task gives a value, and
    /// a promise is still to be waited for.
    pub(super) fn returned_by_task(
        &mut self,
        function: FunctionId,
        value: ExprId,
        found: Type,
    ) -> Type {
        let is_promise = matches!(self.resolve(found), Type::Promise(_));
        if !is_promise || !self.tree.function(function).is_async {
            return found;
        }
        let name = self.function_name(function);
        let described = self.described(found);
        let span = self.tree.expr_span(value);
        let edit = Edit {
            span: Span::new(span.start, span.start),
            replacement: "await ".to_owned(),
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::TypeMismatch,
                format!(
                    "{name} is `async`, so it returns what its task gives, and this is {described}"
                ),
                span,
                "a promise is still to be waited for".to_owned(),
            )
            .with_fix(
                "to return what that task gives, write `await`".to_owned(),
                vec![edit],
            ),
        );
        Type::Error
    }

    /// The result type that `function`, which is `async`, is written
    /// with as `written`, with an error when that is no promise.
    pub(super) fn async_result(&mut self, function: FunctionId, written: TypeId) -> Type {
        let result = self.place_type(written);
        if matches!(result, Type::Promise(_) | Type::Error) {
            return result;
        }
        let name = self.function_name(function);
        let span = self.tree.type_span(written);
        let wrapped = format!("Promise<{}>", self.type_text(result));
        let edit = Edit {
            span,
            replacement: wrapped.clone(),
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::TypeMismatch,
                format!(
                    "{name} is `async`, so a call of it gives a `Promise`, and its result is written as {}",
                    self.described(result)
                ),
                span,
                "this is what the task gives, not what the call gives".to_owned(),
            )
            .with_fix(format!("write `{wrapped}`"), vec![edit]),
        );
        Type::Error
    }

    /// The type `await operand` gives, where `id` is all of it.
    pub(super) fn awaited(&mut self, body: &mut Body, id: ExprId, operand: ExprId) -> Type {
        let start = self.tree.expr_span(id).start;
        let keyword = Span::new(start, start + "await".len() as u32);
        self.await_in_async(body, keyword);
        if let Expr::Call { .. } = self.tree.expr(operand) {
            self.awaited_calls.insert(operand);
        }
        let found = self.expr(body, operand);
        let found = self.resolve(found);
        match found {
            Type::Promise(promise) => self.promises.awaited(promise),
            Type::Error => Type::Error,
            found => {
                let described = self.described(found);
                let operand = self.tree.expr_span(operand);
                let diagnostic = Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!("`await` waits for a `Promise`, and this is {described}"),
                    operand,
                    format!("this is {described}"),
                );
                // types #optional
                let may_be_promise = matches!(self.without_null(found), Type::Promise(_));
                let diagnostic = if may_be_promise {
                    diagnostic.with_help("check it against `null` first".to_owned())
                } else {
                    let edit = Edit {
                        span: Span::new(start, operand.start),
                        replacement: String::new(),
                    };
                    diagnostic.with_fix("remove the `await`".to_owned(), vec![edit])
                };
                self.diagnostics.push(diagnostic);
                Type::Error
            }
        }
    }

    /// Reports an `await`, whose keyword is at `keyword`, that stands
    /// outside every `async` function.
    fn await_in_async(&mut self, body: &Body, keyword: Span) {
        let label = "only an `async` function can wait for a task".to_owned();
        let Some(function) = body.function else {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::AwaitOutsideAsync,
                "`await` is used outside every function".to_owned(),
                keyword,
                label,
            ));
            return;
        };
        let written = self.tree.function(function);
        if written.is_async {
            return;
        }
        let name = self.function_name(function);
        let mut diagnostic = Diagnostic::new(
            ErrorName::AwaitOutsideAsync,
            format!("`await` is used in {name}, which is not `async`"),
            keyword,
            label,
        );
        if let Some(declared) = written.name {
            diagnostic = diagnostic
                .with_secondary(declared.span, format!("{name} is declared with no `async`"))
                .with_help(format!(
                    "write `async function {}`",
                    self.tree.text(declared.symbol)
                ));
        }
        self.diagnostics.push(diagnostic);
    }

    /// Reports the statement `id`, which stands in the function `inside`,
    /// when its value is a promise: nothing waits for the task or keeps
    /// it.
    // concurrency #tasks-cannot-outlive-their-owner
    pub(super) fn unused_promise(&mut self, inside: Option<FunctionId>, id: ExprId, ty: Type) {
        if !matches!(self.resolve(ty), Type::Promise(_)) {
            return;
        }
        let span = self.tree.expr_span(id);
        let diagnostic = Diagnostic::new(
            ErrorName::UnusedPromise,
            "this promise is not used, so its task would be cancelled where it starts".to_owned(),
            span,
            "nothing waits for this task or keeps it".to_owned(),
        );
        let in_async = inside.is_some_and(|function| self.tree.function(function).is_async);
        let is_call = matches!(self.tree.expr(id), Expr::Call { .. });
        let diagnostic = if in_async && is_call {
            let edit = Edit {
                span: Span::new(span.start, span.start),
                replacement: "await ".to_owned(),
            };
            diagnostic.with_fix("to wait for the task, write `await`".to_owned(), vec![edit])
        } else {
            diagnostic.with_help(
                "`await` it in an `async` function, or keep the promise in a variable".to_owned(),
            )
        };
        self.diagnostics.push(diagnostic);
    }

    /// Reports each function and each view that the call `id` passes to
    /// `function`, where the call starts a task that no `await` waits
    /// for there: the task would keep it, and both are only lent.
    /// `params` are the types of the parameters.
    // concurrency #A
    pub(super) fn borrows_kept_by_task(
        &mut self,
        id: ExprId,
        callee: ExprId,
        function: FunctionId,
        args: &[Argument],
        params: &[Type],
    ) {
        if !self.tree.function(function).is_async || self.awaited_calls.contains(&id) {
            return;
        }
        for (argument, &param) in args.iter().zip(params) {
            let span = self.tree.expr_span(argument.value);
            if let Type::Function(_) = self.resolve(param) {
                self.unbuilt(
                    span,
                    "passing a function to a task that no `await` waits for",
                );
            }
            let passed = self.exprs.get(&argument.value).copied();
            if let Some(Type::View(..)) = passed.map(|passed| self.resolve(passed)) {
                self.view_kept_by_task(span, self.tree.expr_span(callee));
            }
        }
    }

    /// Reports the view at `span`, passed by the call of `callee` to a
    /// task that goes on without its caller.
    // types #a-part-of-an-array-is-a-view
    fn view_kept_by_task(&mut self, span: Span, callee: Span) {
        let copy = Edit {
            span: Span::new(span.end, span.end),
            replacement: ".clone()".to_owned(),
        };
        let help = "`.clone()` gives the task an array of the same elements to keep, and \
                    with `await` before the call the task borrows the view";
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::MovedOutOfBorrow,
                "a view borrows the array it is a part of, and cannot move into a task".to_owned(),
                span,
                "the task would keep this view".to_owned(),
            )
            .with_secondary(
                callee,
                "no `await` stands before this call, so its task keeps what it is passed"
                    .to_owned(),
            )
            .with_fix(help.to_owned(), vec![copy]),
        );
    }

    /// The type of `spawn(args)`, the call `id`: a promise of what the
    /// function it is passed gives. The function takes nothing, and what
    /// it uses of the code around it is what the task works with.
    pub(super) fn spawned(&mut self, body: &mut Body, id: ExprId, args: &[Argument]) -> Type {
        let span = self.tree.expr_span(id);
        let [argument] = args else {
            self.spawn_takes_one(span, args);
            return Type::Error;
        };
        let value = argument.value;
        if argument.spread {
            return self.unbuilt(self.tree.expr_span(value), "arguments spread from an array");
        }
        let Some(function) = self.names.function_passed(self.tree, value) else {
            let promise = self.spawned_with_held(body, id, value);
            if let Some(name) = self.names.result(id) {
                self.variables.insert(name, promise);
            }
            return promise;
        };
        if !self.tree.function(function).params.is_empty() {
            self.task_takes_nothing(value, Some(function));
            return Type::Error;
        }
        // A task that keeps its function owns what the function uses, so
        // what the function returns of it moves out with the result.
        // Awaited here, the function is called, and would return a
        // borrow.
        // concurrency #A
        let is_called = self.awaited_calls.contains(&id);
        match self.tree.expr(value) {
            Expr::Function(_) if is_called => self.closure_checked(body, function),
            Expr::Function(_) => self.function_knowing(function, self.lasting(&body.known)),
            _ => {}
        }
        if self.signature(function).params.is_none() {
            return Type::Error;
        }
        let Some(result) = self.result(function) else {
            return self.result_type_needed(span, function);
        };
        // ownership #5
        self.lent(body, value, function, &[]);
        // ownership #3
        if is_called {
            self.passed_for_result.push((value, function));
        }
        let result = self.decided_result(result, None);
        let promise = match result {
            Type::Promise(_) => result,
            given => self.promise(given),
        };
        if let Some(name) = self.names.result(id) {
            self.variables.insert(name, promise);
        }
        promise
    }

    /// The type of the call `id`, which passes `spawn` the `value`, where
    /// that is no function of the file: a promise of what the function
    /// gives that a variable holds. Awaited there, the function is
    /// called; anywhere else the task keeps it, and a function that was
    /// only lent cannot be kept.
    // concurrency #A
    fn spawned_with_held(&mut self, body: &mut Body, id: ExprId, value: ExprId) -> Type {
        // The function that a call returns is held by the result of the
        // call.
        let returned = match self.tree.expr(value) {
            Expr::Call { .. } => self.names.result(value),
            _ => None,
        };
        let given = returned.map(|_| self.value(body, value));
        let held = match (self.names.definition(value), returned) {
            (Some(Definition::Variable(variable)), _) if self.is_callback(variable) => variable,
            (_, Some(result)) if self.is_callback(result) => result,
            _ => {
                let found = match given {
                    Some(found) => found,
                    None => self.value(body, value),
                };
                self.not_a_task(value, found);
                return Type::Error;
            }
        };
        let Type::Function(callable) = self.variables[&held] else {
            unreachable!("a variable that holds a function has a function type");
        };
        if !self.callables.get(callable).params.is_empty() {
            self.task_takes_nothing(value, None);
            return Type::Error;
        }
        let result = if self.awaited_calls.contains(&id) {
            self.exprs.insert(value, Type::Function(callable));
            self.call_callback(body, self.tree.expr_span(value), held, callable, &[])
        } else if returned.is_none() && self.value(body, value) == Type::Error {
            Type::Error
        } else {
            self.callables.get(callable).result
        };
        self.promise(result)
    }

    fn spawn_takes_one(&mut self, span: Span, args: &[Argument]) {
        let (at, label) = match args {
            [_, extra, ..] => {
                let last = args.last().unwrap_or(extra);
                let extras = self.tree.expr_span(extra.value);
                let extras = extras.to(self.tree.expr_span(last.value));
                (extras, "`spawn` does not take more")
            }
            _ => (
                Span::new(span.end.saturating_sub(1), span.end),
                "the function to run is missing",
            ),
        };
        let given = match args.len() {
            0 => "none is given".to_owned(),
            given => format!("{given} are given"),
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`spawn` takes 1 argument, and {given}"),
                at,
                label.to_owned(),
            )
            .with_help(
                "pass the code of the task as one function, as in `spawn(() => work())`".to_owned(),
            ),
        );
    }

    /// Reports `value`, a `found` that `spawn` is passed and that is no
    /// function it can run.
    fn not_a_task(&mut self, value: ExprId, found: Type) {
        let span = self.tree.expr_span(value);
        match self.resolve(found) {
            Type::Error => {}
            Type::Function(_) => {
                self.unbuilt(span, "starting a task with what a held function returns");
            }
            found => {
                let described = self.described(found);
                let diagnostic = Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!("`spawn` starts a task with a function, and this is {described}"),
                    span,
                    format!("this is {described}"),
                );
                let diagnostic = if let Expr::Call { .. } = self.tree.expr(value) {
                    let edit = Edit {
                        span: Span::new(span.start, span.start),
                        replacement: "() => ".to_owned(),
                    };
                    let fix = "to run this call in the task, write it as a function";
                    diagnostic.with_fix(fix.to_owned(), vec![edit])
                } else {
                    let help = "write the code of the task as a function: `spawn(() => ...)`";
                    diagnostic.with_help(help.to_owned())
                };
                self.diagnostics.push(diagnostic);
            }
        }
    }

    /// Reports the function that `value` passes to `spawn`, which takes
    /// parameters: nothing is passed to the function of a task. It is
    /// `function` when it is one of the file, and one that a variable
    /// holds when not.
    fn task_takes_nothing(&mut self, value: ExprId, function: Option<FunctionId>) {
        let params = match (function, self.names.definition(value)) {
            (Some(function), _) => self.tree.function(function).params.len(),
            (None, Some(Definition::Variable(held))) => match self.variables[&held] {
                Type::Function(callable) => self.callables.get(callable).params.len(),
                _ => unreachable!("the variable holds a function"),
            },
            (None, _) => unreachable!("a function that is held has a name"),
        };
        let count = match params {
            1 => "1 parameter".to_owned(),
            count => format!("{count} parameters"),
        };
        let message = format!(
            "`spawn` passes nothing to the function it runs, and this function takes {count}"
        );
        let label = "this takes a value that the task has no way to get".to_owned();
        let span = self.tree.expr_span(value);
        let diagnostic = Diagnostic::new(ErrorName::TypeMismatch, message, span, label);
        let diagnostic = match self.tree.expr(value) {
            Expr::Name(name) => {
                let name = self.tree.text(*name);
                let diagnostic = match function {
                    Some(function) => {
                        let declared = format!("`{name}` is declared with {count}");
                        diagnostic.with_secondary(self.function_span(function), declared)
                    }
                    None => diagnostic,
                };
                diagnostic.with_help(format!(
                    "call it in a function that takes nothing, as in `spawn(() => {name}(...))`"
                ))
            }
            _ => diagnostic.with_help(
                "a function written here uses the variables around it, so it needs no parameter"
                    .to_owned(),
            ),
        };
        self.diagnostics.push(diagnostic);
    }
}
