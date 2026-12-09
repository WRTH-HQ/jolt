//! Types that are a fixed set of strings, such as `"asc" | "desc"`, and
//! unions as they are written.

use std::collections::{HashMap, HashSet};

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::literal;
use crate::source::Span;
use crate::syntax::{self, BinaryOp, Expr, ExprId, Symbol, TypeId};

use super::checker::Checker;
use super::expression::Side;
use super::narrowing::Shows;
use super::ty::{StringSet, Type};
use crate::path::Path;

/// Every such type of a program, and every string one of them holds. Two
/// types with the same strings are one type.
// types #union-types
#[derive(Debug, Default)]
pub struct StringSets {
    /// Each string, at the number that stands for it in a running program.
    texts: Vec<String>,
    by_text: HashMap<String, u32>,
    sets: Vec<Set>,
    by_members: HashMap<Vec<u32>, StringSet>,
}

#[derive(Debug)]
struct Set {
    /// The numbers of its strings, the smallest first.
    members: Vec<u32>,
    /// The name of the first declaration that gave the type one.
    name: Option<Symbol>,
}

/// What the checks leave of a set of strings.
#[derive(Debug, Clone, Copy)]
pub(super) struct StringsLeft {
    /// The set of the strings a value can still be. `None` when every
    /// string is ruled out.
    pub(super) left: Option<Type>,
    /// Whether a check has shown the value to be one of the strings.
    pub(super) is_one: bool,
}

impl StringSets {
    fn number_of(&mut self, text: String) -> u32 {
        if let Some(&number) = self.by_text.get(&text) {
            return number;
        }
        let number = self.texts.len() as u32;
        self.texts.push(text.clone());
        self.by_text.insert(text, number);
        number
    }

    fn intern(&mut self, mut members: Vec<u32>) -> StringSet {
        members.sort_unstable();
        members.dedup();
        if let Some(&set) = self.by_members.get(&members) {
            return set;
        }
        let set = StringSet::new(self.sets.len());
        self.by_members.insert(members.clone(), set);
        self.sets.push(Set {
            members,
            name: None,
        });
        set
    }

    fn members(&self, set: StringSet) -> &[u32] {
        &self.sets[set.index()].members
    }

    /// The set of `texts`.
    pub(super) fn set_of(&mut self, texts: &[&str]) -> StringSet {
        let numbers = texts.iter().map(|&text| self.number_of(text.to_owned()));
        let numbers = numbers.collect();
        self.intern(numbers)
    }

    /// The set of the strings with these numbers.
    pub(super) fn set_of_numbers(&mut self, numbers: Vec<u32>) -> StringSet {
        self.intern(numbers)
    }

    /// The number of the one string of a set that holds one.
    pub(super) fn only_string(&self, set: StringSet) -> Option<u32> {
        match self.members(set) {
            &[only] => Some(only),
            _ => None,
        }
    }

    /// Every string, at the number that stands for it.
    pub(super) fn texts(&self) -> &[String] {
        &self.texts
    }

    /// The number that stands for `text`, when a type holds it.
    pub(super) fn number(&self, text: &str) -> Option<u32> {
        self.by_text.get(text).copied()
    }
}

