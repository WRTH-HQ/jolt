//! Arrays: the type `T[]`, an array as it is written, its elements by
//! their number, its length, the methods that change it, and `for...of`.
// types #arrays-map-and-set

use std::collections::HashMap;

use crate::flow::Effect;
use crate::names::{Definition, Global};
use jolt_syntax::diagnostic::{Diagnostic, Edit, ErrorName};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{
    Argument, ArrayPatternElement, Expr, ExprId, FunctionId, ItemKind, Name, Pattern, PatternId,
    Property, PropertyName, Stmt, StmtId, TypeId, UnaryOp,
};

use super::checker::{Body, Checker};
use super::expression::{Call, Side};
use super::object::Taker;
use super::ty::{Array, Integer, Type, ViewKind};

/// How a pre-sized array is built in a single allocation.
#[derive(Debug, Clone, Copy)]
pub enum ArrayMake {
    Fill {
        count: ExprId,
        value: ExprId,
    },
    FromLength {
        count: ExprId,
        function: FunctionId,
    },
    FromIterable {
        source: ExprId,
        function: FunctionId,
    },
}

/// Every array type of a program, each by the type of its elements.
#[derive(Debug, Default)]
pub struct Arrays {
    elements: Vec<Type>,
    by_element: HashMap<Type, Array>,
}

impl Arrays {
    fn of(&mut self, element: Type) -> Array {
        if let Some(&array) = self.by_element.get(&element) {
            return array;
        }
        let array = Array::new(self.elements.len());
        self.elements.push(element);
        self.by_element.insert(element, array);
        array
    }

    pub(super) fn element(&self, array: Array) -> Type {
        self.elements[array.index()]
    }
}

