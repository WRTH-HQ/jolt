//! Unions of values of different types, such as `string | number`: which
//! types one holds, what fits it, and what `typeof` says about a value.

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::source::Span;
use crate::syntax::{Expr, ExprId, Symbol, TypeId, UnaryOp};

use super::checker::{Body, Checker};
use super::ty::{Type, Union};

/// What `typeof` says about a value. A union holds one type of each at
/// most, so this also tells its types apart in a running program.
// types #union-types
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Number,
    Boolean,
    String,
}

impl Kind {
    const ALL: [Self; 3] = [Self::Number, Self::Boolean, Self::String];

    /// The kind of a value of the type, for a type a union can hold or
    /// one that becomes such a type without being asked.
    pub fn of(ty: Type) -> Option<Self> {
        match ty {
            Type::Number | Type::Integer(_) | Type::Undecided(_) => Some(Self::Number),
            Type::Boolean => Some(Self::Boolean),
            Type::String | Type::StringSet(_) => Some(Self::String),
            _ => None,
        }
    }

    /// The string `typeof` gives.
    pub fn name(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::String => "string",
        }
    }

    fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The number that stands for the kind in a running program.
    pub fn tag(self) -> u64 {
        self as u64
    }
}

/// Every union type of a program. Two unions of the same types are one
/// type, in whatever order they are written.
#[derive(Debug, Default)]
pub struct Unions {
    unions: Vec<Members>,
    by_members: HashMap<Vec<Type>, Union>,
}

#[derive(Debug)]
struct Members {
    /// Ordered by kind.
    by_kind: Vec<Type>,
    /// In the order the program first wrote them.
    written: Vec<Type>,
    /// The name of the first declaration that gave the type one.
    name: Option<Symbol>,
}

impl Unions {
    fn intern(&mut self, written: Vec<Type>) -> Union {
        let mut by_kind = written.clone();
        by_kind.sort_by_key(|&member| Kind::of(member));
        if let Some(&union) = self.by_members.get(&by_kind) {
            return union;
        }
        let union = Union::new(self.unions.len());
        self.by_members.insert(by_kind.clone(), union);
        self.unions.push(Members {
            by_kind,
            written,
            name: None,
        });
        union
    }

    /// The types a union holds, ordered by kind.
    pub(super) fn members(&self, union: Union) -> &[Type] {
        &self.unions[union.index()].by_kind
    }

    /// The type of the union that a value of type `found` is held as.
    pub(super) fn member_for(&self, union: Union, found: Type) -> Option<Type> {
        let kind = Kind::of(found)?;
        let mut members = self.members(union).iter().copied();
        members.find(|&member| Kind::of(member) == Some(kind))
    }
}