impl Checker<'_> {
    /// The type written as one string literal.
    pub(super) fn string_literal_type(&mut self, span: Span, literal: Symbol) -> Type {
        match literal::string(self.tree.text(literal)) {
            Ok(text) => {
                let number = self.string_sets.number_of(text);
                Type::StringSet(self.string_sets.intern(vec![number]))
            }
            Err(escape) => self.invalid_escape(span, &escape),
        }
    }

    /// The type written as `members` with `|` between them.
    // types #union-types, types #optional
    pub(super) fn union_type(&mut self, span: Span, members: &[TypeId]) -> Type {
        let mut strings = Vec::new();
        let mut others = Vec::new();
        let mut has_null = false;
        for &member in members {
            if matches!(self.tree.ty(member), syntax::Type::Null) {
                has_null = true;
                continue;
            }
            match self.written_type(member) {
                Type::Error => return Type::Error,
                Type::Optional(optional) => {
                    has_null = true;
                    others.push((member, self.optionals.inner(optional)));
                }
                ty => others.push((member, ty)),
            }
        }
        let mut only_strings = true;
        for &(_, other) in &others {
            match other {
                Type::StringSet(set) => strings.extend_from_slice(self.string_sets.members(set)),
                _ => only_strings = false,
            }
        }
        let ty = match &others[..] {
            [] => return self.unbuilt(span, "`null` as a type on its own"),
            _ if only_strings => Type::StringSet(self.string_sets.intern(strings)),
            // `T | null` is `T?`, whatever `T` is.
            &[(_, only)] => only,
            others => self.union_of(span, others),
        };
        if has_null { self.optional(ty) } else { ty }
    }

    /// Gives a set of strings the name of its declaration, for messages.
    /// The first name a type gets stays.
    pub(super) fn name_string_set(&mut self, ty: Type, name: Symbol) {
        if let Type::StringSet(set) = ty {
            self.string_sets.sets[set.index()].name.get_or_insert(name);
        }
    }

    /// The set of every string of two sets.
    pub(super) fn sets_together(&mut self, first: StringSet, second: StringSet) -> StringSet {
        let mut members = self.string_sets.members(first).to_vec();
        members.extend_from_slice(self.string_sets.members(second));
        self.string_sets.intern(members)
    }

    /// The set of strings a value of type `ty` is one of: `ty` itself, or
    /// the set that a union holds.
    pub(super) fn set_in(&self, ty: Type) -> Option<StringSet> {
        let ty = match self.without_null(ty) {
            Type::Union(union) => self.unions.member_for(union, Type::String)?,
            ty => ty,
        };
        match ty {
            Type::StringSet(set) => Some(set),
            _ => None,
        }
    }

    /// The type of the string literal `id` in a place that asks for an
    /// `expected`, when that has a set of strings and it holds the literal.
    pub(super) fn literal_in_set(&self, id: ExprId, expected: Type) -> Option<Type> {
        let set = self.set_in(expected)?;
        let number = self.string_sets.number(&self.literal_text(id)?)?;
        let members = self.string_sets.members(set);
        members.contains(&number).then_some(Type::StringSet(set))
    }

    /// What `value === other` shows about the path `value`, when it is
    /// one of a set of strings and `other` is one of them written out: the
    /// path, and the number of that string.
    // types #union-types
    pub(super) fn shown_by_equal_to_string(
        &self,
        value: ExprId,
        other: ExprId,
    ) -> Option<(Path, u32)> {
        let set = self.set_in(*self.exprs.get(&value)?)?;
        let string = self.string_sets.number(&self.literal_text(other)?)?;
        let holds = self.string_sets.members(set).contains(&string);
        let path = holds.then(|| self.checked_path(value)).flatten()?;
        Some((path, string))
    }

    /// The strings of `set` that a value can still be, where `knows` says
    /// what the checks have shown about it.
    // types #union-types
    pub(super) fn strings_left(
        &mut self,
        set: StringSet,
        knows: impl Fn(Shows) -> bool,
    ) -> StringsLeft {
        let (left, is_one) = self.strings_kept(set, knows);
        let left = match left.len() {
            0 => None,
            _ => Some(Type::StringSet(self.string_sets.set_of_numbers(left))),
        };
        StringsLeft { left, is_one }
    }

    /// The numbers of the strings of `set` that a value can still be, and
    /// whether a check has shown it to be one of them.
    fn strings_kept(&self, set: StringSet, knows: impl Fn(Shows) -> bool) -> (Vec<u32>, bool) {
        let strings = self.string_sets.members(set);
        let shown: Vec<u32> = strings
            .iter()
            .copied()
            .filter(|&string| knows(Shows::IsString(string)))
            .collect();
        let is_one = !shown.is_empty();
        let mut left = if is_one { shown } else { strings.to_vec() };
        left.retain(|&string| !knows(Shows::IsNotString(string)));
        (left, is_one)
    }

    /// The numbers of the strings of `set` that a value can no longer be,
    /// and whether a check has shown it to be one of the others.
    pub(super) fn strings_ruled_out(
        &self,
        set: StringSet,
        knows: impl Fn(Shows) -> bool,
    ) -> (Vec<u32>, bool) {
        let is_null = knows(Shows::Null);
        let (kept, is_one) = self.strings_kept(set, knows);
        let kept: HashSet<u32> = kept.into_iter().filter(|_| !is_null).collect();
        let mut gone = self.string_sets.members(set).to_vec();
        gone.retain(|string| !kept.contains(string));
        (gone, is_one)
    }

    /// The text of `id` when it is a string literal.
    pub(super) fn literal_text(&self, id: ExprId) -> Option<String> {
        let Expr::String(symbol) = self.tree.expr(id) else {
            return None;
        };
        literal::string(self.tree.text(*symbol)).ok()
    }

    /// Whether every string of `found` is a string of `expected`.
    pub(super) fn is_part_of(&self, found: StringSet, expected: StringSet) -> bool {
        let expected = self.string_sets.members(expected);
        let mut found = self.string_sets.members(found).iter();
        found.all(|member| expected.contains(member))
    }

    /// The strings of a set, in the order the program first wrote them.
    pub(super) fn strings_of(&self, set: StringSet) -> impl Iterator<Item = &str> {
        let members = self.string_sets.members(set).iter();
        members.map(|&member| self.string_sets.texts[member as usize].as_str())
    }

    /// A set of strings as it is written in code.
    pub(super) fn string_set_text(&self, set: StringSet) -> String {
        if let Some(name) = self.string_sets.sets[set.index()].name {
            return self.tree.text(name).to_owned();
        }
        let strings: Vec<String> = self.strings_of(set).map(quoted).collect();
        strings.join(" | ")
    }

    /// A set of strings or `null` as it is written in code.
    pub(super) fn string_set_or_null_text(&self, set: StringSet) -> String {
        let text = self.string_set_text(set);
        let is_one_word = self.string_sets.sets[set.index()].name.is_some()
            || self.string_sets.only_string(set).is_some();
        if is_one_word {
            format!("{text}?")
        } else {
            format!("{text} | null")
        }
    }

    /// A set of strings as a message names it.
    pub(super) fn string_set_described(&self, set: StringSet) -> String {
        let text = self.string_set_text(set);
        let named = self.string_sets.sets[set.index()].name.is_some();
        match self.string_sets.members(set) {
            _ if named => Self::with_article(&text),
            [_] => format!("`{text}`"),
            _ => format!("one of `{text}`"),
        }
    }

    /// The value of `id`, a `found`, as a mismatch with a set of strings
    /// names it: a literal by its text, since its type says less.
    pub(super) fn value_described(&self, id: ExprId, found: Type) -> String {
        match (self.tree.expr(id), found) {
            (Expr::String(literal), Type::String) => {
                format!("the string `{}`", self.tree.text(*literal))
            }
            _ => self.described(found),
        }
    }

    /// The types of the two sides of `===` or `!==` between a set of
    /// strings and a string literal. The literal is then one of the set,
    /// and one that the set does not hold is an error. `None` for any
    /// other two sides.
    // types #union-types
    pub(super) fn compared_with_string_set(
        &mut self,
        op: BinaryOp,
        left: Side,
        right: Side,
    ) -> Option<(Type, Type)> {
        let is_set = |checker: &Self, side: Side| checker.set_in(side.1).is_some();
        let literal_is_left = if is_set(self, left) && self.literal_text(right.0).is_some() {
            false
        } else if is_set(self, right) && self.literal_text(left.0).is_some() {
            true
        } else {
            return None;
        };
        let (set, literal) = if literal_is_left {
            (right, left)
        } else {
            (left, right)
        };
        let literal_ty = match self.literal_in_set(literal.0, set.1) {
            Some(ty) => {
                self.exprs.insert(literal.0, ty);
                ty
            }
            None => self.never_equal(op, set, literal.0),
        };
        Some(if literal_is_left {
            (literal_ty, set.1)
        } else {
            (set.1, literal_ty)
        })
    }

    fn never_equal(&mut self, op: BinaryOp, set: Side, literal: ExprId) -> Type {
        let described = self.described(set.1);
        let text = self.value_described(literal, Type::String);
        let diagnostic = Diagnostic::new(
            ErrorName::TypeMismatch,
            format!(
                "`{}` compares {described} with {text}, which is not one of its strings",
                op.text()
            ),
            self.tree.expr_span(literal),
            "the two are never equal".to_owned(),
        )
        .with_secondary(self.tree.expr_span(set.0), format!("this is {described}"));
        let diagnostic = self.with_strings_that_fit(diagnostic, literal, set.1);
        self.diagnostics.push(diagnostic);
        Type::Error
    }

    /// The type of one side of `<` and the like, where a set of strings
    /// is used as a `string`.
    pub(super) fn as_string(&mut self, side: Side) -> Type {
        let ty = self.resolve(side.1);
        if let Type::StringSet(_) = ty {
            self.fit(side.0, ty, Type::String);
            return Type::String;
        }
        ty
    }

    /// Adds to a mismatch what would fit a place of the type `expected`,
    /// which takes a set of strings. `id` is the value that does not fit.
    // types #union-types
    pub(super) fn with_strings_that_fit(
        &self,
        diagnostic: Diagnostic,
        id: ExprId,
        expected: Type,
    ) -> Diagnostic {
        let Some(set) = self.set_in(expected) else {
            return diagnostic;
        };
        let strings: Vec<String> = self.strings_of(set).map(quoted).collect();
        let listed = match &strings[..] {
            [only] => format!("`{only}`"),
            [first @ .., last] => {
                let first: Vec<String> = first.iter().map(|text| format!("`{text}`")).collect();
                format!("{} or `{last}`", first.join(", "))
            }
            [] => return diagnostic,
        };
        // A union takes values that are not strings as well.
        let among = match self.without_null(expected) {
            Type::Union(_) => "as a string, ",
            _ => "",
        };
        if self.literal_text(id).is_some() {
            return diagnostic.with_help(format!("{among}what fits here is {listed}"));
        }
        diagnostic.with_help(format!(
            "{among}only the literal {listed} fits, or a value that already has this type"
        ))
    }
}

/// A string as a literal that stands for it.
pub(super) fn quoted(text: &str) -> String {
    format!("{text:?}")
}