impl Checker<'_> {
    pub(super) fn array_of(&mut self, element: Type) -> Type {
        match self.resolve(element) {
            Type::Error => Type::Error,
            // A whole number that nothing has decided is a `number`: an
            // array has one type of element from where it is made.
            Type::Undecided(open) => {
                let decided = self.decisions.unforced(open);
                self.decisions.decide(open, decided);
                Type::Array(self.arrays.of(decided))
            }
            element => Type::Array(self.arrays.of(element)),
        }
    }

    pub(super) fn element_of(&self, ty: Type) -> Option<Type> {
        match self.resolve(ty) {
            Type::Array(array) => Some(self.arrays.element(array)),
            _ => None,
        }
    }

    pub(super) fn array_in_choice(&self, ty: Type, in_choice: bool) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.array_in_choice_seen(ty, in_choice, &mut seen)
    }

    fn array_in_choice_seen(
        &self,
        ty: Type,
        in_choice: bool,
        seen: &mut std::collections::HashSet<(super::ty::Object, bool)>,
    ) -> bool {
        match self.resolve(ty) {
            Type::Array(array) => {
                in_choice || self.array_in_choice_seen(self.arrays.element(array), false, seen)
            }
            Type::FixedArray(fixed) => {
                self.array_in_choice_seen(self.fixed_arrays.element(fixed), in_choice, seen)
            }
            Type::Object(object) => {
                if !seen.insert((object, in_choice)) {
                    return false;
                }
                let mut fields = self.objects.fields(object).iter();
                fields.any(|field| self.array_in_choice_seen(field.ty, in_choice, seen))
            }
            Type::Optional(optional) => {
                self.array_in_choice_seen(self.optionals.inner(optional), true, seen)
            }
            Type::Union(union) => {
                let mut members = self.unions.members(union).iter();
                members.any(|&member| self.array_in_choice_seen(member, true, seen))
            }
            _ => false,
        }
    }

    // objects #equality
    pub(super) fn array_compared_with(&self, compared: Type, id: ExprId) -> Option<Type> {
        if !matches!(self.tree.expr(id), Expr::Array(_)) {
            return None;
        }
        let compared = self.without_null(compared);
        let is_tuple = matches!(
            self.resolve(compared),
            Type::Object(object) if self.objects.is_tuple(object)
        );
        (matches!(self.resolve(compared), Type::Array(_) | Type::FixedArray(_)) || is_tuple)
            .then_some(compared)
    }

    pub(super) fn array_type(&mut self, element: TypeId) -> Type {
        let span = self.tree.type_span(element);
        self.indirection_depth += 1;
        let elem_ty = self.written_type(element);
        self.indirection_depth -= 1;
        let element = match elem_ty {
            Type::Void => self.no_value_type(span),
            element => element,
        };
        self.array_of(element)
    }

    pub(super) fn array_written(
        &mut self,
        body: &mut Body,
        id: ExprId,
        elements: &[Argument],
        expected: Option<Type>,
    ) -> Type {
        let span = self.tree.expr_span(id);
        let expected = expected.map(|expected| self.without_null(expected));
        if let Some(Type::Object(tuple)) = expected.map(|expected| self.resolve(expected))
            && self.objects.is_tuple(tuple)
        {
            return self.tuple_written(body, span, elements, tuple);
        }
        if let Some(Type::FixedArray(fixed)) = expected.map(|expected| self.resolve(expected)) {
            return self.fixed_array_written(body, span, elements, fixed);
        }
        let mut holds = expected.and_then(|expected| self.element_of(expected));
        let Some(first) = elements.first() else {
            return match holds {
                Some(element) => self.array_of(element),
                None => {
                    self.diagnostics.push(
                        Diagnostic::new(
                            ErrorName::VariableNeedsType,
                            "an array with no elements does not say what it holds".to_owned(),
                            span,
                            "the type of its elements is not known here".to_owned(),
                        )
                        .with_help(
                            "write the type where the array goes, as in `const names: string[] = []`"
                                .to_owned(),
                        ),
                    );
                    Type::Error
                }
            };
        };
        let first_span = self.tree.expr_span(first.value);
        for element in elements {
            if element.spread {
                holds = self.spread_into_array(body, element.value, holds, first_span);
                continue;
            }
            match holds {
                Some(element_type) => {
                    let fits = self.expect(body, element.value, element_type, |described| {
                        (first_span, format!("the array holds {described}"))
                    });
                    if fits {
                        self.takes(element.value, element_type, Taker::Place);
                    }
                }
                None => {
                    let found = self.value(body, element.value);
                    self.takes(element.value, found, Taker::Place);
                    holds = Some(found);
                }
            }
        }
        match holds {
            Some(element) => self.array_of(element),
            None => Type::Error,
        }
    }

    fn spread_into_array(
        &mut self,
        body: &mut Body,
        value: ExprId,
        holds: Option<Type>,
        first_span: Span,
    ) -> Option<Type> {
        let span = self.tree.expr_span(value);
        let wanted = holds.map(|element| self.array_of(element));
        let found = self.value_for(body, value, wanted);
        let found = self.resolve(found);
        let element = match found {
            Type::Error => return holds,
            Type::Array(array) | Type::View(array, ViewKind::Reads | ViewKind::Writes) => {
                self.arrays.element(array)
            }
            // types #strings
            Type::String => Type::String,
            _ => {
                let described = self.described(found);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::InvalidOperand,
                        format!(
                            "`...` in an array takes the elements of an array or the \
                             characters of a string, and this is {described}"
                        ),
                        span,
                        format!("this is {described}"),
                    )
                    .with_help("write the value without `...` to make it one element".to_owned()),
                );
                return holds;
            }
        };
        if let Some(wanted) = holds
            && self.resolve(wanted) != self.resolve(element)
        {
            let (wanted, found) = (self.described(wanted), self.described(element));
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!(
                        "the array holds {wanted}, and `...` puts in elements that are each {found}"
                    ),
                    span,
                    format!("its elements are each {found}"),
                )
                .with_secondary(first_span, format!("the array holds {wanted}")),
            );
            return holds;
        }
        if self.holds_object(element) {
            self.takes(value, found, Taker::Place);
            let effect = Effect {
                takes: true,
                ..Effect::default()
            };
            self.effects.insert(value, effect);
        }
        Some(element)
    }

    fn tuple_written(
        &mut self,
        body: &mut Body,
        span: Span,
        elements: &[Argument],
        tuple: crate::types::Object,
    ) -> Type {
        let fields = self.objects.fields(tuple).to_vec();
        let described = self.described(Type::Object(tuple));
        if elements.len() != fields.len() {
            for element in elements {
                self.value(body, element.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!(
                    "{described} has {} elements, and this has {}",
                    fields.len(),
                    elements.len()
                ),
                span,
                format!("expected {} elements", fields.len()),
            ));
            return Type::Error;
        }
        for (index, (element, field)) in elements.iter().zip(&fields).enumerate() {
            if element.spread {
                self.value(body, element.value);
                self.unbuilt(self.tree.expr_span(element.value), "spreading into a tuple");
                continue;
            }
            let fits = self.expect(body, element.value, field.ty, |want| {
                (span, format!("element {index} of {described} is {want}"))
            });
            if fits {
                self.takes(element.value, field.ty, Taker::Place);
            }
        }
        Type::Object(tuple)
    }

    pub(super) fn indexed(
        &mut self,
        body: &mut Body,
        id: ExprId,
        object: ExprId,
        index: ExprId,
    ) -> Type {
        let found = self.expr(body, object);
        if let Some(&reached) = self.chains.get(&object)
            && !matches!(self.resolve(reached), Type::Optional(_))
        {
            let before = body.known.clone();
            let elem = self.indexed_on(body, id, reached, index);
            body.known.retain(|fact| before.contains(fact));
            if elem == Type::Error {
                return Type::Error;
            }
            self.chains.insert(id, elem);
            return self.optional(elem);
        }
        let elem = self.indexed_on(body, id, found, index);
        if elem == Type::Error {
            return Type::Error;
        }
        self.narrowed(body, id, elem)
    }

    pub(super) fn optional_indexed(
        &mut self,
        body: &mut Body,
        id: ExprId,
        object: ExprId,
        index: ExprId,
    ) -> Type {
        let ty = self.value_before_null_check(body, object);
        let inner = match self.resolve(ty) {
            Type::Optional(optional) => self.optionals.inner(optional),
            Type::Error => {
                self.value(body, index);
                return Type::Error;
            }
            ty => {
                self.value(body, index);
                let rule = "`?.[` reads an element unless the value is `null`";
                return self.never_null(object, ty, rule, "write `[` in place of `?.[`");
            }
        };
        let before = body.known.clone();
        let elem = self.indexed_on(body, id, inner, index);
        body.known.retain(|fact| before.contains(fact));
        if elem == Type::Error {
            return Type::Error;
        }
        self.chains.insert(id, elem);
        self.optional(elem)
    }

    fn indexed_on(&mut self, body: &mut Body, id: ExprId, found: Type, index: ExprId) -> Type {
        let span = self.tree.expr_span(id);
        if let Type::Object(tuple) = self.resolve(found)
            && self.objects.is_tuple(tuple)
        {
            let Some(slot) = self.tuple_index(body, tuple, index) else {
                return Type::Error;
            };
            return self.objects.fields(tuple)[slot].ty;
        }
        if let Type::Pointer(pointer) = self.resolve(found) {
            return self.pointer_index(body, span, pointer, index);
        }
        let element = self.elements_of(found);
        self.array_index(body, index);
        // types #a-part-of-an-array-is-a-view
        if let Type::View(_, ViewKind::Picks) = self.resolve(found) {
            return self.not_of_lazy_view(span, "element to read by its number");
        }
        match (element, self.resolve(found)) {
            (Some(element), _) => element,
            (None, Type::Error) => Type::Error,
            (None, Type::String) => {
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::InvalidOperand,
                        "a character of a string is not read by its number".to_owned(),
                        span,
                        "a string is not indexed".to_owned(),
                    )
                    .with_help(
                        "`for...of` goes through the characters, and `first(n)` gives the \
                         first `n` of them"
                            .to_owned(),
                    ),
                );
                Type::Error
            }
            (None, found) => {
                let described = self.described(found);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!(
                        "an element is read from an array with `[...]`, and this is {described}"
                    ),
                    span,
                    format!("{described} has no elements"),
                ));
                Type::Error
            }
        }
    }

    pub(super) fn array_index(&mut self, body: &mut Body, index: ExprId) {
        let found = self.value(body, index);
        let found = self.resolve(found);
        let is_number = matches!(
            found,
            Type::Number | Type::Integer(_) | Type::Undecided(_) | Type::Error
        );
        if !is_number {
            let described = self.described(found);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("an element of an array has a number, and this is {described}"),
                self.tree.expr_span(index),
                format!("this is {described}"),
            ));
        }
    }

    pub(super) fn array_member(&mut self, ty: Type, name: Name) -> Type {
        let text = self.tree.text(name.symbol);
        if let Type::View(_, ViewKind::Picks) = self.resolve(ty) {
            return self.not_of_lazy_view(name.span, &format!("`{text}`"));
        }
        if text == "length" {
            return Type::Number;
        }
        let described = self.described(ty);
        self.diagnostics.push(Diagnostic::new(
            ErrorName::UnknownMember,
            format!("{described} has no field `{text}`"),
            name.span,
            "an array has `length` and its methods".to_owned(),
        ));
        Type::Error
    }

    /// The type of the call `id` of `object.name(args)` where `object` is
    /// an array. `callee` is what the call names, and `used` whether
    /// something uses what it gives. `None` when `object` is no array,
    /// with it checked.
    pub(super) fn array_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (object, name): (ExprId, Name),
        (callee, used): (ExprId, bool),
        args: &[Argument],
    ) -> Option<Type> {
        let found = self.exprs.get(&object).copied()?;
        if let Type::View(_, ViewKind::Picks) = self.resolve(found) {
            let call = (id, callee, used);
            return Some(self.lazy_method_call(body, call, (object, name), args));
        }
        if self.tree.text(name.symbol) == "filter" && self.elements_of(found).is_some() {
            return Some(self.lazy_view(body, (id, callee), (object, name), args));
        }
        if let Type::View(..) = self.resolve(found) {
            let call = (id, callee, used);
            return Some(self.view_method_call(body, call, (found, name), args));
        }
        let element = self.element_of(found)?;
        if let Some(read) = self.array_read(body, id, (found, name), args) {
            if let Type::View(..) = self.resolve(read) {
                self.view_given(id, callee, read);
            }
            return Some(read);
        }
        let text = self.tree.text(name.symbol);
        let span = self.tree.expr_span(id);
        // concurrency #tasks-cannot-outlive-their-owner
        // A promise goes into an array of promises, and none is read out.
        if matches!(text, "push" | "pop" | "shift") {
            self.promise_arrays_used.insert(object);
        }
        // A method that takes a function is a function of the library,
        // written in Jolt and called with the array as its `this`.
        // `sort` with nothing to compare with puts strings in order, and
        // is not written in Jolt.
        let is_plain_sort = text == "sort" && args.is_empty();
        // What goes through a lazy view is reached through one.
        let method = self.names.array_method(name.symbol);
        let method = method.filter(|_| !text.ends_with("Picked"));
        if let (Some(function), false) = (method, is_plain_sort) {
            let gives_on = text == "sort" && used;
            if gives_on && self.path(object).is_some() {
                return Some(self.nothing_given_back(object, name));
            }
            if let ("reduce", [_]) = (text, args) {
                return Some(self.unbuilt(span, "`reduce` with no value to start from"));
            }
            // A method that only reads takes a view, and is given the
            // array as a view of all of it.
            if let Some(writes) = self.receives_view(function) {
                let all = self.view_of(found, writes);
                self.conversions.insert(object, all);
            }
            let call = Call {
                span,
                callee_span: name.span,
                function,
                id,
                used,
            };
            let result = self.call_function(body, call, args);
            return Some(if gives_on { found } else { result });
        }
        // Whether the array keeps what the method is passed, and what
        // the method gives.
        let (keeps, result) = match text {
            "push" | "unshift" => {
                for argument in args {
                    if argument.spread {
                        let found = self.value(body, argument.value);
                        let found = self.resolve(found);
                        let spread_span = self.tree.expr_span(argument.value);
                        if let Type::View(_, ViewKind::Picks) = found {
                            self.not_of_lazy_view(spread_span, "elements to spread");
                            continue;
                        }
                        match self.elements_of(found) {
                            Some(spread_elem)
                                if self.resolve(spread_elem) == self.resolve(element) =>
                            {
                                if self.holds_object(element) {
                                    self.takes(argument.value, found, Taker::Place);
                                    let effect = Effect {
                                        takes: true,
                                        ..Effect::default()
                                    };
                                    self.effects.insert(argument.value, effect);
                                }
                            }
                            Some(spread_elem) => {
                                let (want, got) =
                                    (self.described(element), self.described(spread_elem));
                                self.diagnostics.push(Diagnostic::new(
                                    ErrorName::TypeMismatch,
                                    format!(
                                        "the array holds {want}, and `...` spreads elements that \
                                         are each {got}"
                                    ),
                                    spread_span,
                                    format!("its elements are each {got}"),
                                ));
                            }
                            None if found == Type::Error => {}
                            None => {
                                let described = self.described(found);
                                self.diagnostics.push(Diagnostic::new(
                                    ErrorName::InvalidOperand,
                                    format!(
                                        "`...` takes an array or view, and this is {described}"
                                    ),
                                    spread_span,
                                    format!("this is {described}"),
                                ));
                            }
                        }
                        continue;
                    }
                    let fits = self.expect(body, argument.value, element, |described| {
                        (name.span, format!("the array holds {described}"))
                    });
                    if fits {
                        self.takes(argument.value, element, Taker::Place);
                    }
                }
                (true, Type::Number)
            }
            "pop" | "shift" => {
                for argument in args {
                    self.value(body, argument.value);
                }
                if !args.is_empty() {
                    let end = if text == "pop" { "last" } else { "first" };
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::WrongArgumentCount,
                        format!("`{text}` takes no argument"),
                        span,
                        format!("it takes the {end} element off the array"),
                    ));
                }
                (false, self.optional(element))
            }
            "drain" => {
                for argument in args {
                    self.value(body, argument.value);
                }
                if !args.is_empty() {
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::WrongArgumentCount,
                        "`drain` takes no argument".to_owned(),
                        span,
                        "it takes every element out of the array and leaves it empty".to_owned(),
                    ));
                }
                (false, found)
            }
            // The library moves the elements of an array it has sorted
            // the numbers of.
            "reorder"
                if body
                    .function
                    .is_some_and(|around| self.tree.is_library(around)) =>
            {
                let order = self.array_of(Type::Number);
                self.library_arguments(body, id, name, &[order], 0, args);
                (false, Type::Void)
            }
            "reverse" | "sort" => {
                if !self.sorts_as_written(body, id, (found, name), args) {
                    return Some(Type::Error);
                }
                if used && self.path(object).is_some() {
                    return Some(self.nothing_given_back(object, name));
                }
                (false, if used { found } else { Type::Void })
            }
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                return Some(self.unbuilt(name.span, &format!("the method `{text}` of an array")));
            }
        };
        let effect = Effect {
            changes: true,
            keeps,
            ..Effect::default()
        };
        self.effects.insert(callee, effect);
        self.changed_in_place(body, object);
        Some(result)
    }

    /// Checks what the call `id` of `reverse` or `sort`, named `name`, on
    /// an array of the type `array` is passed, and returns whether the
    /// call can be compiled. `sort` on its own puts strings in order, and
    /// asks for a function that compares for any other elements.
    pub(super) fn sorts_as_written(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (array, name): (Type, Name),
        args: &[Argument],
    ) -> bool {
        let text = self.tree.text(name.symbol);
        let before = self.diagnostics.len();
        self.library_arguments(body, id, name, &[], 0, args);
        let element = self.element_of(array).map(|element| self.resolve(element));
        if text == "sort" && !matches!(element, Some(Type::String | Type::Error)) {
            let described = self.described(array);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::WrongArgumentCount,
                    format!(
                        "`sort` with no function that compares puts strings in order, and \
                         this is {described}"
                    ),
                    name.span,
                    "what comes first is not said".to_owned(),
                )
                .with_help(
                    "pass a function that compares two elements, as in \
                     `sort((a, b) => a - b)` for numbers"
                        .to_owned(),
                ),
            );
        }
        self.diagnostics.len() == before
    }

    fn nothing_given_back(&mut self, object: ExprId, name: Name) -> Type {
        let text = self.tree.text(name.symbol);
        let array = self.path_text(object);
        let array = array.unwrap_or_else(|| "the array".to_owned());
        let span = self.tree.expr_span(object).to(name.span);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::NoValue,
                format!("`{text}` changes `{array}` itself and gives nothing back"),
                span,
                "no new array is made here".to_owned(),
            )
            .with_help(format!(
                "call `{array}.{text}({given})` in a statement of its own and use `{array}` \
                 after it, or change a copy: `{array}.clone().{text}({given})` gives the copy on",
                given = if text == "sort" { "..." } else { "" }
            )),
        );
        Type::Error
    }

    /// The type of the call `id` of `name(args)` on an array of the type
    /// `array`, where `name` is a method that leaves the array as it is.
    /// `None` for any other method.
    pub(super) fn array_read(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (array, name): (Type, Name),
        args: &[Argument],
    ) -> Option<Type> {
        let element = self.element_of(array)?;
        let text = self.tree.text(name.symbol);
        let number = Type::Number;
        let result = match text {
            // The elements as one string, with the text of `args`, or
            // a comma, between them.
            "join" => {
                self.library_arguments(body, id, name, &[Type::String], 1, args);
                let has_text = matches!(
                    self.resolve(element),
                    Type::String | Type::Number | Type::F32 | Type::Integer(_) | Type::Boolean
                );
                if !has_text {
                    let described = self.described(array);
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::InvalidOperand,
                        format!(
                            "`join` takes an array of strings, numbers or `boolean`s, and \
                             this is {described}"
                        ),
                        name.span,
                        "the elements have no text".to_owned(),
                    ));
                    return Some(Type::Error);
                }
                Type::String
            }
            "includes" | "indexOf" | "lastIndexOf" => {
                self.library_arguments(body, id, name, &[element], 0, args);
                if self.function_in(element) {
                    let described = self.described(element);
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::InvalidOperand,
                        format!(
                            "`{text}` compares the elements, and a value that holds a function \
                             cannot be compared: the elements are each {described}"
                        ),
                        name.span,
                        "nothing to compare the elements by".to_owned(),
                    ));
                    return Some(Type::Error);
                }
                if text == "includes" {
                    Type::Boolean
                } else {
                    let isize = Integer::named("isize").expect("`isize` is a sized integer");
                    self.optional(Type::Integer(isize))
                }
            }
            "slice" | "view" => {
                self.library_arguments(body, id, name, &[number, number], 2, args);
                self.view_of(array, ViewKind::Reads)
            }
            "pointer" => {
                self.library_arguments(body, id, name, &[], 0, args);
                self.pointer_of(element)
            }
            "concat" => {
                self.library_arguments(body, id, name, &[array].repeat(args.len()), 0, args);
                // The elements move into the array that is made, which
                // uses up the arrays they come from.
                if let (true, Expr::Call { callee, .. }) =
                    (self.holds_object(element), self.tree.expr(id))
                    && let Expr::Member { object, .. } = self.tree.expr(*callee)
                {
                    let found = self.exprs.get(object).copied().unwrap_or(array);
                    self.takes(*object, found, Taker::Place);
                    for argument in args {
                        self.takes(argument.value, array, Taker::Place);
                    }
                    let effect = Effect {
                        takes: true,
                        ..Effect::default()
                    };
                    self.effects.insert(*callee, effect);
                }
                array
            }
            _ => return None,
        };
        Some(result)
    }

    pub(super) fn collection_of(&self, ty: Type) -> Option<(&str, Vec<Type>)> {
        let Type::Object(object) = self.resolve(ty) else {
            return None;
        };
        let (class, types) = self.class_args.get(&object)?;
        let Stmt::Item(item) = self.tree.stmt(*class) else {
            return None;
        };
        let ItemKind::Class(written) = &item.kind else {
            return None;
        };
        let at = self.tree.stmt_span(*class).start;
        let name = self.tree.text(written.name.symbol);
        (self.tree.library_at(at) == Some("")).then(|| (name, types.clone()))
    }

    // types #numbers
    pub(super) fn is_search(&self, id: ExprId) -> bool {
        let Expr::Call { callee, .. } = self.tree.expr(id) else {
            return false;
        };
        let Expr::Member { name, .. } = self.tree.expr(*callee) else {
            return false;
        };
        matches!(
            self.tree.text(name.symbol),
            "indexOf" | "lastIndexOf" | "findIndex"
        )
    }

    /// Reports `left === right`, or `!==`, where one side is what a search
    /// gives, a number or a position that may be `null`, and the other is
    /// written `-1`: a search that finds nothing gives `null`. Returns
    /// whether that is what is compared.
    pub(super) fn search_compared_with_minus_one(&mut self, left: Side, right: Side) -> bool {
        let is_minus_one = |id: ExprId| match self.tree.expr(id) {
            Expr::Unary {
                op: UnaryOp::Negate,
                operand,
            } => {
                matches!(self.tree.expr(*operand), Expr::Number(one) if self.tree.text(*one) == "1")
            }
            _ => false,
        };
        let (search, minus_one) = match (is_minus_one(left.0), is_minus_one(right.0)) {
            (false, true) => (left, right.0),
            (true, false) => (right, left.0),
            _ => return false,
        };
        let is_searched = match self.names.definition(search.0) {
            Some(Definition::Variable(variable)) => self.searched.contains(&variable),
            _ => self.is_search(search.0),
        };
        if !is_searched || !matches!(self.resolve(search.1), Type::Optional(_)) {
            return false;
        }
        let span = self.tree.expr_span(minus_one);
        let described = self.described(search.1);
        let edit = Edit {
            span,
            replacement: "null".to_owned(),
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::TypeMismatch,
                "a search that finds nothing gives `null`, not `-1`".to_owned(),
                span,
                "never what the search gives".to_owned(),
            )
            .with_secondary(
                self.tree.expr_span(search.0),
                format!("this is {described}"),
            )
            .with_fix("compare it with `null`".to_owned(), vec![edit]),
        );
        true
    }

    pub(super) fn for_of_head(&mut self, body: &mut Body, pattern: PatternId, iterable: ExprId) {
        let found = self.expr(body, iterable);
        let span = self.tree.expr_span(iterable);
        if let Some((_, types)) = self.collection_of(found) {
            self.collection_gone_through(pattern, iterable, &types);
            return;
        }
        let element = match (self.elements_of(found), self.resolve(found)) {
            (Some(element), _) => element,
            (None, Type::Error) => Type::Error,
            (None, found) if self.used_as_string(iterable, found) => Type::String,
            (None, found) => {
                let described = self.described(found);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!(
                        "`for...of` goes through the elements of an array, a `Map` or a \
                         `Set`, or the characters of a string, and this is {described}"
                    ),
                    span,
                    format!("{described} has nothing to go through"),
                ));
                Type::Error
            }
        };
        if let Type::View(_, ViewKind::Picks) = self.resolve(found) {
            self.lazy_view_gone_through(body, iterable);
        }
        match (self.tree.pattern(pattern), self.names.binding(pattern)) {
            (Pattern::Name(_), Some(variable)) => {
                self.variables.insert(variable, element);
                if self.is_keys_of_this(iterable) {
                    self.key_names.insert(variable);
                }
            }
            _ => {
                self.check_pattern(body, pattern, element, false);
            }
        }
    }

    fn is_keys_of_this(&self, id: ExprId) -> bool {
        let Expr::Member { object, name, .. } = self.tree.expr(id) else {
            return false;
        };
        matches!(self.tree.expr(*object), Expr::This)
            && self.tree.text(name.symbol) == "held"
            && self.tree.library_at(name.span.start) == Some("")
    }

    fn collection_gone_through(&mut self, pattern: PatternId, iterable: ExprId, types: &[Type]) {
        let names = match self.tree.pattern(pattern) {
            Pattern::Name(_) => vec![pattern],
            Pattern::Array {
                elements,
                rest: None,
            } => {
                let plain = |element: &Option<ArrayPatternElement>| match element {
                    Some(ArrayPatternElement {
                        pattern,
                        default: None,
                    }) if matches!(self.tree.pattern(*pattern), Pattern::Name(_)) => Some(*pattern),
                    _ => None,
                };
                elements.iter().filter_map(plain).collect()
            }
            _ => Vec::new(),
        };
        let written = match self.tree.pattern(pattern) {
            Pattern::Array { elements, .. } => elements.len(),
            _ => 1,
        };
        if names.len() == types.len() && written == types.len() {
            for (name, &ty) in names.iter().zip(types) {
                if let Some(variable) = self.names.binding(*name) {
                    self.variables.insert(variable, ty);
                    self.entry_names.insert(variable);
                }
            }
            // The first name is the key of a `Map` or the value of a
            // `Set`, where the collection keeps it.
            if let Some(key) = names.first().and_then(|&name| self.names.binding(name)) {
                self.key_names.insert(key);
            }
            return;
        }
        // The names still stand for something in the body of the loop.
        for name in names {
            if let Some(variable) = self.names.binding(name) {
                self.variables.insert(variable, Type::Error);
            }
        }
        let collection = self.path_text(iterable);
        let collection = collection.unwrap_or_else(|| "the collection".to_owned());
        let (message, help) = if types.len() == 2 {
            (
                "a `Map` is gone through with a name for the key and one for the value",
                format!(
                    "write both names between `[` and `]`, as in `for (const [key, value] of {collection})`"
                ),
            )
        } else {
            (
                "a `Set` is gone through with one name, for each value",
                format!("write one name, as in `for (const value of {collection})`"),
            )
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::InvalidOperand,
                message.to_owned(),
                self.tree.pattern_span(pattern),
                "not what the loop gives each time round".to_owned(),
            )
            .with_help(help),
        );
    }

    pub(super) fn for_of(
        &mut self,
        body: &mut Body,
        pattern: PatternId,
        iterable: ExprId,
        inner: StmtId,
    ) -> bool {
        self.for_of_head(body, pattern, iterable);
        let known = self.before_loop(body, &[], inner);
        let mut ways_out = vec![body.known.clone()];
        let (_, around) = self.loop_body(body, inner);
        ways_out.extend(around.known_where_left);
        Self::after_loop(body, known, ways_out);
        true
    }

    fn array_count(&mut self, body: &mut Body, count: ExprId) {
        let found = self.value(body, count);
        let found = self.resolve(found);
        let is_number = matches!(
            found,
            Type::Number | Type::Integer(_) | Type::Undecided(_) | Type::Error
        );
        if !is_number {
            let described = self.described(found);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("an array length must be a number, and this is {described}"),
                self.tree.expr_span(count),
                format!("this is {described}"),
            ));
        }
    }

    pub(super) fn new_array_bare(
        &mut self,
        body: &mut Body,
        id: ExprId,
        args: &[Argument],
    ) -> Type {
        for argument in args {
            self.value(body, argument.value);
        }
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::InvalidOperand,
                "arrays cannot have empty slots".to_owned(),
                self.tree.expr_span(id),
                "an array must start with values".to_owned(),
            )
            .with_help(
                "fill every slot with `new Array(n).fill(value)`, or start empty with `[]`"
                    .to_owned(),
            ),
        );
        Type::Error
    }

    pub(super) fn new_array_fill_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        expected: Option<Type>,
    ) -> Option<Type> {
        let Expr::Call {
            callee,
            type_args,
            args,
            optional: false,
        } = self.tree.expr(id)
        else {
            return None;
        };
        let Expr::Member {
            object,
            name,
            optional: false,
        } = self.tree.expr(*callee)
        else {
            return None;
        };
        if self.tree.text(name.symbol) != "fill" {
            return None;
        }
        let Expr::New {
            callee: new_callee,
            type_args: new_type_args,
            args: new_args,
        } = self.tree.expr(*object)
        else {
            return None;
        };
        if self.names.definition(*new_callee) != Some(Definition::Global(Global::Library))
            || !matches!(self.tree.expr(*new_callee), Expr::Name(sym) if self.tree.text(*sym) == "Array")
        {
            return None;
        }
        let span = self.tree.expr_span(id);
        if let Some(&first) = type_args.first() {
            for argument in new_args {
                self.value(body, argument.value);
            }
            for argument in args {
                self.value(body, argument.value);
            }
            return Some(self.unbuilt(self.tree.type_span(first), "type arguments"));
        }
        if new_args.len() != 1 || new_args[0].spread {
            for argument in new_args {
                self.value(body, argument.value);
            }
            for argument in args {
                self.value(body, argument.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`new Array` takes 1 argument, and {} given", new_args.len()),
                self.tree.expr_span(*object),
                "pass the length of the array, as in `new Array(n).fill(value)`".to_owned(),
            ));
            return Some(Type::Error);
        }
        let count = new_args[0].value;
        self.array_count(body, count);
        if args.len() != 1 || args[0].spread {
            for argument in args {
                self.value(body, argument.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`fill` takes 1 argument, and {} given", args.len()),
                span,
                "pass the initial element value, as in `new Array(n).fill(0)`".to_owned(),
            ));
            return Some(Type::Error);
        }
        let value = args[0].value;
        let elem_ty = if new_type_args.len() > 1 {
            self.value(body, value);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeArguments,
                format!(
                    "`new Array` takes at most 1 type argument, and {} given",
                    new_type_args.len()
                ),
                self.tree.expr_span(*object),
                "write the element type, as in `new Array<u8>(n).fill(0)`".to_owned(),
            ));
            return Some(Type::Error);
        } else if let [elem_id] = new_type_args[..] {
            let elem_span = self.tree.type_span(elem_id);
            let element = match self.written_type(elem_id) {
                Type::Void => self.no_value_type(elem_span),
                ty => ty,
            };
            self.expect(body, value, element, |described| {
                (span, format!("the array holds {described}"))
            });
            element
        } else if let Some(element) = expected
            .map(|ty| self.without_null(ty))
            .and_then(|ty| self.element_of(ty))
        {
            self.expect(body, value, element, |described| {
                (span, format!("the array holds {described}"))
            });
            element
        } else {
            self.value(body, value)
        };
        if self.cleanup_not_kept_in(
            span,
            elem_ty,
            "an array filled with objects that have a cleanup",
        ) {
            return Some(Type::Error);
        }
        let array_ty = self.array_of(elem_ty);
        self.exprs.insert(*object, array_ty);
        self.array_makes
            .insert(id, ArrayMake::Fill { count, value });
        Some(array_ty)
    }

    pub(super) fn array_from_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        callee: ExprId,
        type_args: &[TypeId],
        args: &[Argument],
        expected: Option<Type>,
    ) -> Type {
        let span = self.tree.expr_span(id);
        if let Some(&first) = type_args.first() {
            for argument in args {
                self.value(body, argument.value);
            }
            return self.unbuilt(self.tree.type_span(first), "type arguments");
        }
        let [source, mapper] = args else {
            for argument in args {
                self.value(body, argument.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`Array.from` takes 2 arguments, and {} given", args.len()),
                span,
                "pass `{ length: n }` or an array and a function".to_owned(),
            ));
            return Type::Error;
        };
        if source.spread || mapper.spread {
            for argument in args {
                self.value(body, argument.value);
            }
            return self.unbuilt(span, "spreading arguments into `Array.from`");
        }
        let length_expr = match self.tree.expr(source.value) {
            Expr::Object(properties) if properties.len() == 1 => match &properties[0].node {
                Property::Field {
                    name: PropertyName::Name(field),
                    value,
                } if self.tree.text(field.symbol) == "length" => Some(*value),
                Property::Shorthand { name, value } if self.tree.text(name.symbol) == "length" => {
                    Some(*value)
                }
                _ => None,
            },
            _ => None,
        };
        let src_elem = if let Some(count) = length_expr {
            self.array_count(body, count);
            Type::Null
        } else {
            let found = self.value(body, source.value);
            let resolved = self.resolve(found);
            let src_span = self.tree.expr_span(source.value);
            if let Type::View(_, ViewKind::Picks) = resolved {
                return self.not_of_lazy_view(src_span, "elements for `Array.from`");
            }
            match self.elements_of(resolved) {
                Some(elem) => elem,
                None if resolved == Type::Error => Type::Error,
                None => {
                    let described = self.described(resolved);
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::InvalidOperand,
                        format!(
                            "`Array.from` expects `{{ length: n }}` or an array, and this is \
                             {described}"
                        ),
                        src_span,
                        format!("this is {described}"),
                    ));
                    return Type::Error;
                }
            }
        };
        let mapper_span = self.tree.expr_span(mapper.value);
        let Some(function) = self.names.function_passed(self.tree, mapper.value) else {
            self.value(body, mapper.value);
            return self.unbuilt(
                mapper_span,
                "`Array.from` with a function that is not written in the call",
            );
        };
        let written = self.tree.function(function);
        if written.is_async {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::InvalidOperand,
                "the function `Array.from` is passed cannot be `async`".to_owned(),
                mapper_span,
                "each element is built synchronously".to_owned(),
            ));
            return Type::Error;
        }
        let param_count = written.params.len();
        if param_count > 2 {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!(
                    "the function `Array.from` is passed takes at most 2 parameters, and \
                     {param_count} written"
                ),
                mapper_span,
                "write `(_, i) => ...` or `(value, i) => ...`".to_owned(),
            ));
            return Type::Error;
        }
        if matches!(self.tree.expr(mapper.value), Expr::Function(_)) {
            let contextual = match param_count {
                0 => Vec::new(),
                1 => vec![src_elem],
                _ => vec![src_elem, Type::Number],
            };
            self.contextual.insert(function, contextual);
            if let Some(wanted_elem) = expected
                .map(|ty| self.without_null(ty))
                .and_then(|ty| self.element_of(ty))
            {
                self.result_wanted(function, wanted_elem, span);
            }
            self.closure_checked(body, function);
        }
        let Some(param_types) = self.signature(function).params.clone() else {
            return Type::Error;
        };
        if let Some(&first_ty) = param_types.first() {
            let first_ty = self.resolve(first_ty);
            let src_resolved = self.resolve(src_elem);
            let ok = if length_expr.is_some() {
                matches!(first_ty, Type::Null | Type::Optional(_) | Type::Error)
            } else {
                first_ty == Type::Error
                    || src_resolved == Type::Error
                    || src_resolved == first_ty
                    || matches!(first_ty, Type::Optional(opt) if self.optionals.inner(opt) == src_resolved)
            };
            if !ok {
                let got = self.described(first_ty);
                let want = self.described(src_elem);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!(
                        "the first parameter of `Array.from` receives {want}, and this takes {got}"
                    ),
                    mapper_span,
                    format!("takes {got}"),
                ));
            }
        }
        if let Some(&second_ty) = param_types.get(1) {
            let second_ty = self.resolve(second_ty);
            let ok = matches!(second_ty, Type::Number | Type::Integer(_) | Type::Error);
            if !ok {
                let got = self.described(second_ty);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!(
                        "the index parameter of `Array.from` is a number, and this takes {got}"
                    ),
                    mapper_span,
                    format!("takes {got}"),
                ));
            }
        }
        let result = match self.result(function) {
            Some(result) => self.decided_result(result, None),
            None => self.result_type_needed(span, function),
        };
        let elem_ty = match self.resolve(result) {
            Type::Void => self.no_value_type(span),
            ty => ty,
        };
        self.effects.insert(
            callee,
            Effect {
                runs_many: true,
                ..Effect::default()
            },
        );
        self.array_from_calls.push(function);
        let make = match length_expr {
            Some(count) => ArrayMake::FromLength { count, function },
            None => ArrayMake::FromIterable {
                source: source.value,
                function,
            },
        };
        self.array_makes.insert(id, make);
        self.array_of(elem_ty)
    }

    pub(super) fn array_from_results_owned(&mut self) {
        for index in 0..self.array_from_calls.len() {
            let function = self.array_from_calls[index];
            let Some(&Some(returned)) = self.borrowed_results.get(&function) else {
                continue;
            };
            let span = self.tree.expr_span(returned);
            let end = Span::new(span.end, span.end);
            let copy = Edit {
                span: end,
                replacement: ".clone()".to_owned(),
            };
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::MovedOutOfBorrow,
                    "an array built by `Array.from` must own each element, and this is borrowed"
                        .to_owned(),
                    span,
                    "borrowed here".to_owned(),
                )
                .with_help(
                    "copy it with `.clone()` to put a value of its own in the array".to_owned(),
                )
                .with_fix("copy it with `.clone()`".to_owned(), vec![copy]),
            );
        }
    }
}