impl Checker<'_> {
    /// The union of `members`, each with the place it is written at. A
    /// union written inside is taken apart, and a type written twice
    /// counts once.
    // types #union-types
    pub(super) fn union_of(&mut self, span: Span, members: &[(TypeId, Type)]) -> Type {
        let mut held: Vec<(TypeId, Type)> = Vec::new();
        for &(id, member) in members {
            let parts = match member {
                Type::Union(inner) => self.unions.members(inner).to_vec(),
                member => vec![member],
            };
            for part in parts {
                if Kind::of(part).is_none() || matches!(part, Type::StringSet(_)) {
                    let what = match part {
                        Type::Object(_) => "a union that holds an object",
                        Type::StringSet(_) => "a union of a set of strings and other types",
                        _ => "a union of these types",
                    };
                    return self.unbuilt(span, what);
                }
                let same_kind = |&&(_, other): &&(TypeId, Type)| Kind::of(other) == Kind::of(part);
                match held.iter().find(same_kind) {
                    Some(&(_, other)) if other == part => {}
                    Some(&(first, other)) => return self.same_kind(first, other, id, part),
                    None => held.push((id, part)),
                }
            }
        }
        match held[..] {
            [(_, only)] => only,
            _ => {
                let written = held.iter().map(|&(_, member)| member).collect();
                Type::Union(self.unions.intern(written))
            }
        }
    }

    fn same_kind(
        &mut self,
        first: TypeId,
        first_ty: Type,
        second: TypeId,
        second_ty: Type,
    ) -> Type {
        let (first_text, second_text) = (self.type_text(first_ty), self.type_text(second_ty));
        let label = "`typeof` says `\"number\"` for this";
        let diagnostic = Diagnostic::new(
            ErrorName::AmbiguousUnion,
            format!("`{first_text}` and `{second_text}` cannot be told apart in a union"),
            self.tree.type_span(second),
            format!("{label} too"),
        )
        .with_secondary(self.tree.type_span(first), label.to_owned())
        .with_help("a union holds one number type at most".to_owned());
        self.diagnostics.push(diagnostic);
        Type::Error
    }

    /// Gives a union the name of its declaration, for messages. The first
    /// name a type gets stays.
    pub(super) fn name_union(&mut self, ty: Type, name: Symbol) {
        if let Type::Union(union) = ty {
            self.unions.unions[union.index()].name.get_or_insert(name);
        }
    }

    /// A union as it is written in code.
    pub(super) fn union_text(&self, union: Union) -> String {
        let members = &self.unions.unions[union.index()];
        if let Some(name) = members.name {
            return self.tree.text(name).to_owned();
        }
        let written = members.written.iter();
        let texts: Vec<String> = written.map(|&member| self.type_text(member)).collect();
        texts.join(" | ")
    }

    /// An optional union as it is written in code.
    pub(super) fn union_or_null_text(&self, union: Union) -> String {
        let text = self.union_text(union);
        if self.unions.unions[union.index()].name.is_some() {
            format!("{text}?")
        } else {
            format!("{text} | null")
        }
    }

    /// Whether every type of `part` is a type of `whole`.
    pub(super) fn is_part_of_union(&self, part: Union, whole: Union) -> bool {
        let whole = self.unions.members(whole);
        let mut part = self.unions.members(part).iter();
        part.all(|member| whole.contains(member))
    }

    /// The type of `typeof operand`: the set of the strings it can give.
    // types #union-types
    pub(super) fn type_of(&mut self, body: &mut Body, span: Span, operand: ExprId) -> Type {
        let ty = self.value_before_typeof(body, operand);
        let names: Vec<&str> = match self.resolve(ty) {
            Type::Error => return Type::Error,
            Type::Union(union) => {
                let members = self.unions.members(union).iter();
                let kinds = members.filter_map(|&member| Kind::of(member));
                kinds.map(Kind::name).collect()
            }
            Type::Optional(_) | Type::Null => {
                return self.unbuilt(span, "`typeof` of a value that may be `null`");
            }
            Type::Object(_) => vec!["object"],
            ty => match Kind::of(ty) {
                Some(kind) => vec![kind.name()],
                None => return Type::Error,
            },
        };
        Type::StringSet(self.string_sets.set_of(&names))
    }

    /// The type a union value is shown to have by `typeof operand ===
    /// name`, when `typeof_side` and `name_side` are those two.
    // types #union-types
    pub(super) fn asked_by_typeof(
        &self,
        typeof_side: ExprId,
        name_side: ExprId,
    ) -> Option<(ExprId, Type)> {
        let Expr::Unary {
            op: UnaryOp::Typeof,
            operand,
        } = self.tree.expr(typeof_side)
        else {
            return None;
        };
        let kind = Kind::named(&self.literal_text(name_side)?)?;
        let ty = self.exprs.get(operand).map(|&ty| self.resolve(ty));
        let Some(Type::Union(union)) = ty else {
            return None;
        };
        let mut members = self.unions.members(union).iter().copied();
        let member = members.find(|&member| Kind::of(member) == Some(kind))?;
        Some((*operand, member))
    }

    /// The union of the types of `union` that `keeps` keeps, or the one
    /// type when one is left. The whole union when none is: no value
    /// reaches such a place.
    pub(super) fn union_narrowed(&mut self, union: Union, keeps: impl Fn(Type) -> bool) -> Type {
        let members = &self.unions.unions[union.index()];
        let kept: Vec<Type> = members
            .written
            .iter()
            .copied()
            .filter(|&member| keeps(member))
            .collect();
        match kept[..] {
            [] => Type::Union(union),
            [only] => only,
            _ if kept.len() == members.written.len() => Type::Union(union),
            _ => Type::Union(self.unions.intern(kept)),
        }
    }

    /// The one type of the two results of `? :` in a place that asks for
    /// a union, when each of them fits it.
    // types #union-types
    pub(super) fn common_in_union(
        &mut self,
        then: (ExprId, Type),
        otherwise: (ExprId, Type),
        expected: Option<Type>,
    ) -> Option<Type> {
        let expected = expected?;
        let Type::Union(_) = self.without_null(expected) else {
            return None;
        };
        let fits =
            self.fit(then.0, then.1, expected) && self.fit(otherwise.0, otherwise.1, expected);
        fits.then_some(expected)
    }

    /// Adds, to an error about the value of `id`, how to find out which
    /// type it holds when it is a union. `wanted` is the type the place
    /// takes.
    // types #union-types
    pub(super) fn with_typeof_help(
        &self,
        diagnostic: Diagnostic,
        id: ExprId,
        ty: Type,
        wanted: Type,
    ) -> Diagnostic {
        let Type::Union(union) = self.resolve(ty) else {
            return diagnostic;
        };
        let wanted = self.unions.member_for(union, self.resolve(wanted));
        let first = self.unions.unions[union.index()].written.first().copied();
        let Some(kind) = wanted.or(first).and_then(Kind::of) else {
            return diagnostic;
        };
        let name = kind.name();
        let value = self.path_text(id).unwrap_or_else(|| "value".to_owned());
        diagnostic.with_help(format!(
            "`typeof` tells which type it holds, as in `if (typeof {value} === \"{name}\")`"
        ))
    }
}
