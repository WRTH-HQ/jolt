//! Whether what a function returns is borrowed from what it is passed, and
//! what a caller may do with a borrowed result.
// ownership #3

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::flow::Effect;
use crate::names::Definition;
use crate::path::Path;
use crate::source::Span;
use crate::syntax::{Argument, Expr, ExprId, FunctionId, PostfixOp};

use super::checker::{Body, Checker};
use super::object::Taker;
use super::ty::Type;

/// The objects the `return`s of one function give.
#[derive(Debug, Default)]
pub(super) struct Returns {
    /// Each parameter, or part of one, that is returned, and whether it
    /// is the left side of a `??`, which is kept with `null` beside it.
    borrowed: Vec<(ExprId, bool)>,
    /// Each returned object that the caller would own.
    owned: Vec<ExprId>,
}

impl Checker<'_> {
    /// Notes whether `value`, returned where the function's result is a
    /// `result`, is a borrow or an object the caller would own.
    pub(super) fn note_returned(&mut self, body: &mut Body, value: ExprId, result: Type) {
        self.note_side(body, value, result, false);
    }

    fn note_side(&mut self, body: &mut Body, value: ExprId, result: Type, with_null: bool) {
        if let Some([first, second]) = self.picked(value) {
            let is_conditional = matches!(self.tree.expr(value), Expr::Conditional { .. });
            self.note_side(body, first, result, with_null || !is_conditional);
            self.note_side(body, second, result, with_null);
            return;
        }
        let found = self.exprs.get(&value).map(|&found| self.resolve(found));
        let Some(found) = found.filter(|_| self.holds_object(result)) else {
            return;
        };
        // `null` is no object, and fits a result of either kind.
        if matches!(found, Type::Null | Type::Error) {
            return;
        }
        // types #a-part-of-an-array-is-a-view
        if let (Type::View(..), Type::View(..)) = (found, self.resolve(result)) {
            self.note_view(body, value);
            return;
        }
        // A name that can stand for an object the function owns is not
        // the caller's to keep using.
        let function = body.function;
        let lent = |root| {
            let parameter = function.and_then(|of| self.flows.lent_parameter_in(of, root));
            parameter.is_some()
        };
        let of_parameter = |path: Path| {
            let mut places = self.first_names(&path).into_iter();
            // ownership #6
            lent(path.root) || places.all(|place| lent(place.path.root))
        };
        let path = self.lent_path(value).filter(|_| self.holds_object(found));
        let is_local = path.is_some();
        // concurrency #A
        // The result of a task is delivered after its call has ended, so
        // a parameter that an `async` function returns moves into it.
        let is_async = function.is_some_and(|function| self.tree.function(function).is_async);
        let of_parameter = path.is_some_and(of_parameter) && !is_async;
        if of_parameter || self.borrowed_call_in(value).is_some() {
            body.returns.borrowed.push((value, with_null));
        } else if is_local || self.is_new_object(value) {
            body.returns.owned.push(value);
        }
    }

    /// Notes `value`, a view that the function of `body` returns: it
    /// borrows from what the function was passed, or it is a view of an
    /// array that is gone when the function returns.
    // types #a-part-of-an-array-is-a-view
    fn note_view(&mut self, body: &mut Body, value: ExprId) {
        let function = body.function;
        let lent = |root| {
            let parameter = function.and_then(|of| self.flows.lent_parameter_in(of, root));
            parameter.is_some()
        };
        let passed = self.read_path(value).is_some_and(|path| {
            let mut places = self.first_names(&path).into_iter();
            lent(path.root) || places.all(|place| lent(place.path.root))
        });
        if passed {
            body.returns.borrowed.push((value, false));
        } else {
            self.view_outlives(value);
        }
    }

    /// Records whether `function`, whose body has been checked, returns a
    /// borrow, and reports a result that is not borrowed on every path or
    /// owned on every path.
    pub(super) fn result_kind(&mut self, function: FunctionId, returns: &Returns, result: Type) {
        // A `return` the code cannot get to gives nothing.
        let reached = !self.flows.result_from(function).is_empty();
        let first = returns.borrowed.first().filter(|_| reached);
        let first = first.map(|&(value, _)| value);
        // concurrency #A
        if self.tree.function(function).is_async {
            // What another function returns as a borrow stays where it
            // is, and a task cannot give that back.
            for &(value, _) in &returns.borrowed {
                if let Some(call) = self.borrowed_call_in(value) {
                    self.moved_out_of_borrow(value, call);
                }
            }
            self.borrowed_results.insert(function, None);
            return;
        }
        // errors #catch-deal-with-it-here
        // What a `catch` falls back to is kept where the value of the
        // call would have been.
        if self.names.is_handler(function) {
            for &(value, _) in &returns.borrowed {
                match self.borrowed_call_in(value) {
                    Some(call) => self.moved_out_of_borrow(value, call),
                    None => self.borrow_given_by_handler(value),
                }
            }
            self.borrowed_results.insert(function, None);
            return;
        }
        self.borrowed_results.insert(function, first);
        if let (None, Some(&call)) = (first, self.taken_as_borrowed.get(&function)) {
            let span = self.tree.expr_span(call);
            let what = "a function that calls itself and returns only objects of its own";
            self.unbuilt(span, what);
        }
        let Some(borrowed) = first else {
            if let Some(&owned) = returns.owned.first() {
                self.owned_where_ref(function, owned);
            }
            return;
        };
        if let Some(&owned) = returns.owned.first() {
            self.mixed_result(function, borrowed, owned);
            return;
        }
        for &(value, with_null) in &returns.borrowed {
            let kept_as = if with_null {
                self.optional(result)
            } else {
                result
            };
            self.check_borrowed_return(value, kept_as);
        }
    }

    /// Reports `owned`, an object of its own that `function` returns, when
    /// the result of `function` is written `ref`.
    fn owned_where_ref(&mut self, function: FunctionId, owned: ExprId) {
        let result = self.tree.function(function).result.as_ref();
        let Some(result) = result.filter(|result| result.is_ref) else {
            return;
        };
        let name = self.function_name(function).to_owned();
        let diagnostic = Diagnostic::new(
            ErrorName::MixedResult,
            format!("{name} is written to return a borrow, and returns an object of its own"),
            self.tree.expr_span(owned),
            "the caller would own this".to_owned(),
        )
        .with_secondary(
            self.tree.type_span(result.ty),
            "`ref` before this says the result is borrowed".to_owned(),
        )
        .with_help(
            "a borrow is a parameter or a part of one; for an object of its own, leave `ref` out"
                .to_owned(),
        );
        self.diagnostics.push(diagnostic);
    }

    fn mixed_result(&mut self, function: FunctionId, borrowed: ExprId, owned: ExprId) {
        let name = self.function_name(function).to_owned();
        let borrowed_span = self.tree.expr_span(borrowed);
        let found = self.exprs.get(&owned);
        let what = if found.is_none_or(|&found| self.holds_object(found)) {
            "an object"
        } else {
            "a value"
        };
        let mut diagnostic = Diagnostic::new(
            ErrorName::MixedResult,
            format!("{name} returns a borrow on one path and {what} of its own on another"),
            self.tree.expr_span(owned),
            "the caller would own this".to_owned(),
        )
        .with_secondary(
            borrowed_span,
            format!("this stays where it is: {name} was passed it"),
        );
        // A value that may be `null` has no `clone` to call.
        let has_clone = !matches!(self.exprs.get(&borrowed), Some(Type::Optional(_)));
        if has_clone {
            let edit = Edit {
                span: Span::new(borrowed_span.end, borrowed_span.end),
                replacement: ".clone()".to_owned(),
            };
            let help = "to return an object of its own on every path, return a copy";
            diagnostic = diagnostic.with_fix(help.to_owned(), vec![edit]);
        }
        self.diagnostics.push(diagnostic);
    }

    /// Reports a returned borrow that the caller cannot be given as a
    /// place of the result type.
    fn check_borrowed_return(&mut self, value: ExprId, result: Type) {
        let span = self.tree.expr_span(value);
        let result = self.resolve(result);
        let found = self.exprs.get(&value).map(|&found| self.resolve(found));
        // A borrow of an object is given where the result may be `null`.
        let inner = match result {
            Type::Optional(optional) => Some(self.resolve(self.optionals.inner(optional))),
            _ => None,
        };
        let is_inner = found.is_some() && found == inner;
        // projects #tests
        let is_held = self
            .conversions
            .get(&value)
            .map(|&as_holder| self.resolve(as_holder));
        let is_held = is_held == Some(result);
        if found != Some(result) && self.kept_as(value) != Some(result) && !is_inner && !is_held {
            self.unbuilt(
                span,
                "returning a parameter or a part of one as a wider type",
            );
            return;
        }
        let path = self.read_path(value).expect("a borrow names a place");
        let has_default = self.first_names(&path).into_iter().any(|place| {
            let parameter = self.flows.written_parameter(place.path.root);
            parameter.is_some_and(|(function, index)| {
                let written = self.tree.function(function).params.get(index);
                written.is_some_and(|param| param.default.is_some())
            })
        });
        if has_default {
            self.unbuilt(span, "returning a parameter that has a default");
        }
    }

    /// Whether `function`, of the library, returns `value`, a variable,
    /// as an `expected`: an object whose one field has the type of the
    /// variable. The two are laid out alike, so the object is the value
    /// where it is kept, and nothing is made.
    // projects #tests
    pub(super) fn is_held_by(&self, function: FunctionId, value: ExprId, expected: Type) -> bool {
        if !self.tree.is_library(function) {
            return false;
        }
        let Type::Object(holder) = self.resolve(expected) else {
            return false;
        };
        let [field] = self.objects.fields(holder) else {
            return false;
        };
        let held = self.resolve(field.ty);
        matches!(self.tree.expr(value), Expr::Name(_)) && self.kept_as(value) == Some(held)
    }

    /// The type of the place `id` names, as it is declared: a variable's
    /// type, or a field's type in its object.
    fn kept_as(&self, id: ExprId) -> Option<Type> {
        match self.tree.expr(id) {
            Expr::Name(_) => {
                let path = self.path(id)?;
                let declared = self.variables.get(&path.root)?;
                Some(self.resolve(*declared))
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } => {
                let Type::Object(of) = self.resolve(*self.exprs.get(object)?) else {
                    return None;
                };
                let field = self.objects.field(of, name.symbol)?;
                Some(self.resolve(field.ty))
            }
            _ => None,
        }
    }

    /// The type of a call of `function`, which returns a `result`. Records
    /// a call whose result is borrowed from its arguments, and reports an
    /// argument the result cannot stay in.
    pub(super) fn call_result(
        &mut self,
        id: ExprId,
        function: FunctionId,
        args: &[Argument],
        result: Type,
    ) -> Type {
        if let Some(name) = self.names.result(id) {
            self.variables.insert(name, result);
        }
        // types #a-part-of-an-array-is-a-view
        if let (Type::View(..), Expr::Call { callee, .. }) =
            (self.resolve(result), self.tree.expr(id))
        {
            let effect = Effect {
                views: true,
                ..Effect::default()
            };
            self.effects.insert(*callee, effect);
        }
        let from = self.flows.result_from(function);
        if from.is_empty() || !self.holds_object(result) {
            return result;
        }
        // The result type is written, and the body is further down.
        self.function(function);
        // A function that calls itself gets back what its other `return`s
        // give: a part of what it was passed.
        let borrowed = self.borrowed_results.get(&function).copied();
        if borrowed.is_none() {
            self.taken_as_borrowed.entry(function).or_insert(id);
        }
        if borrowed == Some(None) {
            return result;
        }
        self.borrowed_calls.insert(id);
        let params = self.signature(function).params.clone().unwrap_or_default();
        for &param in from {
            let (Some(argument), Some(&expected)) = (args.get(param), params.get(param)) else {
                continue;
            };
            if !self.holds_object(expected) {
                continue;
            }
            // `null` is no object to borrow from, and an argument of the
            // wrong type has its own error.
            let found = self.exprs.get(&argument.value);
            if !found.is_some_and(|&found| self.holds_object(found)) {
                continue;
            }
            let span = self.tree.expr_span(argument.value);
            // types #a-part-of-an-array-is-a-view
            // An array given as a view of all of it stays where it is.
            let lent_as = self.conversions.get(&argument.value).copied();
            if let Some(Type::View(..)) = lent_as.map(|lent_as| self.resolve(lent_as)) {
                continue;
            }
            if self.conversions.contains_key(&argument.value) {
                self.unbuilt(span, "borrowing from an object lent as a wider type");
            } else if !self.is_lent_in_place(argument.value) {
                self.borrows_made.insert(id);
            }
        }
        result
    }

    /// The call that `id` reads its object from, when that is a call
    /// whose result is borrowed: `find(users)`, `find(users).home` and
    /// `find(users)!`.
    pub(super) fn borrowed_call_in(&self, id: ExprId) -> Option<ExprId> {
        match self.tree.expr(id) {
            Expr::Call { .. } => self.borrowed_calls.contains(&id).then_some(id),
            Expr::Member {
                object: inner,
                optional: false,
                ..
            }
            | Expr::Postfix {
                op: PostfixOp::NonNull,
                operand: inner,
            } => self.borrowed_call_in(*inner),
            _ => None,
        }
    }

    /// Whether `id` gives a borrow that may be `null`, as a call does
    /// that lends an object where its result is a `T?`, and as a `const`
    /// declared with such a call does while nothing has shown it to be
    /// an object.
    pub(super) fn is_lent_or_null(&self, id: ExprId) -> bool {
        let found = self.exprs.get(&id).map(|&found| self.resolve(found));
        if !matches!(found, Some(Type::Optional(_))) {
            return false;
        }
        match self.tree.expr(id) {
            Expr::Call { .. } => self.borrowed_calls.contains(&id),
            Expr::Name(_) => {
                let named = self.names.definition(id);
                let Some(Definition::Variable(variable)) = named else {
                    return false;
                };
                self.flows
                    .named_result_of(variable)
                    .is_some_and(|function| {
                        matches!(self.borrowed_results.get(&function), Some(Some(_)))
                    })
            }
            _ => false,
        }
    }

    /// The places whose objects the value of `id` is read from: the one it
    /// names, or the arguments of a call it borrows its result from.
    pub(super) fn read_from(&self, id: ExprId) -> Vec<Path> {
        if let Some(path) = self.lent_path(id) {
            return vec![path];
        }
        if let Some(sides) = self.picked(id) {
            let sides = sides.into_iter();
            return sides.flat_map(|side| self.read_from(side)).collect();
        }
        match self.tree.expr(id) {
            Expr::Call { args, .. } if self.borrowed_calls.contains(&id) => {
                let paths = args.iter().flat_map(|arg| self.read_from(arg.value));
                paths.collect()
            }
            // A field reached with `?.` is read from its object as well.
            Expr::Member { object, name, .. } => {
                let mut paths = self.read_from(*object);
                if self.lent_path(*object).is_some() {
                    for path in &mut paths {
                        path.fields.push(name.symbol);
                    }
                }
                paths
            }
            Expr::Postfix {
                op: PostfixOp::NonNull,
                operand,
            } => self.read_from(*operand),
            _ => Vec::new(),
        }
    }

    /// Checks the borrowed result of `call`, read by `id`, that `taker`
    /// takes for good as a `ty`.
    pub(super) fn takes_borrowed_result(
        &mut self,
        id: ExprId,
        call: ExprId,
        ty: Type,
        taker: Taker,
    ) {
        let span = self.tree.expr_span(id);
        let what = match taker {
            Taker::Constant(name) => {
                let found = self.exprs.get(&id).map(|&found| self.resolve(found));
                if found != Some(self.resolve(ty)) {
                    "a second name of a wider type for what a call returns as a borrow"
                } else if !self.flows.has_origin(name) {
                    "a second name declared outside a function"
                } else {
                    return;
                }
            }
            Taker::Declaration => "a second name declared with `let` outside a function",
            Taker::Default => "a default that is an object with a name",
            // Whether the function was passed what the result borrows
            // from is a question for the ownership rules.
            Taker::Return => return,
            Taker::Place => {
                self.moved_out_of_borrow(id, call);
                return;
            }
        };
        self.unbuilt(span, what);
    }

    /// Reports `value`, an object from around the handler of a `catch`
    /// that the handler returns: the handler only borrows it.
    // errors #catch-deal-with-it-here
    fn borrow_given_by_handler(&mut self, value: ExprId) {
        let span = self.tree.expr_span(value);
        let name = self.path_text(value).unwrap_or_else(|| "value".to_owned());
        let mut diagnostic = Diagnostic::new(
            ErrorName::MovedOutOfBorrow,
            format!(
                "the handler of a `catch` borrows `{name}`, and a borrowed object cannot be kept"
            ),
            span,
            "this would move it into what the `catch` gives".to_owned(),
        );
        // A value that may be `null` has no `clone` to call.
        if !matches!(self.exprs.get(&value), Some(Type::Optional(_))) {
            let edit = Edit {
                span: Span::new(span.end, span.end),
                replacement: ".clone()".to_owned(),
            };
            diagnostic = diagnostic.with_fix("give a copy of it".to_owned(), vec![edit]);
        }
        self.diagnostics.push(diagnostic);
    }

    fn moved_out_of_borrow(&mut self, id: ExprId, call: ExprId) {
        let Expr::Call { callee, .. } = self.tree.expr(call) else {
            unreachable!("a borrowed result is the result of a call");
        };
        let found = self.methods_called.get(callee).copied();
        let Some(function) = found.or_else(|| self.names.function_called(*callee)) else {
            unreachable!("a borrowed result comes from a function or a method");
        };
        let name = self.function_name(function).to_owned();
        let span = self.tree.expr_span(id);
        let mut diagnostic = Diagnostic::new(
            ErrorName::MovedOutOfBorrow,
            format!("what {name} returns is borrowed, and a borrowed object cannot be kept"),
            span,
            "this would move it here".to_owned(),
        );
        if let Some(&Some(returned)) = self.borrowed_results.get(&function) {
            diagnostic = diagnostic.with_secondary(
                self.tree.expr_span(returned),
                format!("{name} returns a part of what it is passed"),
            );
        }
        // A value that may be `null` has a `clone` only where it is one.
        let (copy, help) = match self.exprs.get(&id) {
            Some(Type::Optional(_)) => ("?.clone()", "keep a copy of it, where there is one"),
            _ => (".clone()", "keep a copy of it"),
        };
        let edit = Edit {
            span: Span::new(span.end, span.end),
            replacement: copy.to_owned(),
        };
        diagnostic = diagnostic.with_fix(help.to_owned(), vec![edit]);
        self.diagnostics.push(diagnostic);
    }
}
