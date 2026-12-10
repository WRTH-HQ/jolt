//! Unions of values of different types, such as `string | number`, and of
//! objects that a field tells apart: which types one holds, what fits it,
//! and what `typeof` says about a value.

use std::collections::{HashMap, HashSet};

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::literal;
use crate::source::Span;
use crate::syntax::{Expr, ExprId, Name, Placed, Property, PropertyName, Symbol, TypeId, UnaryOp};

use super::checker::{Body, Checker};
use super::narrowing::Shows;
use super::object::{Always, Field, Used};
use super::string_set::quoted;
use super::ty::{Object, Type, Union};
use crate::path::Path;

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
            Type::Number | Type::F32 | Type::Integer(_) | Type::Undecided(_) => Some(Self::Number),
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

    /// The number that stands for the kind in a running program.
    pub fn tag(self) -> u64 {
        self as u64
    }
}

/// The number that says, in a running program, that a union holds its
/// type `member`. It is the same in every union that holds the type, so
/// one union is read as another as it is.
// types #union-types
fn label(member: Type) -> u32 {
    match member {
        Type::Object(object) => (Kind::ALL.len() + object.index()) as u32,
        member => Kind::of(member).map_or(0, |kind| kind.tag() as u32),
    }
}

/// A value, what is shown about it when a question about its type gets
/// one answer, and what is shown when it gets another.
pub(super) type Asked = (ExprId, Vec<Shows>, Vec<Shows>);

/// Every union type of a program. Two unions of the same types are one
/// type, in whatever order they are written.
#[derive(Debug, Default)]
pub struct Unions {
    unions: Vec<Members>,
    by_members: HashMap<Vec<Type>, Union>,
}

#[derive(Debug)]
struct Members {
    /// Ordered by tag.
    by_tag: Vec<Type>,
    /// The number that stands for each type in a running program.
    tags: Vec<u32>,
    /// In the order the program first wrote them.
    written: Vec<Type>,
    /// The name of the first declaration that gave the type one.
    name: Option<Symbol>,
    /// The first field that tells its objects apart, for a union that
    /// holds more than one.
    told_by: Option<Symbol>,
}

/// The one value that a field holds in one of the objects of a union. A
/// field tells the objects apart when each has it with one string or one
/// whole number and no two have the same, or when one has it as `true`
/// and the other as `false`.
// types #union-types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Told {
    /// The number that stands for the string.
    String(u32),
    Always(Always),
}

impl Told {
    fn is_same_kind(self, other: Self) -> bool {
        match (self, other) {
            (Self::String(_), Self::String(_)) => true,
            (Self::Always(first), Self::Always(second)) => first.ty() == second.ty(),
            _ => false,
        }
    }
}

impl Unions {
    /// The union of `written`.
    pub(super) fn intern(&mut self, written: Vec<Type>, told_by: Option<Symbol>) -> Union {
        let mut by_tag: Vec<(Type, u32)> = written
            .iter()
            .map(|&member| (member, label(member)))
            .collect();
        by_tag.sort_by_key(|&(_, tag)| tag);
        let (by_tag, tags): (Vec<Type>, Vec<u32>) = by_tag.into_iter().unzip();
        if let Some(&union) = self.by_members.get(&by_tag) {
            return union;
        }
        let union = Union::new(self.unions.len());
        self.by_members.insert(by_tag.clone(), union);
        self.unions.push(Members {
            by_tag,
            tags,
            written,
            name: None,
            told_by,
        });
        union
    }

    /// The types a union holds, ordered by tag.
    pub(super) fn members(&self, union: Union) -> &[Type] {
        &self.unions[union.index()].by_tag
    }

    /// The number that says, in a running program, that a union holds
    /// its type `member`.
    pub(super) fn tag(&self, union: Union, member: Type) -> Option<u32> {
        let members = &self.unions[union.index()];
        let index = members.by_tag.iter().position(|&held| held == member)?;
        Some(members.tags[index])
    }

