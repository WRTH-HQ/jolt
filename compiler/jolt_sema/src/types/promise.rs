//! Promises: `Promise<T>`, the `async` functions and the `spawn` whose
//! calls give one, and `await`, which waits for one.
// concurrency #starting-tasks

use std::collections::HashMap;

use crate::names::{Definition, Together};
use jolt_syntax::diagnostic::{Diagnostic, Edit, ErrorName};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{self, Argument, Expr, ExprId, FunctionId, TypeId};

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
    pub(super) fn promise_of(&mut self, awaited: Type) -> Type {
        self.promise(awaited)
    }

    fn promise(&mut self, awaited: Type) -> Type {
        match self.resolve(awaited) {
            Type::Error => Type::Error,
            awaited => Type::Promise(self.promises.of(awaited)),
        }
    }

    pub(super) fn holds_promise(&self, ty: Type) -> bool {
        match self.resolve(ty) {
            Type::Promise(_) => true,
            Type::Optional(optional) => self.holds_promise(self.optionals.inner(optional)),
            Type::Array(array) => self.holds_promise(self.arrays.element(array)),
            Type::FixedArray(fixed) => self.holds_promise(self.fixed_arrays.element(fixed)),
            _ => false,
        }
    }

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

    pub(super) fn returned_in(&self, function: FunctionId, result: Type) -> Type {
        if !self.tree.function(function).is_async {
            return result;
        }
        match self.resolve(result) {
            Type::Promise(promise) => self.promises.awaited(promise),
            _ => Type::Error,
        }
    }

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

    pub(super) fn await_in_async(&mut self, body: &Body, keyword: Span) {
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

    /// Reports each array of promises that is used where one cannot be:
    /// it is declared with, grown with `push`, asked its `length` and
    /// handed whole to a function of `Promise`. Anything else would read
    /// a promise out of it, and a promise has one owner.
    pub(super) fn promise_arrays_kept_whole(&mut self) {
        let mut wrong = Vec::new();
        for (&id, &ty) in &self.exprs {
            let is_array = matches!(self.resolve(ty), Type::Array(_));
            let span = self.tree.expr_span(id);
            let in_library = self.tree.library_at(span.start).is_some();
            let is_used = self.promise_arrays_used.contains(&id);
            if is_array && self.holds_promise(ty) && !is_used && !in_library {
                wrong.push(span);
            }
        }
        wrong.sort_by_key(|span| span.start);
        for span in wrong {
            self.unbuilt(span, "this use of an array of promises");
        }
    }

    /// The type of the call `id` of a function of `Promise` that waits
    /// for several tasks at once, with `args`: a promise of what they
    /// give together. The tasks are the elements of an array written in
    /// the call, each a promise of the same type.
    pub(super) fn waited_together(
        &mut self,
        body: &mut Body,
        id: ExprId,
        callee: ExprId,
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        let callee_span = self.tree.expr_span(callee);
        let Some(together) = self.names.waits_together(self.tree, callee) else {
            return self.unbuilt(callee_span, "this function of `Promise`");
        };
        let name = match together {
            Together::All => "Promise.all",
            Together::AllSettled => "Promise.allSettled",
            Together::Race | Together::Timeout => "Promise.race",
        };
        let gives = match self.names.waited_together(self.tree, callee, args) {
            Some((_, [])) => return self.unbuilt(span, "waiting for no tasks"),
            Some((_, tasks)) => {
                if together == Together::All {
                    match self.tasks_give_or_tuple(body, id, name, tasks) {
                        Some(Ok(same)) => Some(same),
                        Some(Err(tuple)) => return self.promise(tuple),
                        None => None,
                    }
                } else {
                    self.tasks_give(body, id, name, tasks)
                }
            }
            None => match args {
                [array] if !array.spread => self.tasks_in_array(body, id, name, array.value),
                _ => {
                    self.wrong_argument_count(span, (name, None), args, 1..=1);
                    None
                }
            },
        };
        let Some(gives) = gives else {
            return Type::Error;
        };
        let every = |checker: &mut Self, element: Type| match checker.resolve(element) {
            Type::Void => Type::Void,
            _ => checker.array_of(element),
        };
        let outcome = self.outcomes.of(self.resolve(gives));
        let result = match (together, outcome) {
            (Together::Race | Together::Timeout, _) => gives,
            // The first failure is the result, and so `try` works on it.
            (Together::All, Some(outcome)) => {
                let values = every(self, outcome.value);
                self.result_made_of(values, outcome.error, span.start)
            }
            (Together::All | Together::AllSettled, _) => every(self, gives),
        };
        self.promise(result)
    }

    fn tasks_in_array(
        &mut self,
        body: &mut Body,
        id: ExprId,
        name: &str,
        array: ExprId,
    ) -> Option<Type> {
        // Awaited here, the tasks that the function passed to `map`
        // starts borrow what it lends them.
        let lends = self.awaited_calls.contains(&id);
        let through_map = self.names.tasks_of_map(self.tree, id).filter(|_| lends);
        if let Some(tasks) = through_map {
            self.awaited_calls.insert(tasks.call);
        }
        let found = self.value(body, array);
        self.promise_arrays_used.insert(array);
        let element = match self.resolve(found) {
            Type::Error => return None,
            Type::Array(_) => self.element_of(found).map(|element| self.resolve(element)),
            _ => None,
        };
        let Some(Type::Promise(promise)) = element else {
            let found = self.described(found);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("`{name}` waits for an array of promises, and this is {found}"),
                self.tree.expr_span(array),
                "expected an array of promises".to_owned(),
            ));
            return None;
        };
        if let Some(tasks) = through_map {
            self.lent_through_map(tasks);
        }
        Some(self.promises.awaited(promise))
    }

    fn lent_through_map(&mut self, tasks: crate::names::TasksOfMap) {
        let mapped = self.exprs.get(&tasks.mapped).copied();
        let mapped = mapped.map(|mapped| self.resolve(mapped));
        if !matches!(mapped, Some(Type::Array(_) | Type::View(..) | Type::Error)) {
            let what = "tasks that borrow through a `map` that is not an array's";
            self.unbuilt(self.tree.expr_span(tasks.mapped), what);
            return;
        }
        let Expr::Call { callee, args, .. } = self.tree.expr(tasks.call) else {
            unreachable!("the tasks of a `map` are started by a call");
        };
        let called = self.methods_called.get(callee).copied();
        let Some(function) = called.or_else(|| self.names.function_called(*callee)) else {
            return;
        };
        if !self.tree.function(function).is_async {
            return;
        }
        let params = self.signature(function).params.clone().unwrap_or_default();
        let receiver = match self.tree.expr(*callee) {
            Expr::Member { object, .. } => Some(*object),
            _ => None,
        };
        let lent = args
            .iter()
            .zip(params)
            .map(|(argument, param)| (argument.value, param));
        let on = receiver.map(|receiver| {
            let object = self.exprs.get(&receiver).copied().unwrap_or(Type::Error);
            (receiver, object)
        });
        for (value, param) in lent.chain(on).collect::<Vec<_>>() {
            if !self.holds_object(param) {
                continue;
            }
            let found = self.exprs.get(&value).copied().unwrap_or(Type::Error);
            let span = self.tree.expr_span(value);
            if self.path(value).is_none() {
                self.unbuilt(span, "an object made for a task that `map` starts");
            } else if self.resolve(found) != self.resolve(param) {
                self.unbuilt(
                    span,
                    "an object lent as a wider type to a task that `map` starts",
                );
            }
        }
    }

    fn tasks_give(
        &mut self,
        body: &mut Body,
        id: ExprId,
        name: &str,
        tasks: &[Argument],
    ) -> Option<Type> {
        // Awaited where they start, the tasks borrow what they are
        // passed, as the task of one awaited call does.
        let lends = self.awaited_calls.contains(&id);
        let mut first: Option<(Type, Span)> = None;
        let mut fits = true;
        for task in tasks {
            let at = self.tree.expr_span(task.value);
            if task.spread {
                self.unbuilt(at, "promises spread from an array");
                fits = false;
                continue;
            }
            if lends && matches!(self.tree.expr(task.value), Expr::Call { .. }) {
                self.awaited_calls.insert(task.value);
            }
            let found = self.value(body, task.value);
            match (self.resolve(found), first) {
                (Type::Error, _) => fits = false,
                (Type::Promise(promise), None) => {
                    first = Some((self.promises.awaited(promise), at));
                }
                (Type::Promise(promise), Some((gives, _)))
                    if self.resolve(self.promises.awaited(promise)) == self.resolve(gives) => {}
                (found, _) => {
                    fits = false;
                    let found = self.described(found);
                    let (label, wanted) = match first {
                        Some((gives, first_at)) => {
                            let gives = self.promise(gives);
                            let gives = self.described(gives);
                            (Some((first_at, format!("the first is {gives}"))), gives)
                        }
                        None => (None, "a promise".to_owned()),
                    };
                    let mut diagnostic = Diagnostic::new(
                        ErrorName::TypeMismatch,
                        format!("`{name}` waits for promises of one type, and this is {found}"),
                        at,
                        format!("expected {wanted}"),
                    );
                    if let Some((first_at, label)) = label {
                        diagnostic = diagnostic.with_secondary(first_at, label);
                    }
                    self.diagnostics.push(diagnostic);
                }
            }
        }
        first.filter(|_| fits).map(|(gives, _)| gives)
    }

    fn tasks_give_or_tuple(
        &mut self,
        body: &mut Body,
        id: ExprId,
        name: &str,
        tasks: &[Argument],
    ) -> Option<Result<Type, Type>> {
        let lends = self.awaited_calls.contains(&id);
        let mut awaited = Vec::with_capacity(tasks.len());
        let mut fits = true;
        for task in tasks {
            let at = self.tree.expr_span(task.value);
            if task.spread {
                self.unbuilt(at, "promises spread from an array");
                fits = false;
                continue;
            }
            if lends && matches!(self.tree.expr(task.value), Expr::Call { .. }) {
                self.awaited_calls.insert(task.value);
            }
            let found = self.value(body, task.value);
            match self.resolve(found) {
                Type::Error => fits = false,
                Type::Promise(promise) => {
                    awaited.push((self.resolve(self.promises.awaited(promise)), at));
                }
                found => {
                    fits = false;
                    let found = self.described(found);
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::TypeMismatch,
                        format!("`{name}` waits for promises, and this is {found}"),
                        at,
                        "expected a promise".to_owned(),
                    ));
                }
            }
        }
        if !fits || awaited.is_empty() {
            return None;
        }
        let first = awaited[0].0;
        if awaited.iter().all(|&(ty, _)| ty == first) {
            return Some(Ok(first));
        }
        for &(ty, at) in &awaited {
            if ty == Type::Void {
                self.unbuilt(at, "`Promise.all` mixing `Promise<void>` with other types");
                return None;
            }
            if self.outcomes.of(ty).is_some() {
                self.unbuilt(
                    at,
                    "`Promise.all` mixing `Result` promises of different types",
                );
                return None;
            }
        }
        let types: Vec<Type> = awaited.into_iter().map(|(ty, _)| ty).collect();
        Some(Err(self.tuple_of(&types)))
    }

    /// The type of `timeout(args)`, the call `id` of the function of
    /// `std/time` that is declared as `function`: a promise of a `Result`
    /// that holds what the task it is passed gives, or the error the
    /// function is declared with.
    // projects #the-standard-library
    pub(super) fn timeout_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        function: FunctionId,
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        let [wait, task] = args else {
            self.wrong_argument_count(span, ("timeout", None), args, 2..=2);
            return Type::Error;
        };
        let wait_span = self.tree.expr_span(wait.value);
        self.expect(body, wait.value, Type::Number, |_| {
            (wait_span, "how long to wait, in milliseconds".to_owned())
        });
        let Some(gives) = self.tasks_give(body, id, "timeout", std::slice::from_ref(task)) else {
            return Type::Error;
        };
        let declared = match self.result(function) {
            Some(Type::Promise(promise)) => self.outcomes.of(self.promises.awaited(promise)),
            _ => None,
        };
        let Some(declared) = declared else {
            return Type::Error;
        };
        let result = self.result_made_of(gives, declared.error, span.start);
        self.promise(result)
    }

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

    // errors #containing-a-bug-to-one-task
    pub(super) fn crash_error_type(&mut self) -> Type {
        if let Some(object) = self.crash_error {
            return Type::Object(object);
        }
        let field = super::object::Field {
            name: self.tree.result_field("message"),
            ty: Type::String,
            readonly: false,
            always: None,
        };
        let object = self.objects.listed(vec![field], 0);
        self.crash_error = Some(object);
        Type::Object(object)
    }

    // errors #containing-a-bug-to-one-task
    pub(super) fn isolated(&mut self, body: &mut Body, id: ExprId, args: &[Argument]) -> Type {
        let span = self.tree.expr_span(id);
        let [argument] = args else {
            self.wrong_argument_count(span, ("isolate", None), args, 1..=1);
            for argument in args {
                self.value(body, argument.value);
            }
            return Type::Error;
        };
        let value = argument.value;
        if argument.spread {
            return self.unbuilt(self.tree.expr_span(value), "arguments spread from an array");
        }
        let crash_error = self.crash_error_type();
        let Some(function) = self.names.function_passed(self.tree, value) else {
            let found = self.value(body, value);
            let Type::Function(callable) = self.resolve(found) else {
                if found != Type::Error {
                    let described = self.described(found);
                    self.diagnostics.push(
                        Diagnostic::new(
                            ErrorName::TypeMismatch,
                            format!("`isolate` runs a function, and this is {described}"),
                            self.tree.expr_span(value),
                            format!("this is {described}"),
                        )
                        .with_help(
                            "write the code to isolate as a function: `isolate(() => ...)`"
                                .to_owned(),
                        ),
                    );
                }
                return Type::Error;
            };
            if !self.callables.get(callable).params.is_empty() {
                self.task_takes_nothing(value, None);
                return Type::Error;
            }
            let result = self.callables.get(callable).result;
            let ty = match self.resolve(result) {
                Type::Promise(promise) => {
                    let inner = self.promises.awaited(promise);
                    let outcome = self.result_made_of(inner, crash_error, span.start);
                    self.promise(outcome)
                }
                given => self.result_made_of(given, crash_error, span.start),
            };
            if let Some(name) = self.names.result(id) {
                self.variables.insert(name, ty);
            }
            return ty;
        };
        if !self.tree.function(function).params.is_empty() {
            self.task_takes_nothing(value, Some(function));
            return Type::Error;
        }
        let is_async_fn = self.tree.function(function).is_async;
        let is_called = !is_async_fn || self.awaited_calls.contains(&id);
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
        self.lent(body, value, function, &[]);
        let result = self.decided_result(result, None);
        let ty = match result {
            Type::Promise(promise) => {
                let inner = self.promises.awaited(promise);
                let outcome = self.result_made_of(inner, crash_error, span.start);
                self.promise(outcome)
            }
            given => self.result_made_of(given, crash_error, span.start),
        };
        if let Some(name) = self.names.result(id) {
            self.variables.insert(name, ty);
        }
        ty
    }
}
