//! Views: the type `View<T>`, a part of an array where it is, and what
//! can be done with one. A view borrows the array, so it is held by a
//! `const` or a parameter and never stored.
// types #a-part-of-an-array-is-a-view

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::flow::Effect;
use crate::source::Span;
use crate::syntax::{self, Argument, Expr, ExprId, FunctionId, Name, TypeId, UnaryOp};

use super::checker::{Body, Checker};
use super::expression::Call;
use super::object::Taker;
use super::ty::{Type, ViewKind};

impl Checker<'_> {
    /// The type of a view of an array of the type `array`, or of what
    /// the view `array` is a view of, that writes or not.
    pub(super) fn view_of(&self, array: Type, writes: ViewKind) -> Type {
        match self.resolve(array) {
            Type::Array(array) | Type::View(array, _) => Type::View(array, writes),
            _ => Type::Error,
        }
    }

    /// Whether `function`, a method of the library, is called on a
    /// view, and whether it writes through it: one that only reads the
    /// elements does not.
    pub(super) fn receives_view(&mut self, function: FunctionId) -> Option<ViewKind> {
        self.signature(function);
        let this = self.names.receiver(function);
        let this = this.and_then(|this| self.variables.get(&this).copied());
        match this.map(|this| self.resolve(this)) {
            Some(Type::View(_, writes)) => Some(writes),
            _ => None,
        }
    }

    /// The type of the elements of `ty`, when it is an array or a view of
    /// one: what `[i]` and `for...of` give.
    pub(super) fn elements_of(&self, ty: Type) -> Option<Type> {
        match self.resolve(ty) {
            Type::Array(array) | Type::View(array, _) => Some(self.arrays.element(array)),
            _ => None,
        }
    }

    /// The type written as `View<T>`, which is the written type `id`.
    pub(super) fn view_type(&mut self, id: TypeId) -> Type {
        let span = self.tree.type_span(id);
        let syntax::Type::Name { args, .. } = self.tree.ty(id) else {
            unreachable!("a view type is written as a name");
        };
        let &[element] = &args[..] else {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeArguments,
                format!("`View` takes one type, and {} are written", args.len()),
                span,
                "the type of the elements goes in `<>`, as in `View<number>`".to_owned(),
            ));
            return Type::Error;
        };
        let allowed = self.view_allowed;
        self.view_allowed = false;
        let array = self.array_type(element);
        if !allowed {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::MovedOutOfBorrow,
                "a view borrows the array it is a part of, and cannot be stored or returned"
                    .to_owned(),
                span,
                "a view is the type of a `const` or a parameter alone".to_owned(),
            ));
            return Type::Error;
        }
        self.view_of(array, ViewKind::Reads)
    }

    /// Records that the call `id`, which names `callee`, gives a view
    /// of the type `view` of the object it is called on.
    pub(super) fn view_given(&mut self, id: ExprId, callee: ExprId, view: Type) {
        let effect = Effect {
            views: true,
            ..Effect::default()
        };
        self.effects.insert(callee, effect);
        // The view borrows under the name the call's result has.
        if let Some(result) = self.names.result(id) {
            self.variables.insert(result, view);
        }
    }

    /// The type of the call `id` of the method `name` on a view of the
    /// type `view`. `callee` is what the call names.
    pub(super) fn view_method_call(
        &mut self,
        body: &mut Body,
        (id, callee, used): (ExprId, ExprId, bool),
        (view, name): (Type, Name),
        args: &[Argument],
    ) -> Type {
        let text = self.tree.text(name.symbol);
        if text == "slice" {
            let number = Type::Number;
            self.library_arguments(body, id, name, &[number, number], 2, args);
            self.view_given(id, callee, view);
            return view;
        }
        if let "join" | "includes" | "indexOf" | "lastIndexOf" = text {
            let Type::View(array, _) = self.resolve(view) else {
                unreachable!("the method is called on a view");
            };
            let read = self.array_read(body, id, (Type::Array(array), name), args);
            return read.unwrap_or(Type::Error);
        }
        let Type::View(array, writes) = self.resolve(view) else {
            unreachable!("the method is called on a view");
        };
        // A `mut` view moves the elements of its array where they are.
        let in_library = body
            .function
            .is_some_and(|around| self.tree.is_library(around));
        let moves = match text {
            "reverse" => true,
            "sort" => args.is_empty(),
            "reorder" => in_library,
            _ => false,
        };
        if moves && writes == ViewKind::Writes {
            if text == "reorder" {
                let order = self.array_of(Type::Number);
                self.library_arguments(body, id, name, &[order], 0, args);
            } else if !self.sorts_as_written(body, id, (Type::Array(array), name), args) {
                return Type::Error;
            }
            let effect = Effect {
                changes: true,
                ..Effect::default()
            };
            self.effects.insert(callee, effect);
            if used {
                let what = format!("the view that `{text}` gives back");
                return self.unbuilt(self.tree.expr_span(id), &what);
            }
            return Type::Void;
        }
        // A method of the library is called on a view as it is on an
        // array: one that only reads on any view, and one that writes
        // on a `mut` view.
        let receives = match self.names.array_method(name.symbol) {
            Some(function) => self.receives_view(function).map(|needs| (function, needs)),
            None => None,
        };
        if let Some((function, needs)) = receives
            && (needs == ViewKind::Reads || writes == ViewKind::Writes)
        {
            let element = self.elements_of(view).unwrap_or(Type::Error);
            if text == "filter" && self.holds_object(element) {
                return self.unbuilt(name.span, "a view of the elements a function picks");
            }
            if let ("reduce", [_]) = (text, args) {
                let span = self.tree.expr_span(id);
                return self.unbuilt(span, "`reduce` with no value to start from");
            }
            let call = Call {
                span: self.tree.expr_span(id),
                callee_span: name.span,
                function,
                id,
                used,
            };
            return self.call_function(body, call, args);
        }
        // A function written in the call has no parameter types without
        // a method to take them from, and one error is enough.
        let written =
            |argument: &&Argument| !matches!(self.tree.expr(argument.value), Expr::Function(_));
        let values: Vec<ExprId> = args.iter().filter(written).map(|arg| arg.value).collect();
        for value in values {
            self.value(body, value);
        }
        let described = self.described(view);
        let diagnostic = Diagnostic::new(
            ErrorName::UnknownMember,
            format!("{described} has no `{text}`"),
            name.span,
            "a view has `length`, `[i]`, `for...of`, `slice`, `clone` and the methods of an \
             array that only read"
                .to_owned(),
        );
        let changes = matches!(
            text,
            "push" | "pop" | "shift" | "unshift" | "sort" | "reverse" | "splice"
        );
        let diagnostic = match (text, writes) {
            ("reverse" | "sort", ViewKind::Reads) => diagnostic.with_help(format!(
                "`{text}` moves the elements of the array, which a `mut` view does: put \
                 `mut` where the view is made, as in `mut numbers.slice(1, 3)`"
            )),
            _ if changes => diagnostic.with_help(
                "a view does not change how many elements its array has: call it on the \
                 array, or on an array of its own that `.clone()` gives"
                    .to_owned(),
            ),
            _ => diagnostic,
        };
        self.diagnostics.push(diagnostic);
        Type::Error
    }

    /// The type of `mut operand`, the expression `id`: a `mut` view of
    /// the array that `operand` is or makes a view of.
    pub(super) fn mut_view(&mut self, body: &mut Body, id: ExprId, operand: ExprId) -> Type {
        let found = self.expr(body, operand);
        let span = self.tree.expr_span(id);
        match self.resolve(found) {
            Type::Error => Type::Error,
            Type::Array(array) => Type::View(array, ViewKind::Writes),
            Type::View(_, ViewKind::Writes) => found,
            Type::View(array, ViewKind::Reads) if self.makes_mut_view(operand) => {
                let view = Type::View(array, ViewKind::Writes);
                // The view borrows under the name the call's result has.
                if let Some(result) = self.names.result(operand) {
                    self.variables.insert(result, view);
                }
                view
            }
            Type::View(..) => {
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::InvalidOperand,
                        "`mut` goes in front of what makes a view, and this view is made already"
                            .to_owned(),
                        span,
                        "a view made without `mut` stays one".to_owned(),
                    )
                    .with_help(
                        "put `mut` where the view is made, as in `mut numbers.slice(1, 3)`"
                            .to_owned(),
                    ),
                );
                Type::Error
            }
            found => {
                let described = self.described(found);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!("`mut` makes a view that writes to an array, and this is {described}"),
                    span,
                    format!("{described} has no elements to write to"),
                ));
                Type::Error
            }
        }
    }

    /// Whether `id` is a call of `slice` on an array or on a `mut` view,
    /// which `mut` in front of it makes a `mut` view of.
    fn makes_mut_view(&self, id: ExprId) -> bool {
        let Expr::Call { callee, .. } = self.tree.expr(id) else {
            return false;
        };
        let Expr::Member { object, name, .. } = self.tree.expr(*callee) else {
            return false;
        };
        let on = self.exprs.get(object).map(|&on| self.resolve(on));
        self.tree.text(name.symbol) == "slice"
            && matches!(on, Some(Type::Array(_) | Type::View(_, ViewKind::Writes)))
    }

    /// Reports `id`, a `found`, given where a `mut` view is asked for.
    pub(super) fn mut_view_wanted(&mut self, id: ExprId, found: Type) {
        let span = self.tree.expr_span(id);
        let described = self.described(found);
        let help = match self.resolve(found) {
            Type::Array(_) => {
                "put `mut` in front of the array, which gives a `mut` view of all of it"
            }
            _ => "put `mut` where the view is made, as in `mut numbers.slice(1, 3)`",
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("expected a `mut` view, found {described}"),
                span,
                "what takes this writes to the array through it".to_owned(),
            )
            .with_help(help.to_owned()),
        );
    }

    /// Reports `view[i] = value`, where `target` is the `view[i]` and
    /// `view` the expression in front of the `[`.
    pub(super) fn element_of_view_assigned(&mut self, target: ExprId, view: ExprId) {
        let span = self.tree.expr_span(target);
        let name = self.path_text(view);
        let name = name.unwrap_or_else(|| "the view".to_owned());
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::NotAssignable,
                "an element of a view cannot be given a new value".to_owned(),
                span,
                "a view does not write to the array it is a part of".to_owned(),
            )
            .with_help(format!(
                "`{name}.clone()` gives an array of its own to change, and a `mut` view \
                 writes to the array"
            )),
        );
    }

    /// An array with no name that the view `id` is a view of, when it
    /// is one of such an array: `load()` in `load().slice(1).slice(0, 2)`
    /// and in `tail(load())`, where `tail` gives back a view of what it
    /// is passed.
    pub(super) fn unnamed_viewed_by(&self, id: ExprId) -> Option<ExprId> {
        let found = self.exprs.get(&id).map(|&found| self.resolve(found));
        let is_view = matches!(found, Some(Type::View(..)));
        match self.tree.expr(id) {
            Expr::Unary {
                op: UnaryOp::Mut,
                operand,
            } => self.unnamed_viewed_by(*operand),
            Expr::Call { callee, args, .. } if is_view => {
                let receiver = match self.tree.expr(*callee) {
                    Expr::Member { object, .. } => Some(*object),
                    _ => None,
                };
                let passed = args.iter().map(|argument| argument.value);
                let mut from = receiver.into_iter().chain(passed).filter(|&from| {
                    let from = self.exprs.get(&from).map(|&from| self.resolve(from));
                    matches!(
                        from,
                        Some(Type::Array(_) | Type::View(..) | Type::Object(_))
                    )
                });
                from.find_map(|from| self.unnamed_viewed_by(from))
            }
            _ if self.is_place(id) || is_view => None,
            _ => Some(id),
        }
    }

    /// Checks `id` where `taker` takes it as a `ty`, when it is a view
    /// or is taken as one. Returns whether it is: nothing takes a view
    /// for good.
    pub(super) fn view_taken(&mut self, id: ExprId, ty: Type, taker: Taker) -> bool {
        let found = self.exprs.get(&id).copied().unwrap_or(ty);
        let is_view = |ty: Type| matches!(self.resolve(ty), Type::View(..));
        if !is_view(found) && !is_view(ty) {
            return false;
        }
        // types #a-part-of-an-array-is-a-view
        if matches!(taker, Taker::Constant(_)) {
            self.effects.entry(id).or_default().views = true;
        }
        if let Type::View(_, ViewKind::Picks) = self.resolve(found) {
            self.lazy_view_taken(id, taker);
            return true;
        }
        let span = self.tree.expr_span(id);
        match taker {
            Taker::Constant(_) => self.view_named(id, span),
            Taker::Declaration | Taker::Default | Taker::Place => {
                self.view_kept(span, "stored");
            }
            // What a returned view borrows from is checked with the
            // other results of the function.
            Taker::Return => {}
        }
        true
    }

    /// Reports `value`, a view that a function returns of an array that
    /// is the function's own.
    pub(super) fn view_outlives(&mut self, value: ExprId) {
        let span = self.tree.expr_span(value);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::ViewOutlivesArray,
                "this view is of an array that is gone when the function returns".to_owned(),
                span,
                "the function was not passed the array this is a view of".to_owned(),
            )
            .with_help(
                "return the array itself, or a copy of the part with `.clone()`, and write \
                 the result type as an array"
                    .to_owned(),
            ),
        );
    }

    /// Checks `const name = id`, where `id` is a view: the array it is
    /// a view of has to outlast the statement.
    pub(super) fn view_named(&mut self, id: ExprId, span: Span) {
        let Some(array) = self.unnamed_viewed_by(id) else {
            return;
        };
        let copy = Edit {
            span: Span::new(span.end, span.end),
            replacement: ".clone()".to_owned(),
        };
        let help = "give the array a name of its own first, with a `const` on the line above, \
                    or keep a copy of the part with `.clone()`";
        let found = self.exprs.get(&array).map(|&found| self.resolve(found));
        let (what, help) = match found {
            Some(Type::Array(_)) => ("array", help),
            _ => (
                "value",
                "give the value a name of its own first, with a `const` on the line above, \
                 or keep a copy of what the view shows with `.clone()`",
            ),
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::ViewOfUnnamedArray,
                format!(
                    "the {what} this is a view of has no name, and is gone when the statement ends"
                ),
                self.tree.expr_span(array),
                format!("nothing holds this {what} after the statement"),
            )
            .with_fix(help.to_owned(), vec![copy]),
        );
    }

    /// Reports a view, written at `span`, that is `kept` where an array
    /// of its own is asked for.
    pub(super) fn view_kept(&mut self, span: Span, kept: &str) {
        // Where the place asks for an array, the view is reported once.
        let reported = |diagnostic: &Diagnostic| {
            diagnostic.name == ErrorName::MovedOutOfBorrow && diagnostic.primary.span == span
        };
        if self.diagnostics.iter().any(reported) {
            return;
        }
        let copy = Edit {
            span: Span::new(span.end, span.end),
            replacement: ".clone()".to_owned(),
        };
        let help = "`.clone()` gives an array of the same elements to keep";
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::MovedOutOfBorrow,
                format!("a view borrows the array it is a part of, and cannot be {kept}"),
                span,
                "a view is held by a `const` or a parameter".to_owned(),
            )
            .with_fix(help.to_owned(), vec![copy]),
        );
    }
}
