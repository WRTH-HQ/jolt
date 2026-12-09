//! Enums: the members of each, the value each member stands for, and what
//! a value of an enum is used as.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::literal;
use crate::names::Definition;
use crate::source::Span;
use crate::syntax::{
    BinaryOp, EnumMember, Expr, ExprId, ItemKind, Name, Placed, Stmt, Symbol, TypeId, UnaryOp,
};

use super::checker::Checker;
use super::expression::Side;
use super::ty::{Enum, Integer, Type};

/// The value a member of an enum stands for.
// types #enums
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnumValue {
    Number(f64),
    /// A member of an enum that is stored as an integer type.
    Whole(i128),
    /// The number that stands for the string.
    String(u32),
}

#[derive(Debug)]
struct Members {
    name: Symbol,
    members: Vec<(Symbol, EnumValue)>,
    /// The type a value is stored as: a `number`, the integer type written
    /// for the enum, or the set of the strings of the members.
    kept_as: Type,
}

/// The members of an enum, and the type their values are stored as.
type Read = (Vec<(Symbol, EnumValue)>, Type);

const UNBUILT_VALUE: &str = "a member of an `enum` with a value that is not a number or a string";

const INTEGER_TYPES: &str = "the integer types are `i8`, `i16`, `i32`, `i64`, `isize`, `u8`, \
                             `u16`, `u32`, `u64` and `usize`";

/// Every enum of a program.
#[derive(Debug, Default)]
pub struct Enums {
    enums: Vec<Members>,
}

impl Enums {
    /// The type a value of the enum is stored as: a `number`, the integer
    /// type written for it, or the set of the strings of its members.
    pub(super) fn kept_as(&self, of: Enum) -> Type {
        self.enums[of.index()].kept_as
    }

    /// The type a value of the enum is used as where its own value is
    /// asked for: a `number`, its integer type or a `string`.
    pub(super) fn used_as(&self, of: Enum) -> Type {
        match self.kept_as(of) {
            Type::StringSet(_) => Type::String,
            kept => kept,
        }
    }

    pub(super) fn name(&self, of: Enum) -> Symbol {
        self.enums[of.index()].name
    }

    pub(super) fn members(&self, of: Enum) -> &[(Symbol, EnumValue)] {
        &self.enums[of.index()].members
    }
}

