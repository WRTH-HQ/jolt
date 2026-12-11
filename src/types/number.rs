//! The rules between the number types: which literal is which type, which
//! type becomes which without being asked, and what `as` and `.div` take.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::literal;
use crate::source::Span;
use crate::syntax::{Argument, Expr, ExprId, Name, TypeId, UnaryOp};

use super::checker::{Body, Checker};
use super::ty::{Type, ViewKind};

impl Checker<'_> {
    pub(super) fn resolve(&self, ty: Type) -> Type {
        self.decisions.resolve(ty)
    }

    /// The type as a message names it.
    pub(super) fn described(&self, ty: Type) -> String {
        match self.resolve(ty) {
            Type::Undecided(open) if self.decisions.needs_integer(open) => "an integer".to_owned(),
            Type::Object(object) => self.object_described(object),
            Type::StringSet(set) => self.string_set_described(set),
            ty @ (Type::Optional(_)
            | Type::Array(_)
            | Type::View(..)
            | Type::Union(_)
            | Type::Enum(_)
            | Type::Function(_)
            | Type::Promise(_)
            | Type::Channel(_)
            | Type::Shared(_)
            | Type::Weak(_)) => Self::with_article(&self.type_text(ty)),
            ty => ty.described().to_owned(),
        }
    }

    /// The type of a number literal. A whole number is left for the code
    /// around it to decide.
    // types #numbers
    pub(super) fn number_literal(&mut self, id: ExprId, text: &str) -> Type {
        let Some(value) = literal::whole(text) else {
            return Type::Number;
        };
        self.literals.insert(id, value);
        self.unchecked_literals.push(id);
        Type::Undecided(self.decisions.open())
    }

    /// Makes `-` in front of a whole-number literal part of the literal, so
    /// that `-128` fits an `i8` although `128` does not.
    pub(super) fn negated_literal(&mut self, id: ExprId, operand: ExprId) {
        if !matches!(self.tree.expr(operand), Expr::Number(_)) {
            return;
        }
        let Some(&value) = self.literals.get(&operand) else {
            return;
        };
        self.literals.insert(id, -value);
        if let Some(last) = self.unchecked_literals.last_mut()
            && *last == operand
        {
            *last = id;
        }
    }

    /// Checks each `-` from `first` on against the type its operand ended
    /// up with.
    // types #numbers
    pub(super) fn check_negations(&mut self, first: usize) {
        for operand in self.unchecked_negations.split_off(first) {
            let ty = self.exprs.get(&operand).copied();
            let Some(Type::Integer(integer)) = ty.map(|ty| self.resolve(ty)) else {
                continue;
            };
            if integer.is_signed() {
                continue;
            }
            let described = integer.described();
            self.diagnostics.push(Diagnostic::new(
                ErrorName::InvalidOperand,
                format!("`-` gives a number below zero, and {described} cannot hold one"),
                self.tree.expr_span(operand),
                format!("this is {described}"),
            ));
        }
    }

    /// Checks the literals from `first` on against the types they ended up
    /// with.
    // types #numbers
    pub(super) fn check_literals(&mut self, first: usize) {
        for id in self.unchecked_literals.split_off(first) {
            let ty = self.exprs.get(&id).map(|&ty| self.resolve(ty));
            let Some(Type::Integer(integer)) = ty else {
                continue;
            };
            let value = self.literals[&id];
            if (integer.min()..=integer.max()).contains(&value) {
                continue;
            }
            let span = self.tree.expr_span(id);
            let Some(written) = self.number_as_written(id) else {
                continue;
            };
            self.diagnostics.push(Diagnostic::new(
                ErrorName::LiteralOutOfRange,
                format!("`{written}` does not fit in {}", integer.described()),
                span,
                format!(
                    "{} holds {} to {}",
                    integer.described(),
                    integer.min(),
                    integer.max()
                ),
            ));
        }
    }

    /// A number literal as its code has it, with the `-` in front of it
    /// when it has one.
    pub(super) fn number_as_written(&self, id: ExprId) -> Option<String> {
        let (sign, digits) = match self.tree.expr(id) {
            Expr::Unary { operand, .. } => ("-", *operand),
            _ => ("", id),
        };
        let Expr::Number(digits) = self.tree.expr(digits) else {
            return None;
        };
        Some(format!("{sign}{}", self.tree.text(*digits)))
    }

    /// Makes the value of `id`, a `found`, fit a place that takes an
    /// `expected`: decides a literal's type, or turns an integer into a
    /// `number` or a larger integer. Returns whether it fits.
    ///
    /// A literal used as a `number` stays undecided, because whatever it
    /// is decided as later can still become that `number`.
    // types #numbers, types #optional
    pub(super) fn fit(&mut self, id: ExprId, found: Type, expected: Type) -> bool {
        let (found, expected) = (self.resolve(found), self.resolve(expected));
        match (found, expected) {
            (Type::Error, _) | (_, Type::Error) => true,
            _ if found == expected => true,
            // objects #interfaces-with-methods
            (Type::Object(found), Type::Object(expected))
                if self.fits_interface(found, expected) =>
            {
                true
            }
            (Type::Undecided(found), Type::Undecided(expected)) => {
                self.decisions.join(found, expected);
                true
            }
            (Type::Undecided(open), Type::F32) if self.decisions.needs_integer(open) => false,
            (Type::Undecided(open), Type::Integer(_) | Type::F32) => {
                self.decisions.decide(open, expected);
                true
            }
            (Type::Number | Type::F32, Type::Undecided(open))
                if self.decisions.needs_integer(open) =>
            {
                false
            }
            (Type::Number | Type::F32 | Type::Integer(_), Type::Undecided(open)) => {
                self.decisions.decide(open, found);
                true
            }
            (Type::Undecided(_) | Type::Integer(_) | Type::F32, Type::Number) => {
                self.conversions.insert(id, expected);
                true
            }
            (Type::Number, Type::F32) if self.is_number_literal(id) => {
                self.conversions.insert(id, expected);
                true
            }
            (Type::Integer(smaller), Type::Integer(wider)) if smaller.widens_to(wider) => {
                self.conversions.insert(id, expected);
                true
            }
            // types #union-types
            (Type::StringSet(part), Type::StringSet(whole)) if self.is_part_of(part, whole) => {
                self.conversions.insert(id, expected);
                true
            }
            (Type::StringSet(_), Type::String) => {
                self.conversions.insert(id, expected);
                true
            }
            (Type::Union(part), Type::Union(whole)) if self.is_part_of_union(part, whole) => {
                self.conversions.insert(id, expected);
                true
            }
            // types #a-part-of-an-array-is-a-view
            // An array is given as a view of all of it.
            (Type::Array(array), Type::View(viewed, ViewKind::Reads)) if array == viewed => {
                self.conversions.insert(id, expected);
                true
            }
            // A `mut` view reads as a view where one is asked for.
            (Type::View(from, ViewKind::Writes), Type::View(to, ViewKind::Reads)) if from == to => {
                self.conversions.insert(id, expected);
                true
            }
            // types #optional
            (Type::Optional(from), Type::Optional(to)) => {
                let (from, to) = (self.optionals.inner(from), self.optionals.inner(to));
                let fits = self.fit(id, from, to);
                if fits {
                    self.conversions.insert(id, expected);
                }
                fits
            }
            (Type::Null, Type::Optional(_)) => {
                self.conversions.insert(id, expected);
                true
            }
            (_, Type::Optional(optional)) => {
                let fits = self.fit(id, found, self.optionals.inner(optional));
                if fits {
                    self.conversions.insert(id, expected);
                }
                fits
            }
            // types #enums
            (Type::Enum(of), Type::Number | Type::Integer(_) | Type::String) => {
                let used_as = self.enums.used_as(of);
                let fits = used_as == expected || self.fit(id, used_as, expected);
                if fits {
                    self.conversions.insert(id, expected);
                }
                fits
            }
            // types #union-types
            (_, Type::Union(union)) => {
                let member = self.unions.member_for(union, found);
                let fits = member.is_some_and(|member| self.fit(id, found, member));
                if fits {
                    self.conversions.insert(id, expected);
                }
                fits
            }
            _ => found == expected,
        }
    }

    /// Whether the expression is a number written out, with or without a
    /// `-` in front.
    pub(super) fn is_number_literal(&self, id: ExprId) -> bool {
        match self.tree.expr(id) {
            Expr::Number(_) => true,
            Expr::Unary {
                op: UnaryOp::Negate,
                operand,
            } => matches!(self.tree.expr(*operand), Expr::Number(_)),
            _ => false,
        }
    }

    /// The one type both sides of an operator are used as, when there is
    /// one.
    pub(super) fn common(&mut self, left: (ExprId, Type), right: (ExprId, Type)) -> Option<Type> {
        // A literal beside an `f32` is an `f32`, though the `f32` could
        // become a `number` as well.
        let left_first = self.resolve(left.1) == Type::F32 && self.is_number_literal(right.0);
        if left_first && self.fit(right.0, right.1, left.1) {
            return Some(Type::F32);
        }
        if self.fit(left.0, left.1, right.1) {
            Some(self.resolve(right.1))
        } else if self.fit(right.0, right.1, left.1) {
            Some(self.resolve(left.1))
        } else {
            None
        }
    }

    /// Whether `/` between the two sides divides one `f32` by another: both
    /// are one, or one is and the other is a literal.
    // types #numbers
    pub(super) fn both_f32(&mut self, left: (ExprId, Type), right: (ExprId, Type)) -> bool {
        let both = (self.resolve(left.1), self.resolve(right.1));
        match both {
            (Type::F32, Type::F32) => true,
            (Type::F32, _) => self.is_number_literal(right.0),
            (_, Type::F32) => self.is_number_literal(left.0),
            _ => false,
        }
    }

    // types #numbers
    pub(super) fn conversion(&mut self, body: &mut Body, value: ExprId, ty: TypeId) -> Type {
        let target = self.written_type(ty);
        let found = self.value(body, value);
        let found = self.resolve(found);
        // types #enums
        let (_, as_number) = self.enum_as_value((value, found));
        let wrong = match (as_number, target) {
            (Type::Error, _) | (_, Type::Error) => return target,
            (Type::Undecided(_), Type::Integer(_)) if self.literals.contains_key(&value) => {
                self.fit(value, found, target);
                return target;
            }
            (
                Type::Number | Type::F32 | Type::Integer(_) | Type::Undecided(_),
                Type::Number | Type::F32 | Type::Integer(_),
            ) => return target,
            (Type::Number | Type::F32 | Type::Integer(_) | Type::Undecided(_), _) => {
                Diagnostic::new(
                    ErrorName::InvalidConversion,
                    format!(
                        "`as` gives a number type, and this asks for {}",
                        self.described(target)
                    ),
                    self.tree.type_span(ty),
                    "not a number type".to_owned(),
                )
            }
            _ => Diagnostic::new(
                ErrorName::InvalidConversion,
                format!(
                    "`as` converts a number, and this is {}",
                    self.described(found)
                ),
                self.tree.expr_span(value),
                format!("this is {}", self.described(found)),
            ),
        };
        self.diagnostics.push(wrong);
        Type::Error
    }

    /// `left.div(right)`, the division that gives a whole number.
    // types #numbers
    pub(super) fn div(
        &mut self,
        body: &mut Body,
        span: Span,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Type {
        let left = self.value(body, object);
        // types #enums
        let (_, left) = self.enum_as_value((object, left));
        let left = self.resolve(left);
        if !left.is_number() {
            return self.unbuilt(name.span, "fields and methods");
        }
        let mut whole = self.whole(object, left);
        if let Some(spread) = args.iter().find(|argument| argument.spread) {
            let span = self.tree.expr_span(spread.value);
            return self.unbuilt(span, "arguments spread from an array");
        }
        let [argument] = args else {
            for argument in args {
                self.value(body, argument.value);
            }
            let given = match args.len() {
                0 => "none is".to_owned(),
                count => format!("{count} are"),
            };
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`div` takes 1 argument, and {given} given"),
                Span::new(name.span.end, span.end),
                "`div` takes the number to divide by".to_owned(),
            ));
            return Type::Error;
        };
        let right = self.value(body, argument.value);
        let (_, right) = self.enum_as_value((argument.value, right));
        let right = self.resolve(right);
        if !right.is_number() {
            let diagnostic = Diagnostic::new(
                ErrorName::InvalidOperand,
                format!(
                    "`div` divides by a whole number, and this is {}",
                    self.described(right)
                ),
                self.tree.expr_span(argument.value),
                format!("this is {}", self.described(right)),
            );
            self.diagnostics.push(diagnostic);
            return Type::Error;
        }
        whole &= self.whole(argument.value, right);
        if !whole {
            return Type::Error;
        }
        match self.common((object, left), (argument.value, right)) {
            Some(ty) => ty,
            None => {
                self.two_number_types("div", (object, left), (argument.value, right));
                Type::Error
            }
        }
    }

    /// Whether one side of `div` is a whole number, with an error when it
    /// is a `number`. A literal that could be either becomes an integer.
    fn whole(&mut self, id: ExprId, ty: Type) -> bool {
        match ty {
            Type::Number | Type::F32 => {
                let described = ty.described();
                let diagnostic = Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!("`div` divides whole numbers, and this is {described}"),
                    self.tree.expr_span(id),
                    format!("this is {described}"),
                );
                let help = format!(
                    "`/` divides {described}; to divide whole numbers, give this an integer \
                     type such as `i32`"
                );
                self.diagnostics.push(diagnostic.with_help(help));
                false
            }
            Type::Undecided(open) => {
                self.decisions.need_integer(open);
                true
            }
            _ => true,
        }
    }

    /// Reports two number types that no operator can mix.
    pub(super) fn two_number_types(
        &mut self,
        op: &str,
        left: (ExprId, Type),
        right: (ExprId, Type),
    ) {
        let (left_described, right_described) = (self.described(left.1), self.described(right.1));
        let diagnostic = Diagnostic::new(
            ErrorName::TypeMismatch,
            format!(
                "`{op}` works on two numbers of one type, and these are {left_described} and \
                 {right_described}"
            ),
            self.tree.expr_span(right.0),
            format!("this is {right_described}"),
        )
        .with_secondary(
            self.tree.expr_span(left.0),
            format!("this is {left_described}"),
        )
        .with_help("convert one side with `as`, as in `count as i64`".to_owned());
        self.diagnostics.push(diagnostic);
    }
}