    /// The type of the union that a value of type `found` is held as.
    pub(super) fn member_for(&self, union: Union, found: Type) -> Option<Type> {
        let mut members = self.members(union).iter().copied();
        if let Type::Object(_) = found {
            return members.find(|&member| member == found);
        }
        let kind = Kind::of(found)?;
        members.find(|&member| Kind::of(member) == Some(kind))
    }

    /// The first field that tells the objects of the union apart, when it
    /// holds more than one.
    pub(super) fn told_by(&self, union: Union) -> Option<Symbol> {
        self.unions[union.index()].told_by
    }

    /// Whether one of the types the union holds is an object.
    pub(super) fn holds_object(&self, union: Union) -> bool {
        let mut members = self.members(union).iter();
        members.any(|member| matches!(member, Type::Object(_)))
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
                if let Type::Object(_) = part {
                    if !held.iter().any(|&(_, other)| other == part) {
                        held.push((id, part));
                    }
                    continue;
                }
                if Kind::of(part).is_none() {
                    return self.unbuilt(span, "a union of these types");
                }
                let same_kind = |&(_, other): &(TypeId, Type)| Kind::of(other) == Kind::of(part);
                let Some(index) = held.iter().position(same_kind) else {
                    held.push((id, part));
                    continue;
                };
                let (first, other) = held[index];
                match self.strings_together(other, part) {
                    Some(together) => held[index].1 = together,
                    None => return self.same_kind(first, other, id, part),
                }
            }
        }
        if let &[(_, only)] = &held[..] {
            return only;
        }
        let written: Vec<Type> = held.iter().map(|&(_, member)| member).collect();
        // objects #classes
        // The objects of classes are told apart by `instanceof`.
        let mut plain = objects_among(&written);
        plain.retain(|&object| !self.is_made_by_class(object));
        match self.told_apart_by(span, &plain) {
            Ok(told_by) => Type::Union(self.unions.intern(written, told_by)),
            Err(error) => error,
        }
    }

    /// The first field that tells `objects` apart, which the objects of a
    /// union need when it holds more than one.
    // types #union-types
    fn told_apart_by(&mut self, span: Span, objects: &[Object]) -> Result<Option<Symbol>, Type> {
        if objects.len() < 2 {
            return Ok(None);
        }
        // The field with the error could have been the one.
        let has_error = |object: &Object| {
            let mut fields = self.objects.fields(*object).iter();
            fields.any(|field| field.ty == Type::Error)
        };
        if objects.iter().any(has_error) {
            return Err(Type::Error);
        }
        let mut candidates = self.objects.fields(objects[0]).iter();
        let told_by = candidates.find(|field| self.told_in_each(objects, field.name).is_some());
        if let Some(told_by) = told_by {
            return Ok(Some(told_by.name));
        }
        let mut help = "give each a field that holds its own string, as in `kind: \"circle\"` and \
                        `kind: \"square\"`"
            .to_owned();
        if objects.len() == 2 {
            help.push_str(", or one that is `true` in one and `false` in the other");
        }
        let diagnostic = Diagnostic::new(
            ErrorName::AmbiguousUnion,
            "the objects of this union cannot be told apart".to_owned(),
            span,
            "no field has its own string or number in each of them".to_owned(),
        )
        .with_help(help);
        self.diagnostics.push(diagnostic);
        Err(Type::Error)
    }

    /// The one type that holds every value of two types of one kind,
    /// where there is one: two sets of strings are a set of all their
    /// strings, and a set beside `string` is `string`.
    fn strings_together(&mut self, first: Type, second: Type) -> Option<Type> {
        match (first, second) {
            _ if first == second => Some(first),
            (Type::String, Type::StringSet(_)) | (Type::StringSet(_), Type::String) => {
                Some(Type::String)
            }
            (Type::StringSet(first), Type::StringSet(second)) => {
                Some(Type::StringSet(self.sets_together(first, second)))
            }
            _ => None,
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

    /// Whether every type of `part` is a type of `whole`. Strings of a set
    /// are strings of a larger set, and of `string`.
    pub(super) fn is_part_of_union(&self, part: Union, whole: Union) -> bool {
        let strings = self.unions.member_for(whole, Type::String);
        let mut part = self.unions.members(part).iter();
        part.all(|&member| match (member, strings) {
            (Type::StringSet(_), Some(Type::String)) => true,
            (Type::StringSet(found), Some(Type::StringSet(expected))) => {
                self.is_part_of(found, expected)
            }
            _ => self.unions.members(whole).contains(&member),
        })
    }

    /// Whether a value of the type is one of the objects of a union, and
    /// nothing else.
    pub(super) fn is_union_of_objects(&self, ty: Type) -> bool {
        match self.resolve(ty) {
            Type::Union(union) => {
                let mut members = self.unions.members(union).iter();
                members.all(|member| matches!(member, Type::Object(_)))
            }
            _ => false,
        }
    }

    /// The objects a value of the type can be, when the type is a union.
    fn objects_of(&self, ty: Type) -> Vec<Object> {
        match self.resolve(ty) {
            Type::Union(union) => objects_among(self.unions.members(union)),
            _ => Vec::new(),
        }
    }

    /// The objects of no class that a value of the type can be, when the
    /// type is a union: the ones an object literal can make.
    // objects #classes
    fn plain_objects_of(&self, ty: Type) -> Vec<Object> {
        let mut objects = self.objects_of(ty);
        objects.retain(|&object| !self.is_made_by_class(object));
        objects
    }

    /// The first field that tells apart the objects a value of the type
    /// can be, when the type is a union that holds more than one.
    pub(super) fn told_by(&self, ty: Type) -> Option<Symbol> {
        match self.resolve(ty) {
            Type::Union(union) => self.unions.told_by(union),
            _ => None,
        }
    }

    /// The one value that the field `name` holds in each of `objects`,
    /// when it tells them apart.
    fn told_in_each(&self, objects: &[Object], name: Symbol) -> Option<Vec<Told>> {
        let mut values: Vec<Told> = Vec::new();
        let mut held: HashSet<Told> = HashSet::new();
        for &object in objects {
            let field = self.objects.field(object, name)?;
            let told = match (field.always, field.ty) {
                (Some(always), _) => Told::Always(always),
                (None, Type::StringSet(set)) => Told::String(self.string_sets.only_string(set)?),
                _ => return None,
            };
            let is_same_kind = values.first().is_none_or(|first| first.is_same_kind(told));
            if !is_same_kind || !held.insert(told) {
                return None;
            }
            values.push(told);
        }
        Some(values)
    }

    /// Each object of the union of objects `ty` with the one value its
    /// field `name` holds, when that field tells them apart.
    fn told_by_field(&self, ty: Type, name: Symbol) -> Option<Vec<(Type, Told)>> {
        if !self.is_union_of_objects(ty) {
            return None;
        }
        self.told_among(&self.objects_of(ty), name)
    }

    /// Each of `objects` with the one value its field `name` holds, when
    /// that field tells them apart.
    fn told_among(&self, objects: &[Object], name: Symbol) -> Option<Vec<(Type, Told)>> {
        let values = self.told_in_each(objects, name)?;
        let objects = objects.iter().map(|&object| Type::Object(object));
        Some(objects.zip(values).collect())
    }

    /// Whether the field `name` tells apart the objects of the union `ty`.
    pub(super) fn is_told_by(&self, ty: Type, name: Symbol) -> bool {
        self.told_by_field(ty, name).is_some()
    }

    /// The type of the field `name` of the union `ty` before a check, when
    /// the field tells its objects apart: the strings of all of them, a
    /// `number` or a `boolean`.
    // types #union-types
    pub(super) fn type_told_by(&mut self, ty: Type, name: Symbol) -> Option<Type> {
        let values = self.told_by_field(ty, name)?;
        let strings: Vec<u32> = values
            .iter()
            .filter_map(|&(_, told)| match told {
                Told::String(string) => Some(string),
                Told::Always(_) => None,
            })
            .collect();
        Some(match values.first()? {
            (_, Told::Always(always)) => always.ty(),
            (_, Told::String(_)) => Type::StringSet(self.string_sets.set_of_numbers(strings)),
        })
    }

    /// The value that a literal stands for in a field that tells objects
    /// apart.
    fn literal_told(&self, value: ExprId) -> Option<Told> {
        Some(match self.tree.expr(value) {
            Expr::Bool(value) => Told::Always(Always::Boolean(*value)),
            Expr::Number(number) => {
                let whole = literal::whole(self.tree.text(*number))?;
                Told::Always(Always::Number(u32::try_from(whole).ok()?))
            }
            Expr::String(_) => Told::String(self.string_sets.number(&self.literal_text(value)?)?),
            _ => return None,
        })
    }

    /// The object type of a union that an object literal with these
    /// properties makes: the one object the union holds, or the one that
    /// has the value the literal gives a field that tells its objects
    /// apart, written out or held by a variable that a check has shown.
    // types #union-types
    pub(super) fn object_made_for(
        &mut self,
        body: &mut Body,
        expected: Type,
        properties: &[Placed<Property>],
    ) -> Option<Object> {
        let objects = self.plain_objects_of(expected);
        if let &[only] = &objects[..] {
            return Some(only);
        }
        self.told_by(expected)?;
        for property in properties {
            let (name, value) = match &property.node {
                Property::Field {
                    name: PropertyName::Name(name),
                    value,
                }
                | Property::Shorthand { name, value } => (*name, *value),
                _ => continue,
            };
            let Some(held) = self.told_among(&objects, name.symbol) else {
                continue;
            };
            let told = match self.literal_told(value) {
                Some(told) => Some(told),
                None => self.string_shown(body, value),
            };
            let mut held = held.into_iter();
            let made = held.find_map(|(member, of)| (Some(of) == told).then_some(member));
            if let Some(Type::Object(object)) = made {
                return Some(object);
            }
        }
        None
    }

    /// The one string that the variable or the field `value` names has
    /// been shown to hold.
    fn string_shown(&mut self, body: &mut Body, value: ExprId) -> Option<Told> {
        self.path(value)?;
        // The literal reads the value again as its field, and reports
        // there what is wrong with it.
        let reported = self.diagnostics.len();
        let ty = self.value(body, value);
        self.diagnostics.truncate(reported);
        match self.resolve(ty) {
            Type::StringSet(set) => self.string_sets.only_string(set).map(Told::String),
            _ => None,
        }
    }

    /// The object of the union of objects `ty` that has the literal
    /// `value` in its field `name`, which tells the objects apart.
    fn member_with_value(&self, ty: Type, name: Symbol, value: ExprId) -> Option<Type> {
        let value = self.literal_told(value)?;
        let mut members = self.told_by_field(ty, name)?.into_iter();
        members.find_map(|(member, told)| (told == value).then_some(member))
    }

    /// The union and the numbers that `id` can be, where it reads the
    /// number that tells the objects of the union apart: one for each
    /// object that the checks have left.
    // types #union-types
    pub(super) fn numbers_told_by(&mut self, body: &Body, id: ExprId) -> Option<(Type, Vec<u32>)> {
        let Expr::Member {
            object,
            name,
            optional: false,
        } = self.tree.expr(id)
        else {
            return None;
        };
        let union = self.exprs.get(object).map(|&ty| self.resolve(ty))?;
        self.told_by_field(union, name.symbol)?;
        let left = match self.narrowed(body, *object, union) {
            Type::Union(left) => self.unions.members(left).to_vec(),
            only => vec![only],
        };
        let number = |&member: &Type| {
            let Type::Object(object) = member else {
                return None;
            };
            match self.objects.field(object, name.symbol)?.always {
                Some(Always::Number(number)) => Some(number),
                _ => None,
            }
        };
        let numbers: Option<Vec<u32>> = left.iter().map(number).collect();
        Some((union, numbers?))
    }

    /// What `id` shows as a condition when it reads the `true` or `false`
    /// that tells the two objects of a union apart: the value it is read
    /// from, and which object that is where it is `true` and where it is
    /// `false`.
    // types #union-types
    pub(super) fn asked_by_boolean_field(&self, id: ExprId) -> Option<Asked> {
        let Expr::Member {
            object,
            name,
            optional: false,
        } = self.tree.expr(id)
        else {
            return None;
        };
        let ty = self.exprs.get(object).map(|&ty| self.resolve(ty))?;
        let members = self.told_by_field(ty, name.symbol)?;
        let holds = |value: bool| {
            let value = Told::Always(Always::Boolean(value));
            let mut members = members.iter();
            members.find_map(|&(member, told)| (told == value).then_some(member))
        };
        Some((
            *object,
            vec![Shows::Is(holds(true)?)],
            vec![Shows::Is(holds(false)?)],
        ))
    }

    /// Adds, to a mismatch between an object and a union of objects, what
    /// tells the objects of the union apart.
    // types #union-types
    pub(super) fn with_objects_that_fit(
        &self,
        diagnostic: Diagnostic,
        expected: Type,
        found: Type,
    ) -> Diagnostic {
        let expected = self.without_null(expected);
        let (Some(told_by), Type::Object(_)) = (self.told_by(expected), found) else {
            return diagnostic;
        };
        let field = self.tree.text(told_by);
        let objects = self.plain_objects_of(expected);
        let members = self.told_among(&objects, told_by).unwrap_or_default();
        let values = members.iter().map(|&(_, told)| match told {
            Told::String(string) => quoted(&self.string_sets.texts()[string as usize]),
            Told::Always(always) => always.to_string(),
        });
        let values: Vec<String> = values.collect();
        diagnostic.with_help(format!(
            "an object of {} has `{field}` set to {}",
            self.described(expected),
            values
                .iter()
                .map(|value| format!("`{value}`"))
                .collect::<Vec<_>>()
                .join(" or ")
        ))
    }

    /// Reports `object.name = ...` where the field tells the objects of a
    /// union apart.
    // types #union-types
    pub(super) fn telling_field_assigned(&mut self, object: ExprId, union: Type, name: Name) {
        let text = self.tree.text(name.symbol);
        let described = self.described(union);
        let object = self.path_text(object).unwrap_or_else(|| "value".to_owned());
        let diagnostic = Diagnostic::new(
            ErrorName::ReadonlyField,
            format!(
                "the field `{text}` tells the objects of {described} apart and cannot be given a \
                 new value"
            ),
            name.span,
            "changed here".to_owned(),
        )
        .with_help(format!(
            "give `{object}` a whole new object, as in `{object} = {{ {text}: ..., ... }}`"
        ));
        self.diagnostics.push(diagnostic);
    }

    /// The field `name` of `object`, one of the objects of `union` with
    /// nothing to show which: one that each of them has with one type.
    /// With an error when there is none, or when it is assigned and one of
    /// the objects does not let it be.
    // types #union-types
    pub(super) fn field_of_every_object(
        &mut self,
        object: ExprId,
        union: Type,
        name: Name,
        used: Used,
    ) -> Option<Field> {
        let held = self.fields_named(union, name.symbol);
        if let Some(shared) = shared_field(&held) {
            if used == Used::Assigned && (shared.readonly || shared.always.is_some()) {
                self.shared_field_assigned(union, name, shared);
            }
            return Some(shared);
        }
        let text = self.tree.text(name.symbol);
        let described = self.described(union);
        let value = self.path_text(object).unwrap_or_else(|| "value".to_owned());
        let help = match self.told_by(union) {
            Some(field) if !self.holds_class(union) => {
                let field = self.tree.text(field);
                Some(format!(
                    "check `{value}.{field}` first, with `switch ({value}.{field})` or `if \
                     ({value}.{field} === ...)`"
                ))
            }
            None if !self.holds_class(union) => return None,
            // objects #classes
            _ => match self.class_with_field(union, &held) {
                Some(class) => Some(format!(
                    "check `{value} instanceof {class}` first, as in `if ({value} instanceof \
                     {class})`"
                )),
                None if held.iter().any(Option::is_some) => {
                    let class = self.first_class(union);
                    class.map(|class| {
                        format!(
                            "show that `{value}` is no `{class}` first, as in `if (!({value} \
                             instanceof {class}))`"
                        )
                    })
                }
                None => None,
            },
        };
        let types: Vec<Type> = held.iter().flatten().map(|field| field.ty).collect();
        let other = types.iter().find(|&&ty| ty != types[0]);
        let label = match other {
            Some(&other) if types.len() == held.len() => format!(
                "`{text}` is {} in one of them and {} in another",
                self.described(types[0]),
                self.described(other)
            ),
            _ => match &self.fields_of_every_object(union)[..] {
                [only] => format!("only {only} is a field of every one of them"),
                [first @ .., last] => format!(
                    "the fields of every one of them are {} and {last}",
                    first.join(", ")
                ),
                [] => "no field is a field of every one of them".to_owned(),
            },
        };
        let mut diagnostic = Diagnostic::new(
            ErrorName::UnknownMember,
            format!(
                "`{text}` is {} {described} before a check shows which object it is",
                used.of()
            ),
            name.span,
            label,
        )
        .with_secondary(self.tree.expr_span(object), format!("this is {described}"));
        if let Some(help) = help {
            diagnostic = diagnostic.with_help(help);
        }
        self.diagnostics.push(diagnostic);
        None
    }

    /// Whether one of the objects of `union` is the object of a class.
    fn holds_class(&self, union: Type) -> bool {
        let objects = self.objects_of(union);
        objects
            .iter()
            .any(|&object| self.classes.of(object).is_some())
    }

    /// The name of the first class that `union` holds an object of.
    fn first_class(&self, union: Type) -> Option<&str> {
        let objects = self.objects_of(union);
        let mut names = objects
            .iter()
            .filter_map(|&object| self.classes.name(object));
        names.next().map(|name| self.tree.text(name))
    }

    /// The name of the first class of `union` that has the field `held`
    /// lists for each of its types.
    fn class_with_field(&self, union: Type, held: &[Option<Field>]) -> Option<&str> {
        let Type::Union(union) = self.resolve(union) else {
            return None;
        };
        let members = self.unions.members(union).iter().zip(held);
        members
            .filter(|(_, field)| field.is_some())
            .find_map(|(&member, _)| match member {
                Type::Object(object) => self.classes.name(object),
                _ => None,
            })
            .map(|name| self.tree.text(name))
    }

    /// Reports `object.name` where `object` is a union that holds other
    /// types beside objects, and no check has shown that it is an object.
    // types #union-types
    pub(super) fn field_before_object_shown(
        &mut self,
        object: ExprId,
        union: Type,
        name: Name,
        used: Used,
    ) {
        let text = self.tree.text(name.symbol);
        let described = self.described(union);
        let diagnostic = Diagnostic::new(
            ErrorName::UnknownMember,
            format!(
                "`{text}` is {} {described} before a check shows that it is an object",
                used.of()
            ),
            name.span,
            "only an object has fields".to_owned(),
        )
        .with_secondary(self.tree.expr_span(object), format!("this is {described}"));
        let wanted = self.objects_of(union).first().copied();
        let wanted = wanted.map_or(union, Type::Object);
        let diagnostic = self.with_typeof_help(diagnostic, object, union, wanted);
        self.diagnostics.push(diagnostic);
    }

    /// Reports `object.name = ...` before a check, where the field is
    /// `readonly` or always holds one value in one of the objects.
    fn shared_field_assigned(&mut self, union: Type, name: Name, shared: Field) {
        let text = self.tree.text(name.symbol);
        let described = self.described(union);
        let why = if shared.readonly {
            "is `readonly`"
        } else {
            "always holds one value"
        };
        self.diagnostics.push(Diagnostic::new(
            ErrorName::ReadonlyField,
            format!(
                "the field `{text}` {why} in an object of {described} and cannot be given a new \
                 value"
            ),
            name.span,
            "changed here".to_owned(),
        ));
    }

    /// The field `name` in each object of `union`, where it has one.
    fn fields_named(&self, union: Type, name: Symbol) -> Vec<Option<Field>> {
        let Type::Union(union) = self.resolve(union) else {
            return Vec::new();
        };
        let members = self.unions.members(union).iter();
        members
            .map(|&member| match member {
                Type::Object(object) => self.objects.field(object, name),
                _ => None,
            })
            .collect()
    }

    /// The names of the fields that are read from `union` before a check,
    /// as a message shows them.
    fn fields_of_every_object(&self, union: Type) -> Vec<String> {
        let Type::Union(members) = self.resolve(union) else {
            return Vec::new();
        };
        let Some(&Type::Object(first)) = self.unions.members(members).first() else {
            return Vec::new();
        };
        let fields = self.objects.fields(first).iter();
        fields
            .map(|field| field.name)
            .filter(|&name| {
                self.is_told_by(union, name)
                    || shared_field(&self.fields_named(union, name)).is_some()
            })
            .map(|name| format!("`{}`", self.tree.text(name)))
            .collect()
    }

    /// The type of `typeof operand`: the set of the strings it can give.
    // types #union-types
    pub(super) fn type_of(&mut self, body: &mut Body, operand: ExprId) -> Type {
        let ty = self.value_before_check(body, operand);
        let may_be_null = matches!(self.resolve(ty), Type::Optional(_) | Type::Null);
        let mut names: Vec<&str> = match self.without_null(ty) {
            Type::Error => return Type::Error,
            Type::Null => Vec::new(),
            Type::Union(union) => {
                let members = self.unions.members(union).iter();
                let mut names: Vec<&str> = members.map(|&member| name_of(member)).collect();
                names.dedup();
                names
            }
            Type::Object(_) => vec!["object"],
            // types #enums
            Type::Enum(of) => vec![name_of(self.enums.used_as(of))],
            ty => match Kind::of(ty) {
                Some(kind) => vec![kind.name()],
                None => return Type::Error,
            },
        };
        // types #optional
        if may_be_null && !names.contains(&"object") {
            names.push("object");
        }
        Type::StringSet(self.string_sets.set_of(&names))
    }

    /// What `asking === string` shows about a value, where `asking` is
    /// `typeof value` or the field of `value` that tells the objects of
    /// its union apart: the value, what is shown when the two are equal,
    /// and what is shown when they are not.
    // types #union-types
    pub(super) fn asked_which_type(&self, asking: ExprId, string: ExprId) -> Option<Asked> {
        let type_of = |value: &ExprId| self.exprs.get(value).map(|&ty| self.resolve(ty));
        match self.tree.expr(asking) {
            Expr::Unary {
                op: UnaryOp::Typeof,
                operand,
            } => {
                let ty = type_of(operand)?;
                let name = self.literal_text(string)?;
                let (equal, differ) = self.shown_by_name(ty, &name)?;
                Some((*operand, equal, differ))
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } => {
                let member = self.member_with_value(type_of(object)?, name.symbol, string)?;
                Some((*object, vec![Shows::Is(member)], vec![Shows::IsNot(member)]))
            }
            // Where `object?.name` is equal to a value, there is an object.
            Expr::Member {
                object,
                name,
                optional: true,
            } => {
                let ty = self.without_null(type_of(object)?);
                let member = self.member_with_value(ty, name.symbol, string)?;
                Some((*object, vec![Shows::NotNull, Shows::Is(member)], Vec::new()))
            }
            _ => None,
        }
    }

    /// What is shown about a value of type `ty` when `typeof` says `name`
    /// for it, and when it says another name.
    // types #union-types, types #optional
    fn shown_by_name(&self, ty: Type, name: &str) -> Option<(Vec<Shows>, Vec<Shows>)> {
        let may_be_null = matches!(ty, Type::Optional(_));
        let inside = self.without_null(ty);
        // `null` is an "object" as well.
        let null_too = may_be_null && name == "object";
        let (mut equal, mut differ) = match inside {
            Type::Union(union) => {
                let members = self.unions.members(union).iter().copied();
                let (named, others): (Vec<Type>, Vec<Type>) =
                    members.partition(|&member| name_of(member) == name);
                let not = |members: &[Type]| -> Vec<Shows> {
                    members.iter().map(|&member| Shows::IsNot(member)).collect()
                };
                match named[..] {
                    [] if null_too => (vec![Shows::Null], Vec::new()),
                    [] => return None,
                    [only] => (vec![Shows::Is(only)], vec![Shows::IsNot(only)]),
                    _ => (not(&others), not(&named)),
                }
            }
            Type::Object(_) => return None,
            _ if null_too => (vec![Shows::Null], Vec::new()),
            _ if may_be_null && name_of(inside) == name => (Vec::new(), Vec::new()),
            _ => return None,
        };
        if null_too {
            differ.push(Shows::NotNull);
        } else if may_be_null {
            equal.insert(0, Shows::NotNull);
        }
        Some((equal, differ))
    }

    /// The union of what `left` says is left of each type of `union`, or
    /// the one type when one is left. The whole union when none is: no
    /// value reaches such a place.
    pub(super) fn union_narrowed(
        &mut self,
        union: Union,
        left: impl Fn(Type) -> Option<Type>,
    ) -> Type {
        let members = &self.unions.unions[union.index()];
        let kept: Vec<(Type, Type)> = members
            .written
            .iter()
            .filter_map(|&member| Some((member, left(member)?)))
            .collect();
        let is_whole =
            kept.len() == members.written.len() && kept.iter().all(|(member, left)| member == left);
        match kept[..] {
            [] => Type::Union(union),
            [(_, only)] => only,
            _ if is_whole => Type::Union(union),
            _ => {
                let kept: Vec<Type> = kept.iter().map(|&(_, left)| left).collect();
                let told_by = members.told_by.filter(|_| objects_among(&kept).len() > 1);
                Type::Union(self.unions.intern(kept, told_by))
            }
        }
    }

    /// What `value === other` shows about the path `value`, a union,
    /// when `other` has one of its types: that it holds that type when
    /// they are equal and, where the type has one value only, that it
    /// does not when they differ.
    // types #union-types
    pub(super) fn shown_by_equal_in_union(
        &self,
        value: ExprId,
        other: ExprId,
    ) -> Option<(Path, Shows, Option<Shows>)> {
        let ty = |id: ExprId| self.exprs.get(&id).map(|&ty| self.resolve(ty));
        let Type::Union(union) = self.without_null(ty(value)?) else {
            return None;
        };
        let member = self.unions.member_for(union, ty(other)?)?;
        let has_one_value = match member {
            Type::StringSet(set) => self.string_sets.only_string(set).is_some(),
            _ => false,
        };
        let differ = has_one_value.then_some(Shows::IsNot(member));
        Some((self.checked_path(value)?, Shows::Is(member), differ))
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
        let Some(name) = wanted.or(first).map(name_of) else {
            return diagnostic;
        };
        let value = self.path_text(id).unwrap_or_else(|| "value".to_owned());
        diagnostic.with_help(format!(
            "`typeof` tells which type it holds, as in `if (typeof {value} === \"{name}\")`"
        ))
    }
}

/// What `typeof` says about a value of a type that a union holds.
fn name_of(member: Type) -> &'static str {
    Kind::of(member).map_or("object", Kind::name)
}

/// The objects among the types of a union.
fn objects_among(members: &[Type]) -> Vec<Object> {
    let objects = members.iter().filter_map(|&member| match member {
        Type::Object(object) => Some(object),
        _ => None,
    });
    objects.collect()
}

/// The field that every object has with one type, given the field of that
/// name in each object. It is `readonly`, or always holds one value, when
/// it does in any of them.
// types #union-types
fn shared_field(held: &[Option<Field>]) -> Option<Field> {
    let first = (*held.first()?)?;
    let (mut readonly, mut always) = (false, None);
    for field in held {
        let field = (*field)?;
        if field.ty != first.ty {
            return None;
        }
        readonly |= field.readonly;
        always = always.or(field.always);
    }
    Some(Field {
        readonly,
        always,
        ..first
    })
}
