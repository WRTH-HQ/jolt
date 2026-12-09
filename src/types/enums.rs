//! Enums: the members of each, the value each member stands for, and what
//! a value of an enum is used as.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::literal;
use crate::names::Definition;
use crate::source::Span;
use crate::syntax::{EnumMember, Expr, ExprId, ItemKind, Name, Placed, Stmt, Symbol, UnaryOp};

use super::checker::Checker;
use super::expression::Side;
use super::ty::{Enum, Type};

/// The value a member of an enum stands for.
// types #enums
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnumValue {
    Number(f64),
    /// The number that stands for the string.
    String(u32),
}

#[derive(Debug)]
struct Members {
    name: Symbol,
    members: Vec<(Symbol, EnumValue)>,
    /// The type a value is stored as: a `number`, or the set of the
    /// strings of the members.
    kept_as: Type,
}

/// Every enum of a program.
#[derive(Debug, Default)]
pub struct Enums {
    enums: Vec<Members>,
}

impl Enums {
    /// The type a value of the enum is stored as: a `number`, or the set
    /// of the strings of its members.
    pub(super) fn kept_as(&self, of: Enum) -> Type {
        self.enums[of.index()].kept_as
    }

    /// The type a value of the enum is used as where its own value is
    /// asked for: a `number` or a `string`.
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
    pub(super) fn enum_type(&mut self, name: Name, members: &[Placed<EnumMember>]) -> Type {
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
                    let Some(value) = self.written_enum_value(written) else {
                        let what = "a member of an `enum` with a value that is not a number or a \
                                    string";
                        return self.unbuilt(span, what);
                    };
                    (span, value)
                }
            };
            let is_string = matches!(value, EnumValue::String(_));
            match first {
                None => first = Some((span, is_string)),
                Some((first, was_string)) if was_string != is_string => {
                    self.members_of_two_kinds(name, (first, was_string), (span, is_string));
                    return Type::Error;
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
                EnumValue::Number(_) => None,
            })
            .collect();
        strings.sort_unstable();
        strings.dedup();
        let kept_as = if strings.is_empty() {
            Type::Number
        } else {
            Type::StringSet(self.string_sets.set_of_numbers(strings))
        };
        let made = Enum::new(self.enums.enums.len());
        self.enums.enums.push(Members {
            name: name.symbol,
            members: held,
            kept_as,
        });
        Type::Enum(made)
    }

    /// The value a member of an enum is written with, when that is a
    /// number or a string.
    fn written_enum_value(&mut self, written: ExprId) -> Option<EnumValue> {
        let tree = self.tree;
        let number = |symbol: Symbol| literal::number(tree.text(symbol));
        match tree.expr(written) {
            Expr::Number(symbol) => Some(EnumValue::Number(number(*symbol))),
            Expr::Unary {
                op: UnaryOp::Negate,
                operand,
            } => match tree.expr(*operand) {
                Expr::Number(symbol) => Some(EnumValue::Number(-number(*symbol))),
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
