//! Arrays: the type `T[]`, an array as it is written, its elements by
//! their number, its length, the methods that change it, and `for...of`.
// types #arrays-map-and-set

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::flow::Effect;
use crate::names::Definition;
use crate::syntax::{
    Argument, Expr, ExprId, ItemKind, Name, Pattern, PatternId, Stmt, StmtId, TypeId, UnaryOp,
};

use super::checker::{Body, Checker};
use super::expression::{Call, Side};
use super::object::Taker;
use super::ty::{Array, Integer, Type};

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
    /// The type of an array whose elements are of the type `element`.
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

    /// The type of the elements of `ty`, when it is an array type.
    pub(super) fn element_of(&self, ty: Type) -> Option<Type> {
        match self.resolve(ty) {
            Type::Array(array) => Some(self.arrays.element(array)),
            _ => None,
        }
    }

    /// Whether the type has an array in a part of it that may be `null`
    /// or is one of several types. `in_choice` is whether the type itself
    /// is such a part.
    pub(super) fn array_in_choice(&self, ty: Type, in_choice: bool) -> bool {
        match self.resolve(ty) {
            Type::Array(array) => {
                in_choice || self.array_in_choice(self.arrays.element(array), false)
            }
            Type::Object(object) => {
                let mut fields = self.objects.fields(object).iter();
                fields.any(|field| self.array_in_choice(field.ty, in_choice))
            }
            Type::Optional(optional) => self.array_in_choice(self.optionals.inner(optional), true),
            Type::Union(union) => {
                let mut members = self.unions.members(union).iter();
                members.any(|&member| self.array_in_choice(member, true))
            }
            _ => false,
        }
    }

    /// Whether the type is an array or has one in it.
    pub(super) fn array_in(&self, ty: Type) -> bool {
        match self.resolve(ty) {
            Type::Array(_) => true,
            Type::Object(object) => {
                let mut fields = self.objects.fields(object).iter();
                fields.any(|field| self.array_in(field.ty))
            }
            Type::Optional(optional) => self.array_in(self.optionals.inner(optional)),
            Type::Union(union) => {
                let mut members = self.unions.members(union).iter();
                members.any(|&member| self.array_in(member))
            }
            _ => false,
        }
    }

    /// The type written as `T[]`, where `element` is the `T`.
    pub(super) fn array_type(&mut self, element: TypeId) -> Type {
        let span = self.tree.type_span(element);
        let element = match self.written_type(element) {
            Type::Void => self.no_value_type(span),
            element => element,
        };
        if self.cleanup_not_kept_in(span, element, "an array of objects with a cleanup") {
            return Type::Error;
        }
        self.array_of(element)
    }

    /// The type of `[a, b, c]`, the expression `id`. Where the place it
    /// goes to takes an array, each element is checked as an element of
    /// that. Anywhere else the first element says what the array holds.
    pub(super) fn array_written(
        &mut self,
        body: &mut Body,
        id: ExprId,
        elements: &[Argument],
        expected: Option<Type>,
    ) -> Type {
        let span = self.tree.expr_span(id);
        if let Some(spread) = elements.iter().find(|element| element.spread) {
            for element in elements {
                self.value(body, element.value);
            }
            let span = self.tree.expr_span(spread.value);
            return self.unbuilt(span, "an array spread into an array");
        }
        let expected = expected.map(|expected| self.without_null(expected));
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
            Some(element) if self.has_cleanup(element) => {
                self.unbuilt(span, "an array of objects with a cleanup")
            }
            Some(element) => self.array_of(element),
            None => Type::Error,
        }
    }

    /// The type of `object[index]`: the element of an array with that
    /// number.
    pub(super) fn indexed(
        &mut self,
        body: &mut Body,
        id: ExprId,
        object: ExprId,
        index: ExprId,
    ) -> Type {
        let span = self.tree.expr_span(id);
        let found = self.expr(body, object);
        let element = self.element_of(found);
        self.array_index(body, index);
        match (element, self.resolve(found)) {
            (Some(element), _) => self.narrowed(body, id, element),
            (None, Type::Error) => Type::Error,
            // types #strings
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

    /// Checks `index`, written between `[` and `]`: the number of an
    /// element.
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

    /// The type of `object.name` where `object` is an array of the type
    /// `ty`: its `length`.
    pub(super) fn array_member(&mut self, ty: Type, name: Name) -> Type {
        let text = self.tree.text(name.symbol);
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
        let element = self.element_of(found)?;
        if let Some(read) = self.array_read(body, id, (found, name), args) {
            return Some(read);
        }
        let text = self.tree.text(name.symbol);
        let span = self.tree.expr_span(id);
        // A method that takes a function is a function of the library,
        // written in Jolt and called with the array as its `this`.
        // `sort` with nothing to compare with puts strings in order, and
        // is not written in Jolt.
        let is_plain_sort = text == "sort" && args.is_empty();
        if let (Some(function), false) = (self.names.array_method(name.symbol), is_plain_sort) {
            // In JavaScript the result is the array itself, under a
            // second name.
            if text == "sort" && used {
                return Some(self.unbuilt(span, "the array that `sort` gives back"));
            }
            if let "filter" | "find" = text
                && !self.gives_copies(name, element, "a view of the elements a function picks")
            {
                return Some(Type::Error);
            }
            if let ("reduce", [_]) = (text, args) {
                return Some(self.unbuilt(span, "`reduce` with no value to start from"));
            }
            let call = Call {
                span,
                callee_span: name.span,
                function,
                id,
                used,
            };
            return Some(self.call_function(body, call, args));
        }
        // Whether the array keeps what the method is passed, and what
        // the method gives.
        let (keeps, result) = match text {
            "push" | "unshift" => {
                for argument in args {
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
                // In JavaScript the result is the array itself, under a
                // second name.
                if used {
                    let what = format!("the array that `{text}` gives back");
                    return Some(self.unbuilt(span, &what));
                }
                (false, Type::Void)
            }
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                return Some(self.unbuilt(name.span, &format!("the method `{text}` of an array")));
            }
        };
        let changes = true;
        self.effects.insert(callee, Effect { changes, keeps });
        self.changed_in_place(body, object);
        Some(result)
    }

    /// Checks what the call `id` of `reverse` or `sort`, named `name`, on
    /// an array of the type `array` is passed, and returns whether the
    /// call can be compiled. `sort` on its own puts strings in order, and
    /// asks for a function that compares for any other elements.
    fn sorts_as_written(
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

    /// The type of the call `id` of `name(args)` on an array of the type
    /// `array`, where `name` is a method that leaves the array as it is.
    /// `None` for any other method.
    fn array_read(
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
                // types #arrays-map-and-set
                if self.array_in(element) {
                    let what = "comparing arrays, or values that hold one";
                    return Some(self.unbuilt(name.span, what));
                }
                if text == "includes" {
                    Type::Boolean
                } else {
                    let isize = Integer::named("isize").expect("`isize` is a sized integer");
                    self.optional(Type::Integer(isize))
                }
            }
            "at" => {
                self.library_arguments(body, id, name, &[number], 0, args);
                if !self.gives_copies(name, element, "an element that may not be there") {
                    return Some(Type::Error);
                }
                self.optional(element)
            }
            "slice" => {
                self.library_arguments(body, id, name, &[number, number], 2, args);
                if !self.gives_copies(name, element, "a view of a part of an array") {
                    return Some(Type::Error);
                }
                array
            }
            "concat" => {
                self.library_arguments(body, id, name, &[array].repeat(args.len()), 0, args);
                if !self.gives_copies(name, element, "`concat` on arrays of objects") {
                    return Some(Type::Error);
                }
                array
            }
            _ => return None,
        };
        Some(result)
    }

    /// Whether the method `name` can give copies of elements of the type
    /// `element`, which it does for numbers and strings. For objects it
    /// is reported as not built: `what` names what it would have to give.
    fn gives_copies(&mut self, name: Name, element: Type, what: &str) -> bool {
        if self.holds_object(element) {
            self.unbuilt(name.span, what);
            return false;
        }
        true
    }

    /// The class of the library that an object of the type `ty` is made
    /// from, by its name, with the types it is made for: `Map` or `Set`.
    fn collection_of(&self, ty: Type) -> Option<(&str, Vec<Type>)> {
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

    /// The name of the `Map` or the `Set` that a value of the type `ty`
    /// is or holds in a field or an element.
    pub(super) fn collection_in(&self, ty: Type) -> Option<&str> {
        self.collection_within(ty, &mut Vec::new())
    }

    fn collection_within(&self, ty: Type, seen: &mut Vec<Type>) -> Option<&str> {
        let ty = self.resolve(ty);
        if seen.contains(&ty) {
            return None;
        }
        seen.push(ty);
        if let Some((name, _)) = self.collection_of(ty) {
            return Some(name);
        }
        match ty {
            Type::Object(object) => {
                let mut fields = self.objects.fields(object).iter();
                fields.find_map(|field| self.collection_within(field.ty, seen))
            }
            Type::Array(array) => self.collection_within(self.arrays.element(array), seen),
            Type::Optional(optional) => {
                self.collection_within(self.optionals.inner(optional), seen)
            }
            Type::Union(union) => {
                let mut members = self.unions.members(union).iter();
                members.find_map(|&member| self.collection_within(member, seen))
            }
            _ => None,
        }
    }

    /// Whether the method `name` can be called on `receiver` where that is
    /// a `Map`: `get` and `values` give copies of the values the map
    /// holds, which is right for numbers and strings. For objects they
    /// are reported as not built.
    pub(super) fn collection_gives_copies(&mut self, receiver: Type, name: Name) -> bool {
        let Some(("Map", types)) = self.collection_of(receiver) else {
            return true;
        };
        let text = self.tree.text(name.symbol);
        let holds_objects = types.get(1).is_some_and(|&value| self.holds_object(value));
        if !matches!(text, "get" | "values") || !holds_objects {
            return true;
        }
        self.unbuilt(
            name.span,
            &format!("`{text}` on a `Map` whose values are objects"),
        );
        false
    }

    /// Whether `id` is a call of a method that searches and gives where
    /// it found something, or `null`.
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
    // types #numbers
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

    /// Checks the head of `for (const name of iterable)`: the loop goes
    /// through the elements of an array, and the variable is each of
    /// them in turn.
    pub(super) fn for_of_head(&mut self, body: &mut Body, pattern: PatternId, iterable: ExprId) {
        let found = self.expr(body, iterable);
        let span = self.tree.expr_span(iterable);
        let element = match (self.element_of(found), self.resolve(found)) {
            (Some(element), _) => element,
            (None, Type::Error) => Type::Error,
            // types #strings
            (None, found) if self.used_as_string(iterable, found) => Type::String,
            (None, found) => {
                let described = self.described(found);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!(
                        "`for...of` goes through the elements of an array or the characters \
                         of a string, and this is {described}"
                    ),
                    span,
                    format!("{described} has nothing to go through"),
                ));
                Type::Error
            }
        };
        match (self.tree.pattern(pattern), self.names.binding(pattern)) {
            (Pattern::Name(_), Some(variable)) => {
                self.variables.insert(variable, element);
            }
            _ => {
                let span = self.tree.pattern_span(pattern);
                self.unbuilt(span, "a loop variable that takes an element apart");
            }
        }
    }

    /// The statement `stmt` is `for (... of iterable) inner`: checks it,
    /// and returns whether the code after it can be reached.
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
}
