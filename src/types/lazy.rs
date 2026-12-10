//! Lazy views: what `filter` gives. A lazy view is the view it picks
//! from and the function that picks, and the function runs when the
//! elements are gone through. The value is the view alone: which
//! function picks is known where the lazy view is made, so what goes
//! through it is passed that function with it.
// types #a-part-of-an-array-is-a-view

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::flow::Effect;
use crate::names::Definition;
use crate::source::Span;
use crate::syntax::{Argument, Expr, ExprId, Name};

use super::callback::{FunctionType, Passing};
use super::checker::{Body, Checker};
use super::expression::Call;
use super::object::Taker;
use super::ty::{Type, ViewKind};

impl Checker<'_> {
    /// The type of the call `id` of `object.filter(args)`, which names
    /// `callee`, where `object` is an array or a view.
    pub(super) fn lazy_view(
        &mut self,
        body: &mut Body,
        (id, callee): (ExprId, ExprId),
        (object, name): (ExprId, Name),
        args: &[Argument],
    ) -> Type {
        let found = self.exprs.get(&object).copied().unwrap_or(Type::Error);
        let (Type::Array(array) | Type::View(array, _)) = self.resolve(found) else {
            unreachable!("`filter` is called on an array or a view");
        };
        let [test] = args else {
            for argument in args {
                self.value(body, argument.value);
            }
            let span = self.tree.expr_span(id);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`filter` takes one function, and {} are given", args.len()),
                Span::new(name.span.end, span.end),
                "the function says which elements to pick".to_owned(),
            ));
            return Type::Error;
        };
        let element = self.arrays.element(array);
        let picks = FunctionType {
            params: vec![element, Type::Number],
            result: Type::Boolean,
        };
        let Type::Function(picks) = self.function_type(picks) else {
            unreachable!("a function type is one");
        };
        // Where the library says what a function that picks is.
        let written = self.names.array_method_called(self.tree, "countPicked");
        let written = written.and_then(|function| {
            let keep = self.tree.function(function).params.first()?;
            keep.ty.map(|ty| self.tree.type_span(ty))
        });
        let taker = Passing {
            name: "`filter`",
            at: written.unwrap_or(name.span),
        };
        self.callback_argument(body, test.value, picks, taker);
        self.lazy_tests.insert(test.value, picks);
        self.lazy_views.insert(id, (object, test.value));
        let lazy = Type::View(array, ViewKind::Picks);
        self.view_given(id, callee, lazy);
        self.viewed_whole(object);
        lazy
    }

    /// Records that `from`, which a lazy view picks from, is used as a
    /// view where it is gone through.
    fn viewed_whole(&mut self, from: ExprId) {
        let found = self.exprs.get(&from).map(|&found| self.resolve(found));
        if let Some(Type::Array(array) | Type::View(array, ViewKind::Picks)) = found {
            self.conversions
                .insert(from, Type::View(array, ViewKind::Reads));
        }
    }

    /// The view that `id`, a lazy view, picks from, and the function
    /// that picks: both written in a call of `filter`, or the name of a
    /// `const` that holds the lazy view with the function it was made
    /// with.
    fn picked_by(&self, id: ExprId) -> Option<(ExprId, ExprId)> {
        match self.tree.expr(id) {
            Expr::Call { .. } => self.lazy_views.get(&id).copied(),
            Expr::Name(_) => {
                let Some(Definition::Variable(name)) = self.names.definition(id) else {
                    return None;
                };
                self.lazy_names.get(&name).map(|&test| (id, test))
            }
            _ => None,
        }
    }

    /// Records what going through `id`, a lazy view, goes through, for
    /// `through`, the call or the loop that does. `None`, with an
    /// error, where that is not known here.
    fn gone_through(
        &mut self,
        body: &Body,
        id: ExprId,
        through: ExprId,
    ) -> Option<(ExprId, ExprId)> {
        let span = self.tree.expr_span(id);
        // A `const` that holds none has its error where it is declared.
        let (from, test) = self.picked_by(id)?;
        // The function is made where the lazy view is gone through, with
        // the variables it uses from around it.
        let named = match self.names.definition(id) {
            Some(Definition::Variable(name)) => Some(name),
            _ => None,
        };
        let inside = body.function.is_some_and(|around| {
            named.is_some_and(|name| self.names.captures(around).contains(&name))
        });
        if inside {
            let what = "a lazy view gone through in a function inside the one that makes it";
            self.unbuilt(span, what);
            return None;
        }
        self.viewed_whole(from);
        let effect = Effect {
            picked: Some((from, test)),
            ..Effect::default()
        };
        self.effects.insert(through, effect);
        Some((from, test))
    }

    /// Checks `for (... of iterable)`, where `iterable` is a lazy view.
    pub(super) fn lazy_view_gone_through(&mut self, body: &Body, iterable: ExprId) {
        self.gone_through(body, iterable, iterable);
    }

    /// The type of the call `id` of `object.name(args)`, which names
    /// `callee`, where `object` is a lazy view: a function of the
    /// library goes through the view the lazy view picks from, and is
    /// passed the function that picks ahead of `args`.
    pub(super) fn lazy_method_call(
        &mut self,
        body: &mut Body,
        (id, callee, used): (ExprId, ExprId, bool),
        (object, name): (ExprId, Name),
        args: &[Argument],
    ) -> Type {
        let text = self.tree.text(name.symbol);
        let span = self.tree.expr_span(id);
        if text == "filter" {
            for argument in args {
                if !matches!(self.tree.expr(argument.value), Expr::Function(_)) {
                    self.value(body, argument.value);
                }
            }
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::InvalidOperand,
                    "a lazy view is not filtered again".to_owned(),
                    name.span,
                    "the view this is called on already picks with a function".to_owned(),
                )
                .with_help(
                    "put both tests in the one function, as in \
                     `filter((x) => first(x) && second(x))`"
                        .to_owned(),
                ),
            );
            return Type::Error;
        }
        let through = format!("{text}Picked");
        let Some(function) = self.names.array_method_called(self.tree, &through) else {
            for argument in args {
                if !matches!(self.tree.expr(argument.value), Expr::Function(_)) {
                    self.value(body, argument.value);
                }
            }
            return self.not_of_lazy_view(name.span, &format!("`{text}`"));
        };
        let Some((_, test)) = self.gone_through(body, object, callee) else {
            return Type::Error;
        };
        let test = Argument {
            spread: false,
            value: test,
        };
        let passed: Vec<Argument> = std::iter::once(test).chain(args.iter().cloned()).collect();
        let call = Call {
            span,
            callee_span: name.span,
            function,
            id,
            used,
        };
        self.call_function(body, call, &passed)
    }

    /// Reports `what`, written at `span`, which a lazy view does not
    /// have.
    pub(super) fn not_of_lazy_view(&mut self, span: Span, what: &str) -> Type {
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::UnknownMember,
                format!("a lazy view has no {what}"),
                span,
                "which elements it picks is not known before it is gone through".to_owned(),
            )
            .with_help(
                "`count()` gives how many it picks, and `clone()` an array of them, which \
                 has a `length`, `[i]` and every method of an array"
                    .to_owned(),
            ),
        );
        Type::Error
    }

    /// Reports a lazy view, written at `span`, that is printed.
    pub(super) fn lazy_view_not_printed(&mut self, span: Span) {
        let copy = Edit {
            span: Span::new(span.end, span.end),
            replacement: ".clone()".to_owned(),
        };
        let help = "`.clone()` gives an array of the elements it picks, which is printed";
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::InvalidOperand,
                "a lazy view is not printed".to_owned(),
                span,
                "which elements it picks is not known before it is gone through".to_owned(),
            )
            .with_fix(help.to_owned(), vec![copy]),
        );
    }

    /// Checks `id`, a lazy view, where `taker` takes it: a `const` holds
    /// one of a view with a name, and nothing else takes one.
    pub(super) fn lazy_view_taken(&mut self, id: ExprId, taker: Taker) {
        let span = self.tree.expr_span(id);
        let Taker::Constant(name) = taker else {
            let kept = match taker {
                Taker::Return => "returned",
                _ => "stored",
            };
            self.view_kept(span, kept);
            return;
        };
        let Some((from, test)) = self.picked_by(id) else {
            return;
        };
        if matches!(self.tree.expr(id), Expr::Call { .. }) {
            if self.unnamed_viewed_by(id).is_some() {
                self.view_named(id, span);
                return;
            }
            if !self.is_place(from) {
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::ViewOfUnnamedArray,
                        "the view this lazy view picks from has no name, and a `const` holds \
                         a lazy view of one that has"
                            .to_owned(),
                        self.tree.expr_span(from),
                        "made here, and gone through later".to_owned(),
                    )
                    .with_help(
                        "give the view a name of its own first, with a `const` on the line above"
                            .to_owned(),
                    ),
                );
                return;
            }
        }
        // The function is made again each time the lazy view is gone
        // through, so it is one that is the same each time.
        let is_parameter = match self.names.definition(test) {
            Some(Definition::Variable(held)) => self.parameters.contains(&held),
            _ => false,
        };
        if self.names.function_passed(self.tree, test).is_none() && !is_parameter {
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::InvalidOperand,
                    "a lazy view that a `const` holds picks with a function that stays the same"
                        .to_owned(),
                    self.tree.expr_span(test),
                    "a variable can be given another function before the view is gone through"
                        .to_owned(),
                )
                .with_help(
                    "write the function in the call, or name a declared function or a parameter"
                        .to_owned(),
                ),
            );
            return;
        }
        self.lazy_names.insert(name, test);
    }
}