impl Checker<'_> {
    /// The type that the declaration of an enum makes.
    // types #enums
    pub(super) fn enum_type(
        &mut self,
        name: Name,
        stored_as: Option<TypeId>,
        members: &[Placed<EnumMember>],
    ) -> Type {
        let read = match stored_as {
            Some(written) => self.whole_members(written, members),
            None => self.members_as_written(members),
        };
        let (members, kept_as) = match read {
            Ok(read) => read,
            Err(ty) => return ty,
        };
        let made = Enum::new(self.enums.enums.len());
        self.enums.enums.push(Members {
            name: name.symbol,
            members,
            kept_as,
        });
        Type::Enum(made)
    }

    /// The members of an enum with no type written, and the type their
    /// values are stored as.
    fn members_as_written(&mut self, members: &[Placed<EnumMember>]) -> Result<Read, Type> {
        let tree = self.tree;
        let mut held: Vec<(Symbol, EnumValue)> = Vec::new();
        let mut next = 0.0;
        let mut first: Option<(Span, bool)> = None;
        for member in members {
            let EnumMember { name, value } = member.node;
            let (span, value) = match value {
                None => (name.span, EnumValue::Number(next)),
                Some(written) => {
                    let span = tree.expr_span(written);
                    let Some(value) = self.written_enum_value(written, false) else {
                        return Err(self.no_enum_value(written));
                    };
                    (span, value)
                }
            };
            let is_string = matches!(value, EnumValue::String(_));
            match first {
                None => first = Some((span, is_string)),
                Some((first, was_string)) if was_string != is_string => {
                    self.members_of_two_kinds(name, (first, was_string), (span, is_string));
                    return Err(Type::Error);
                }
                Some(_) => {}
            }
            if let EnumValue::Number(number) = value {
                next = number + 1.0;
            }
            held.push((name.symbol, value));
        }
        let mut strings: Vec<u32> = held
            .iter()
            .filter_map(|&(_, value)| match value {
                EnumValue::String(string) => Some(string),
                EnumValue::Number(_) | EnumValue::Whole(_) => None,
            })
            .collect();
        strings.sort_unstable();
        strings.dedup();
        let kept_as = if strings.is_empty() {
            Type::Number
        } else {
            Type::StringSet(self.string_sets.set_of_numbers(strings))
        };
        Ok((held, kept_as))
    }

    /// The members of an enum stored as the type written at `stored_as`,
    /// each a whole number that fits it.
    // types #enums
    fn whole_members(
        &mut self,
        stored_as: TypeId,
        members: &[Placed<EnumMember>],
    ) -> Result<Read, Type> {
        let integer = self.integer_stored_as(stored_as)?;
        let mut held: Vec<(Symbol, EnumValue)> = Vec::new();
        // `None` after a member with an error, which has no value to count
        // on from.
        let mut next = Some(0);
        for member in members {
            let EnumMember { name, value } = member.node;
            let whole = match value {
                None => next.filter(|&whole| self.member_fits(name, None, whole, integer)),
                Some(written) => match self.written_enum_value(written, true) {
                    None => return Err(self.no_enum_value(written)),
                    Some(EnumValue::Whole(whole)) => Some(whole)
                        .filter(|&whole| self.member_fits(name, Some(written), whole, integer)),
                    Some(other) => {
                        self.member_not_whole(written, other, stored_as, integer);
                        None
                    }
                },
            };
            next = whole.map(|whole| whole + 1);
            held.push((name.symbol, EnumValue::Whole(whole.unwrap_or(0))));
        }
        Ok((held, Type::Integer(integer)))
    }

    /// The error for a member whose value is not a number or a string
    /// written out: one worked out, as in `1 << 2`, is not built, and any
    /// other value is not one a member can have.
    fn no_enum_value(&mut self, written: ExprId) -> Type {
        let span = self.tree.expr_span(written);
        let other_literal = matches!(
            self.tree.expr(written),
            Expr::Bool(_) | Expr::Null | Expr::Template { .. } | Expr::Array(_) | Expr::Object(_)
        );
        if !other_literal {
            return self.unbuilt(span, UNBUILT_VALUE);
        }
        self.diagnostics.push(Diagnostic::new(
            ErrorName::TypeMismatch,
            "a member of an `enum` is a number or a string".to_owned(),
            span,
            "this is neither".to_owned(),
        ));
        Type::Error
    }

    /// The integer type written after the name of an enum, with an error
    /// for any other type.
    fn integer_stored_as(&mut self, written: TypeId) -> Result<Integer, Type> {
        let ty = self.written_type(written);
        let help = match self.resolve(ty) {
            Type::Integer(integer) => return Ok(integer),
            Type::Error => return Err(Type::Error),
            Type::Number => {
                "an `enum` with no type written is stored as a `number`: leave \
                             `: number` out"
            }
            Type::String => {
                "an `enum` with no type written holds strings: leave `: string` \
                             out, and give each member its string"
            }
            _ => INTEGER_TYPES,
        };
        let label = format!("this is {}", self.described(ty));
        Err(self.stored_as_no_integer(self.tree.type_span(written), label, help))
    }

    /// The error for an enum whose own name is the type written for it, at
    /// `used`.
    pub(super) fn enum_stored_as_itself(&mut self, used: Span) -> Type {
        self.stored_as_no_integer(used, "this is the `enum` itself".to_owned(), INTEGER_TYPES)
    }

    fn stored_as_no_integer(&mut self, span: Span, label: String, help: &str) -> Type {
        let diagnostic = Diagnostic::new(
            ErrorName::TypeMismatch,
            "the type written for an `enum` is an integer type".to_owned(),
            span,
            label,
        );
        self.diagnostics.push(diagnostic.with_help(help.to_owned()));
        Type::Error
    }

    /// Whether `whole`, the value of the member `name`, fits `integer`,
    /// with an error when it does not. `written` is the value as it is
    /// written, for a member that has one.
    fn member_fits(
        &mut self,
        name: Name,
        written: Option<ExprId>,
        whole: i128,
        integer: Integer,
    ) -> bool {
        if (integer.min()..=integer.max()).contains(&whole) {
            return true;
        }
        let described = integer.described();
        let label = format!("{described} holds {} to {}", integer.min(), integer.max());
        let diagnostic = match written {
            Some(written) => {
                let text = self.number_as_written(written).unwrap_or_default();
                let message = format!("`{text}` does not fit in {described}");
                let span = self.tree.expr_span(written);
                Diagnostic::new(ErrorName::LiteralOutOfRange, message, span, label)
            }
            None => {
                let text = self.tree.text(name.symbol);
                let message = format!("`{text}` is {whole}, which does not fit in {described}");
                Diagnostic::new(ErrorName::LiteralOutOfRange, message, name.span, label).with_help(
                    "a member with no value is one more than the member before it".to_owned(),
                )
            }
        };
        self.diagnostics.push(diagnostic);
        false
    }

    /// The error for a member of an enum stored as `integer` whose value
    /// is a string, or a number that is not whole.
    fn member_not_whole(
        &mut self,
        written: ExprId,
        value: EnumValue,
        stored_as: TypeId,
        integer: Integer,
    ) {
        let span = self.tree.expr_span(written);
        let described = integer.described();
        let found = match value {
            EnumValue::String(_) => "a string",
            EnumValue::Number(_) | EnumValue::Whole(_) => "not a whole number",
        };
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("a member of an `enum` stored as {described} is a whole number"),
                span,
                format!("this is {found}"),
            )
            .with_secondary(
                self.tree.type_span(stored_as),
                format!("the members are stored as {described}"),
            ),
        );
    }

    /// The value a member of an enum is written with, when that is a
    /// number or a string. With `whole`, a number written with digits only
    /// is read as a whole number.
    fn written_enum_value(&mut self, written: ExprId, whole: bool) -> Option<EnumValue> {
        let tree = self.tree;
        let number = |symbol: Symbol, sign: i8| {
            let text = tree.text(symbol);
            match literal::whole(text).filter(|_| whole) {
                Some(whole) => EnumValue::Whole(i128::from(sign).saturating_mul(whole)),
                None => EnumValue::Number(f64::from(sign) * literal::number(text)),
            }
        };
        match tree.expr(written) {
            Expr::Number(symbol) => Some(number(*symbol, 1)),
            Expr::Unary {
                op: UnaryOp::Negate,
                operand,
            } => match tree.expr(*operand) {
                Expr::Number(symbol) => Some(number(*symbol, -1)),
                _ => None,
            },
            Expr::String(symbol) => {
                let text = literal::string(tree.text(*symbol)).ok()?;
                let set = self.string_sets.set_of(&[&text]);
                self.string_sets.only_string(set).map(EnumValue::String)
            }
            _ => None,
        }
    }

    fn members_of_two_kinds(&mut self, member: Name, first: (Span, bool), other: (Span, bool)) {
        let kind = |is_string: bool| if is_string { "a string" } else { "a number" };
        let mut diagnostic = Diagnostic::new(
            ErrorName::TypeMismatch,
            "the members of an `enum` are all numbers or all strings".to_owned(),
            other.0,
            format!("this is {}", kind(other.1)),
        )
        .with_secondary(first.0, format!("this is {}", kind(first.1)));
        if other.0 == member.span {
            let text = self.tree.text(member.symbol);
            diagnostic = diagnostic.with_help(format!(
                "a member with no value is a number: give it a string, as in `{text} = \"...\"`"
            ));
        }
        self.diagnostics.push(diagnostic);
    }

    /// Whether the expression is the name of an enum.
    pub(super) fn is_enum(&self, id: ExprId) -> bool {
        let Some(Definition::Item(stmt)) = self.names.definition(id) else {
            return false;
        };
        match self.tree.stmt(stmt) {
            Stmt::Item(item) => matches!(item.kind, ItemKind::Enum { .. }),
            _ => false,
        }
    }

    /// The type of `id`, which is `object.name` where `object` names an
    /// enum: the enum, with an error when it has no such member.
    // types #enums
    pub(super) fn enum_member(&mut self, id: ExprId, object: ExprId, name: Name) -> Type {
        let Some(Definition::Item(stmt)) = self.names.definition(object) else {
            return Type::Error;
        };
        let ty = self.declared_type(stmt, self.tree.expr_span(object));
        let Type::Enum(of) = ty else {
            return Type::Error;
        };
        let mut members = self.enums.members(of).iter();
        if let Some(&(_, value)) = members.find(|(member, _)| *member == name.symbol) {
            self.enum_members.insert(id, value);
            return ty;
        }
        let tree = self.tree;
        let (text, of_text) = (tree.text(name.symbol), tree.text(self.enums.name(of)));
        let names = self.enums.members(of).iter();
        let names: Vec<String> = names
            .map(|&(member, _)| format!("`{}`", tree.text(member)))
            .collect();
        let label = match &names[..] {
            [] => format!("`{of_text}` has no members"),
            [only] => format!("`{of_text}` has {only}"),
            [first @ .., last] => format!("`{of_text}` has {} and {last}", first.join(", ")),
        };
        self.diagnostics.push(Diagnostic::new(
            ErrorName::UnknownMember,
            format!("`{of_text}` has no member `{text}`"),
            name.span,
            label,
        ));
        Type::Error
    }

    /// Reports `===` or `!==` between a value of an enum and a value that
    /// is not of an enum. Returns whether it did.
    // types #enums
    pub(super) fn enum_beside_other_type(&mut self, op: BinaryOp, left: Side, right: Side) -> bool {
        let inside = |ty: Type| self.without_null(self.resolve(ty));
        let (of, other) = match (inside(left.1), inside(right.1)) {
            (Type::Enum(_), Type::Enum(_) | Type::Null | Type::Error) => return false,
            (Type::Null | Type::Error, Type::Enum(_)) => return false,
            (Type::Enum(of), _) => (of, right.0),
            (_, Type::Enum(of)) => (of, left.0),
            _ => return false,
        };
        let tree = self.tree;
        let of_text = tree.text(self.enums.name(of));
        let written = self.written_enum_value(other, true);
        let members = self.enums.members(of);
        let help = match written {
            Some(written) => {
                let same = |&&(_, value): &&(Symbol, EnumValue)| match (value, written) {
                    (EnumValue::Number(value), EnumValue::Whole(written)) => {
                        value == written as f64
                    }
                    _ => value == written,
                };
                match members.iter().find(same) {
                    Some(&(member, _)) => {
                        format!("compare it with `{of_text}.{}`", tree.text(member))
                    }
                    None => format!("no member of `{of_text}` has this value"),
                }
            }
            None => {
                let used_as = self.described(self.enums.used_as(of));
                let member = match members.first() {
                    Some(&(member, _)) => format!(", as in `{of_text}.{}`", tree.text(member)),
                    None => String::new(),
                };
                format!(
                    "compare it with a member of `{of_text}`{member}, or give the `{of_text}` \
                     to {used_as} first"
                )
            }
        };
        let rule = format!("`{}` compares two values of one type", op.text());
        let diagnostic = self.of_two_types(&rule, left, right);
        self.diagnostics.push(diagnostic.with_help(help));
        true
    }

    /// One side of an operator that works on numbers or on strings. A
    /// value of an enum is used there as the value it stands for.
    // types #enums
    pub(super) fn enum_as_value(&mut self, side: Side) -> Side {
        let Type::Enum(of) = self.resolve(side.1) else {
            return side;
        };
        let used_as = self.enums.used_as(of);
        self.conversions.insert(side.0, used_as);
        (side.0, used_as)
    }
}
