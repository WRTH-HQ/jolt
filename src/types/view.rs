//! Views: the type `View<T>`, a part of an array where it is, and what
//! can be done with one. A view borrows the array, so it is held by a
//! `const` or a parameter and never stored.
// types #a-part-of-an-array-is-a-view

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::flow::Effect;
use crate::source::Span;
use crate::syntax::{self, Argument, Expr, ExprId, FunctionId, Name, TypeId};

use super::checker::{Body, Checker};
use super::expression::Call;
use super::object::Taker;
use super::ty::Type;

impl Checker<'_> {
    /// The type of a view of an array of the type `array`.
    pub(super) fn view_of(&self, array: Type) -> Type {
        match self.resolve(array) {
            Type::Array(array) | Type::View(array) => Type::View(array),
            _ => Type::Error,
        }
    }

    /// Whether `function`, a method of the library, is called on a view:
    /// it only reads the elements.
    pub(super) fn reads_view(&mut self, function: FunctionId) -> bool {
        self.signature(function);
        let this = self.names.receiver(function);
        let this = this.and_then(|this| self.variables.get(&this).copied());
        matches!(this.map(|this| self.resolve(this)), Some(Type::View(_)))
    }

    /// The type of the elements of `ty`, when it is an array or a view of
    /// one: what `[i]` and `for...of` give.
    pub(super) fn elements_of(&self, ty: Type) -> Option<Type> {
        match self.resolve(ty) {
            Type::Array(array) | Type::View(array) => Some(self.arrays.element(array)),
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
        self.view_of(array)
    }

    /// Records that the call `id`, which names `callee`, gives a view
    /// of the type `view` of the object it is called on.
    pub(super) fn view_given(&mut self, id: ExprId, callee: ExprId, view: Type) {
        let effect = Effect {
            changes: false,
            keeps: false,
            views: true,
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
        if let "join" | "includes" | "indexOf" | "lastIndexOf" | "at" = text {
            let Type::View(array) = self.resolve(view) else {
                unreachable!("the method is called on a view");
            };
            let read = self.array_read(body, id, (Type::Array(array), name), args);
            return read.unwrap_or(Type::Error);
        }
        // A method of the library that only reads is called on a view
        // as it is on an array.
        if let Some(function) = self.names.array_method(name.symbol)
            && self.reads_view(function)
        {
            let element = self.elements_of(view).unwrap_or(Type::Error);
            if let "filter" | "find" = text
                && self.holds_object(element)
            {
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
        for argument in args {
            self.value(body, argument.value);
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
        let diagnostic = if changes {
            diagnostic.with_help(
                "a view does not change the array it is a part of: call it on the array, \
                 or on an array of its own that `.clone()` gives"
                    .to_owned(),
            )
        } else {
            diagnostic
        };
        self.diagnostics.push(diagnostic);
        Type::Error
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

    /// The array a view is a view of: `numbers` in
    /// `numbers.slice(1).slice(0, 2)`. `None` where `id` is no call of
    /// `slice`.
    fn viewed_by(&self, id: ExprId) -> Option<ExprId> {
        let Expr::Call { callee, .. } = self.tree.expr(id) else {
            return None;
        };
        let Expr::Member { object, name, .. } = self.tree.expr(*callee) else {
            return None;
        };
        if self.tree.text(name.symbol) != "slice" {
            return None;
        }
        Some(self.viewed_by(*object).unwrap_or(*object))
    }

    /// Checks `id` where `taker` takes it as a `ty`, when it is a view
    /// or is taken as one. Returns whether it is: nothing takes a view
    /// for good.
    pub(super) fn view_taken(&mut self, id: ExprId, ty: Type, taker: Taker) -> bool {
        let found = self.exprs.get(&id).copied().unwrap_or(ty);
        let is_view = |ty: Type| matches!(self.resolve(ty), Type::View(_));
        if !is_view(found) && !is_view(ty) {
            return false;
        }
        let span = self.tree.expr_span(id);
        match taker {
            Taker::Constant(_) => self.view_named(id, span),
            Taker::Declaration | Taker::Default | Taker::Place => {
                self.view_kept(span, "stored");
            }
            Taker::Return => self.view_kept(span, "returned"),
        }
        true
    }

    /// Checks `const name = id`, where `id` is a view: the array it is
    /// a view of has to outlast the statement.
    fn view_named(&mut self, id: ExprId, span: Span) {
        let Some(array) = self.viewed_by(id) else {
            return;
        };
        if self.is_place(array) {
            return;
        }
        let copy = Edit {
            span: Span::new(span.end, span.end),
            replacement: ".clone()".to_owned(),
        };
        let help = "give the array a name of its own first, with a `const` on the line above, \
                    or keep a copy of the part with `.clone()`";
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::ViewOfUnnamedArray,
                "the array this is a view of has no name, and is gone when the statement ends"
                    .to_owned(),
                self.tree.expr_span(array),
                "nothing holds this array after the statement".to_owned(),
            )
            .with_fix(help.to_owned(), vec![copy]),
        );
    }

    /// Reports a view, written at `span`, that is `kept` where an array
    /// of its own is asked for.
    pub(super) fn view_kept(&mut self, span: Span, kept: &str) {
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
