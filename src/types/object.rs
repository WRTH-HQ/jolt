//! Object types: the fields each has, and the rules for writing one, making
//! an object and reaching its fields.

use std::collections::HashMap;
use std::fmt;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::literal;
use crate::names::VariableId;
use crate::source::Span;
use crate::syntax::{
    self, Argument, BinaryOp, Expr, ExprId, FunctionId, ItemKind, Name, Placed, PostfixOp,
    Property, PropertyName, Stmt, StmtId, Symbol, TypeId, TypeMember, UnaryOp,
};

use super::checker::{Body, Checker};
use super::conversion;
use super::ty::{Object, Type, ViewKind};

/// One field of an object type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Field {
    pub name: Symbol,
    pub ty: Type,
    pub readonly: bool,
    /// For a field written with the type `true`, `false` or one whole
    /// number: the value it always holds.
    // objects #objects
    pub always: Option<Always>,
}

/// What the code does with a field it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Used {
    Read,
    Assigned,
    /// Given its first value, by the constructor of its class.
    // objects #classes
    Made,
}

impl Used {
    /// The words a message puts between a field and the value it is a
    /// field of.
    pub(super) fn of(self) -> &'static str {
        match self {
            Self::Read => "read from",
            Self::Assigned | Self::Made => "assigned in",
        }
    }
}

/// The one value that a field always holds.
// objects #objects
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Always {
    Boolean(bool),
    Number(u32),
}

impl Always {
    /// The type of a field that always holds the value.
    pub(super) fn ty(self) -> Type {
        match self {
            Self::Boolean(_) => Type::Boolean,
            Self::Number(_) => Type::Number,
        }
    }
}

impl fmt::Display for Always {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Boolean(value) => value.fmt(f),
            Self::Number(value) => value.fmt(f),
        }
    }
}

/// Every object type of a program. Two that list the same fields are one
/// type, in whatever order they list them.
// objects #objects
#[derive(Debug, Default)]
pub struct Objects {
    shapes: Vec<Shape>,
    /// Each type by its fields, sorted by name.
    by_fields: HashMap<Vec<Field>, Object>,
}

#[derive(Debug)]
struct Shape {
    /// In the order of the place that outranks every other place the type
    /// is written at.
    fields: Vec<Field>,
    listed: Listed,
    /// The name of the first declaration that gave the type one.
    name: Option<Symbol>,
}

/// Where fields are listed, by where in the file the list starts. A type
/// outranks an object, and of two of a kind the first in the file does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Listed {
    Type(u32),
    Object(u32),
}

impl Objects {
    fn intern(&mut self, fields: Vec<Field>, listed: Listed) -> Object {
        let mut sorted = fields.clone();
        sorted.sort_by_key(|field| field.name);
        if let Some(&object) = self.by_fields.get(&sorted) {
            let shape = &mut self.shapes[object.index()];
            if listed < shape.listed {
                shape.fields = fields;
                shape.listed = listed;
            }
            return object;
        }
        let object = Object::new(self.shapes.len());
        self.shapes.push(Shape {
            fields,
            listed,
            name: None,
        });
        self.by_fields.insert(sorted, object);
        object
    }

    /// The type with these `fields`, as a type written at `at` in the
    /// file lists them.
    pub(super) fn listed(&mut self, fields: Vec<Field>, at: u32) -> Object {
        self.intern(fields, Listed::Type(at))
    }

    /// A type of its own with these `fields`, which a class named `name`
    /// declares: no other type is the same, whatever fields it lists.
    // objects #classes
    pub(super) fn declare(&mut self, fields: Vec<Field>, name: Symbol) -> Object {
        let object = Object::new(self.shapes.len());
        self.shapes.push(Shape {
            fields,
            listed: Listed::Type(0),
            name: Some(name),
        });
        object
    }

    pub(super) fn fields(&self, object: Object) -> &[Field] {
        &self.shapes[object.index()].fields
    }

    pub(super) fn field(&self, object: Object, name: Symbol) -> Option<Field> {
        let mut fields = self.fields(object).iter();
        fields.find(|field| field.name == name).copied()
    }
}

/// What takes a value for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Taker {
    /// A variable being declared with `let` outside every function.
    Declaration,
    /// A `const` being declared.
    Constant(VariableId),
    /// A parameter, for the calls that leave it out.
    Default,
    /// A variable or a field that is assigned, or a field of an object
    /// being made.
    Place,
    Return,
}

impl Checker<'_> {
    /// The type a `type` or an `interface` declaration gives its name.
    /// `used` is where the name is written.
    pub(super) fn declared_type(&mut self, stmt: StmtId, used: Span) -> Type {
        match self.declared.get(&stmt) {
            Some(Some(ty)) => return *ty,
            Some(None) => return self.part_of_itself(stmt, used),
            None => {}
        }
        self.declared.insert(stmt, None);
        let ty = self.read_declared_type(stmt);
        self.declared.insert(stmt, Some(ty));
        ty
    }

    fn read_declared_type(&mut self, stmt: StmtId) -> Type {
        let Stmt::Item(item) = self.tree.stmt(stmt) else {
            return Type::Error;
        };
        // types #enums
        if let ItemKind::Enum {
            name,
            stored_as,
            members,
        } = &item.kind
        {
            return self.enum_type(*name, *stored_as, members);
        }
        // objects #classes
        if let ItemKind::Class(class) = &item.kind {
            return self.class_type(stmt, class);
        }
        let (name, type_params) = match &item.kind {
            ItemKind::TypeAlias {
                name, type_params, ..
            }
            | ItemKind::Interface {
                name, type_params, ..
            } => (name, type_params),
            // The declaration behind the name has the error.
            _ => return Type::Error,
        };
        // objects #generics
        // The code of a type with type parameters is read here with
        // nothing known of what they stand for, and again for each set
        // of types it is used with.
        if !type_params.is_empty() {
            return self.generic_type_read(stmt);
        }
        let ty = match &item.kind {
            // objects #interfaces-with-methods
            ItemKind::Interface {
                name,
                extends,
                members,
                ..
            } => {
                let ty = self.interface_type(*name, extends, members);
                if self.is_interface(ty) {
                    return ty;
                }
                ty
            }
            ItemKind::TypeAlias { ty, .. } => self.written_type(*ty),
            _ => Type::Error,
        };
        self.name_object(ty, name.symbol);
        self.name_string_set(ty, name.symbol);
        self.name_union(ty, name.symbol);
        ty
    }

    /// Gives an object type the name of its declaration, for messages. The
    /// first name a type gets stays.
    fn name_object(&mut self, ty: Type, name: Symbol) {
        if let Type::Object(object) = ty {
            let shape = &mut self.objects.shapes[object.index()];
            shape.name.get_or_insert(name);
        }
    }

    // objects #objects
    pub(super) fn part_of_itself(&mut self, stmt: StmtId, used: Span) -> Type {
        let name = match self.tree.stmt(stmt) {
            Stmt::Item(item) => match &item.kind {
                ItemKind::TypeAlias { name, .. } | ItemKind::Interface { name, .. } => Some(*name),
                ItemKind::Class(class) => Some(class.name),
                ItemKind::Enum { .. } => return self.enum_stored_as_itself(used),
                _ => None,
            },
            _ => None,
        };
        let Some(name) = name else {
            return Type::Error;
        };
        let text = self.tree.text(name.symbol);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::RecursiveType,
                format!("`{text}` is a part of itself"),
                used,
                format!("a `{text}` would hold another `{text}` without end"),
            )
            .with_secondary(name.span, format!("`{text}` is declared here"))
            .with_help(format!(
                "a field that refers back to its own type goes in a `Box`, as in `Box<{text}>?`"
            )),
        );
        Type::Error
    }

    /// The type written as `{ name: T; ... }`, or by the members of an
    /// `interface` that has no methods.
    // objects #objects
    pub(super) fn object_type(&mut self, members: &[Placed<TypeMember>]) -> Type {
        match self.fields_written(members, None) {
            Some((fields, start)) => Type::Object(self.objects.intern(fields, Listed::Type(start))),
            None => Type::Error,
        }
    }

    /// The fields that `members` write, and where the first is written.
    /// The methods among them are added to `methods`, where an interface
    /// collects them. `None` when a member is written in a way that is
    /// not built.
    pub(super) fn fields_written(
        &mut self,
        members: &[Placed<TypeMember>],
        mut methods: Option<&mut Vec<(Name, FunctionId)>>,
    ) -> Option<(Vec<Field>, u32)> {
        let mut fields: Vec<Field> = Vec::new();
        let mut written: Vec<Span> = Vec::new();
        let mut known = true;
        for member in members {
            let (readonly, name, ty) = match &member.node {
                TypeMember::Field {
                    readonly,
                    name: PropertyName::Name(name),
                    ty,
                } => (*readonly, *name, *ty),
                TypeMember::Field { .. } => {
                    self.unbuilt(member.place.0, "fields whose name is not a plain word");
                    known = false;
                    continue;
                }
                // objects #interfaces-with-methods
                TypeMember::Method {
                    name: PropertyName::Name(name),
                    function,
                } if methods.is_some() => {
                    let methods = methods.as_mut().expect("the arm is for an interface");
                    methods.push((*name, *function));
                    continue;
                }
                TypeMember::Method { .. } => {
                    self.unbuilt(member.place.0, "methods in an object type");
                    known = false;
                    continue;
                }
            };
            let always = match self.tree.ty(ty) {
                syntax::Type::Bool(value) => Some(Ok(Always::Boolean(*value))),
                syntax::Type::Number(number) => Some(self.number_always_held(ty, *number)),
                _ => None,
            };
            let (ty, always) = match always {
                Some(Ok(always)) => (always.ty(), Some(always)),
                Some(Err(error)) => (error, None),
                None => match self.written_type(ty) {
                    Type::Void => (self.no_value_type(self.tree.type_span(ty)), None),
                    ty => (ty, None),
                },
            };
            let first = fields.iter().position(|field| field.name == name.symbol);
            if let Some(first) = first {
                self.duplicate_field(name, written[first]);
                continue;
            }
            fields.push(Field {
                name: name.symbol,
                ty,
                readonly,
                always,
            });
            written.push(name.span);
        }
        let start = written.first().map_or(0, |name| name.start);
        known.then_some((fields, start))
    }

    fn duplicate_field(&mut self, name: Name, first: Span) {
        let text = self.tree.text(name.symbol);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::DuplicateField,
                format!("the field `{text}` is written twice"),
                name.span,
                "written again here".to_owned(),
            )
            .with_secondary(first, format!("`{text}` is first written here")),
        );
    }

    /// The type of `{ name: value, ... }`. `expected` is the object type
    /// the place around it asks for, when it asks for one: each value is
    /// then checked against the field it fills.
    // objects #objects
    pub(super) fn object_literal(
        &mut self,
        body: &mut Body,
        id: ExprId,
        properties: &[Placed<Property>],
        expected: Option<Object>,
    ) -> Type {
        let mut given: Vec<(Name, Type)> = Vec::new();
        let mut known = true;
        for property in properties {
            let (name, value) = match &property.node {
                Property::Field {
                    name: PropertyName::Name(name),
                    value,
                } => (*name, *value),
                Property::Field { value, .. } => {
                    self.value(body, *value);
                    self.unbuilt(property.place.0, "fields whose name is not a plain word");
                    known = false;
                    continue;
                }
                Property::Shorthand { name, value } => (*name, *value),
                Property::Spread(value) => {
                    self.value(body, *value);
                    self.unbuilt(property.place.0, "spreading into an object");
                    known = false;
                    continue;
                }
                Property::Method { .. } => {
                    self.unbuilt(property.place.0, "methods in an object");
                    known = false;
                    continue;
                }
            };
            let ty = self.field_value(body, name, value, expected);
            self.takes(value, ty, Taker::Place);
            let first = given.iter().find(|(first, _)| first.symbol == name.symbol);
            if let Some(&(first, _)) = first {
                self.duplicate_field(name, first.span);
                continue;
            }
            given.push((name, ty));
        }
        let Some(expected) = expected else {
            if !known {
                return Type::Error;
            }
            let fields = given.iter().map(|&(name, ty)| Field {
                name: name.symbol,
                ty,
                readonly: false,
                always: None,
            });
            let start = given.first().map_or(0, |(name, _)| name.span.start);
            let listed = Listed::Object(start);
            return Type::Object(self.objects.intern(fields.collect(), listed));
        };
        if known {
            self.check_every_field_given(id, expected, &given);
        }
        Type::Object(expected)
    }

    /// The type of the value a new object gives its field `name`.
    fn field_value(
        &mut self,
        body: &mut Body,
        name: Name,
        value: ExprId,
        expected: Option<Object>,
    ) -> Type {
        let Some(expected) = expected else {
            let ty = self.value(body, value);
            // A field has one type from the start, so a literal that no
            // field type decides is a `number`.
            if let Type::Undecided(_) = self.resolve(ty) {
                self.fit(value, ty, Type::Number);
                return Type::Number;
            }
            // concurrency #tasks-cannot-outlive-their-owner
            if let Type::Promise(_) = self.without_null(ty) {
                let span = self.tree.expr_span(value);
                return self.unbuilt(span, "a promise kept in a field");
            }
            return self.resolve(ty);
        };
        let text = self.tree.text(name.symbol);
        let object = self.described(Type::Object(expected));
        let Some(field) = self.objects.field(expected, name.symbol) else {
            self.value(body, value);
            self.no_such_field(expected, name);
            return Type::Error;
        };
        let fits = self.expect(body, value, field.ty, |described| {
            (name.span, format!("`{text}` is {described} in {object}"))
        });
        if !fits {
            return Type::Error;
        }
        match field.always {
            Some(always) if !self.is_written_as(value, always) => {
                self.not_the_value_it_always_holds(name, value, always, &object)
            }
            _ => field.ty,
        }
    }

    /// The number that a field with the type `number`, a number literal,
    /// always holds. With an error for one that cannot tell the objects of
    /// a union apart.
    // objects #objects
    fn number_always_held(&mut self, ty: TypeId, number: Symbol) -> Result<Always, Type> {
        let text = self.tree.text(number);
        let held = literal::whole(text).and_then(|whole| u32::try_from(whole).ok());
        if let Some(held) = held {
            return Ok(Always::Number(held));
        }
        self.diagnostics.push(Diagnostic::new(
            ErrorName::LiteralOutOfRange,
            format!("a field cannot always hold `{text}`"),
            self.tree.type_span(ty),
            format!("a whole number from 0 to {} can be written here", u32::MAX),
        ));
        Err(Type::Error)
    }

    /// Whether `value` is the literal that a field always holds.
    fn is_written_as(&self, value: ExprId, always: Always) -> bool {
        match (always, self.tree.expr(value)) {
            (Always::Boolean(always), Expr::Bool(given)) => always == *given,
            (Always::Number(always), Expr::Number(given)) => {
                literal::number(self.tree.text(*given)) == f64::from(always)
            }
            _ => false,
        }
    }

    /// Reports a value for the field `name` of a new object that is not
    /// the value the field always holds.
    // objects #objects
    fn not_the_value_it_always_holds(
        &mut self,
        name: Name,
        value: ExprId,
        always: Always,
        object: &str,
    ) -> Type {
        let text = self.tree.text(name.symbol);
        let found = match self.tree.expr(value) {
            Expr::Bool(given) => format!("`{given}`"),
            Expr::Number(given) => format!("`{}`", self.tree.text(*given)),
            _ => self.described(always.ty()),
        };
        let diagnostic = Diagnostic::new(
            ErrorName::TypeMismatch,
            format!("expected `{always}`, found {found}"),
            self.tree.expr_span(value),
            format!("this is {found}"),
        )
        .with_secondary(
            name.span,
            format!("`{text}` is always `{always}` in {object}"),
        )
        .with_help(format!("write `{always}` here"));
        self.diagnostics.push(diagnostic);
        Type::Error
    }

    /// Reports `object.name = ...` where the field always holds one value.
    // objects #objects
    fn always_field_assigned(&mut self, name: Name, always: Always) {
        let text = self.tree.text(name.symbol);
        self.diagnostics.push(Diagnostic::new(
            ErrorName::ReadonlyField,
            format!("the field `{text}` is always `{always}` and cannot be given a new value"),
            name.span,
            "changed here".to_owned(),
        ));
    }

    // objects #objects
    fn check_every_field_given(&mut self, id: ExprId, expected: Object, given: &[(Name, Type)]) {
        let missing: Vec<String> = self
            .objects
            .fields(expected)
            .iter()
            // types #optional
            .filter(|field| !matches!(field.ty, Type::Optional(_)))
            .filter(|field| !given.iter().any(|(name, _)| name.symbol == field.name))
            .map(|field| format!("`{}`", self.tree.text(field.name)))
            .collect();
        let (list, them) = match &missing[..] {
            [] => return,
            [one] => (one.clone(), "it"),
            [first @ .., last] => (format!("{} and {last}", first.join(", ")), "them"),
        };
        let object = self.described(Type::Object(expected));
        self.diagnostics.push(Diagnostic::new(
            ErrorName::MissingField,
            format!("{object} has {list}, and this object does not give {them}"),
            self.tree.expr_span(id),
            format!("{list} missing"),
        ));
    }

    /// The type of `id`, which is `object.name`.
    // objects #objects
    pub(super) fn member(
        &mut self,
        body: &mut Body,
        id: ExprId,
        object: ExprId,
        name: Name,
    ) -> Type {
        // objects #classes
        if let Some(ty) = self.static_member(body, id, object, name) {
            return ty;
        }
        // types #numbers
        if let Some((library @ ("Math" | "Number"), name)) =
            self.names.library_member(self.tree, id)
        {
            return self.library_number(library, name);
        }
        // types #numbers
        if let Some((library, name)) = self.names.library_member(self.tree, id)
            && conversion::number_type_named(library).is_some()
        {
            return self.type_as_value(name.span, library);
        }
        let ty = self.object_of_field(body, object, name);
        // types #arrays-map-and-set
        if self.elements_of(ty).is_some() {
            // concurrency #tasks-cannot-outlive-their-owner
            if self.tree.text(name.symbol) == "length" {
                self.promise_arrays_used.insert(object);
            }
            return self.array_member(ty, name);
        }
        // types #strings
        if self.used_as_string(object, ty) {
            return self.string_member(name);
        }
        // types #optional
        if let Some(&reached) = self.chains.get(&object)
            && !matches!(self.resolve(reached), Type::Optional(_))
        {
            return self.optional_member_of(id, object, reached, name);
        }
        // types #union-types
        if self.is_told_by(ty, name.symbol) {
            // The field holds the value of one of the objects the checks
            // have left.
            let told = match self.narrowed(body, object, ty) {
                Type::Object(only) => self.objects.field(only, name.symbol).map(|field| field.ty),
                left => self.type_told_by(left, name.symbol),
            };
            if let Some(told) = told {
                return told;
            }
        }
        // objects #classes
        if let Some(read) = self.getter_read(body, id, ty, name) {
            return read;
        }
        if let Type::Object(of) = self.resolve(ty) {
            self.private_field_used(body, of, name);
        }
        match self.field(object, ty, name) {
            Some(field) => self.narrowed(body, id, field.ty),
            None => Type::Error,
        }
    }

    /// The type of `object` in `object.name`. One of the objects of a
    /// union is read as the union when the field is the one that tells
    /// them apart, whichever it has been shown to be.
    // types #union-types
    pub(super) fn object_of_field(&mut self, body: &mut Body, object: ExprId, name: Name) -> Type {
        let before = self.value_before_check(body, object);
        if self.is_told_by(before, name.symbol) {
            return before;
        }
        let ty = self.narrowed(body, object, before);
        self.exprs.insert(object, ty);
        ty
    }

    /// The field `name` of `object`, a value of type `ty`, with an error
    /// when there is none.
    pub(super) fn field(&mut self, object: ExprId, ty: Type, name: Name) -> Option<Field> {
        self.field_used(object, ty, name, Used::Read)
    }

    /// The field `name` of `object`, a value of type `ty`, that the code
    /// reads or assigns. With an error when there is none, or when it
    /// cannot be assigned.
    pub(super) fn field_used(
        &mut self,
        object: ExprId,
        ty: Type,
        name: Name,
        used: Used,
    ) -> Option<Field> {
        let object = match self.resolve(ty) {
            Type::Object(object) => object,
            Type::Error => return None,
            ty @ Type::Optional(_) => {
                self.may_be_null(object, ty, name);
                return None;
            }
            ty @ Type::Union(_) if self.is_union_of_objects(ty) => {
                return self.field_of_every_object(object, ty, name, used);
            }
            ty @ Type::Union(_) if self.holds_object(ty) => {
                self.field_before_object_shown(object, ty, name, used);
                return None;
            }
            // concurrency #two-ways-for-tasks-to-exchange-data
            ty @ (Type::Shared(_) | Type::Weak(_) | Type::Channel(_)) => {
                let described = self.described(ty);
                let help = match ty {
                    Type::Shared(_) => {
                        "`read` reaches the object, as in `shared.read((value) => value.count)`"
                    }
                    Type::Weak(_) => {
                        "`deref` gives the `Shared`, or `null` once the object is gone"
                    }
                    _ => "a channel has `send`, `receive` and `close`",
                };
                let text = self.tree.text(name.symbol);
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::UnknownMember,
                        format!("{described} has no field `{text}`"),
                        name.span,
                        "a handle has no fields of its own".to_owned(),
                    )
                    .with_help(help.to_owned()),
                );
                return None;
            }
            _ => {
                self.unbuilt(name.span, "fields and methods");
                return None;
            }
        };
        let field = self.objects.field(object, name.symbol);
        match field {
            None => self.no_such_field(object, name),
            Some(field) if used != Used::Read => {
                if field.readonly && used == Used::Assigned {
                    self.readonly_field(name);
                }
                if let Some(always) = field.always {
                    self.always_field_assigned(name, always);
                }
            }
            Some(_) => {}
        }
        field
    }

    fn no_such_field(&mut self, object: Object, name: Name) {
        let text = self.tree.text(name.symbol);
        let described = self.described(Type::Object(object));
        let mut diagnostic = Diagnostic::new(
            ErrorName::UnknownMember,
            format!("{described} has no field `{text}`"),
            name.span,
            format!("not a field of {described}"),
        );
        let fields: Vec<String> = self
            .objects
            .fields(object)
            .iter()
            .map(|field| format!("`{}`", self.tree.text(field.name)))
            .collect();
        if !fields.is_empty() {
            diagnostic = diagnostic.with_help(format!("its fields are {}", fields.join(", ")));
        }
        self.diagnostics.push(diagnostic);
    }

    // objects #objects
    fn readonly_field(&mut self, name: Name) {
        let text = self.tree.text(name.symbol);
        self.diagnostics.push(Diagnostic::new(
            ErrorName::ReadonlyField,
            format!("the field `{text}` is `readonly` and cannot be given a new value"),
            name.span,
            "changed here".to_owned(),
        ));
    }

    /// Whether `found` is an object type with every field of the object
    /// type `expected`, and with others besides.
    // objects #passing-an-object-with-extra-fields
    pub(super) fn has_extra_fields(&self, found: Type, expected: Type) -> bool {
        let both = (self.resolve(found), self.resolve(expected));
        let (Type::Object(found), Type::Object(expected)) = both else {
            return false;
        };
        // objects #classes
        // Nothing but an object of a class is one, whatever fields it has.
        // objects #interfaces-with-methods
        // And an object of a class is passed whole for an interface.
        if self.is_made_by_class(expected) {
            return false;
        }
        // A field that always holds one value can be read as any value of
        // its type and never written as one.
        let has = |field: &Field| {
            let held = self.objects.field(found, field.name);
            held.is_some_and(|held| {
                let same_value = held.always == field.always;
                held.ty == field.ty
                    && (field.readonly || !held.readonly)
                    && (same_value || (field.always.is_none() && field.readonly))
            })
        };
        found != expected && self.objects.fields(expected).iter().all(has)
    }

    /// The type that an object written at `id` is checked against where it
    /// is compared with a value of the type `compared`: the type of that
    /// value, when the object written has the fields of an object the value
    /// can be, and no others. A field that may be `null` may be left out.
    // objects #equality
    pub(super) fn object_compared_with(&self, compared: Type, id: ExprId) -> Option<Type> {
        let Expr::Object(properties) = self.tree.expr(id) else {
            return None;
        };
        let compared = self.without_null(compared);
        let objects = match self.resolve(compared) {
            Type::Object(object) => vec![Type::Object(object)],
            Type::Union(union) => self.unions.members(union).to_vec(),
            _ => return None,
        };
        let has_fields_written = |ty: Type| {
            let Type::Object(object) = self.resolve(ty) else {
                return false;
            };
            let is_field = |property: &Placed<Property>| match &property.node {
                Property::Field {
                    name: PropertyName::Name(name),
                    ..
                }
                | Property::Shorthand { name, .. } => {
                    self.objects.field(object, name.symbol).is_some()
                }
                _ => false,
            };
            let is_written = |field: &Field| {
                properties.iter().any(|property| match &property.node {
                    Property::Field {
                        name: PropertyName::Name(name),
                        ..
                    }
                    | Property::Shorthand { name, .. } => name.symbol == field.name,
                    _ => false,
                })
            };
            // types #optional
            let is_given = |field: &Field| {
                matches!(self.resolve(field.ty), Type::Optional(_)) || is_written(field)
            };
            properties.iter().all(is_field) && self.objects.fields(object).iter().all(is_given)
        };
        objects
            .into_iter()
            .any(has_fields_written)
            .then_some(compared)
    }

    /// Checks a value that `taker` takes for good. An object that already
    /// has a name would have to move there, and whether it may is a
    /// question for the ownership rules.
    // ownership #1
    pub(super) fn takes(&mut self, id: ExprId, ty: Type, taker: Taker) {
        // types #a-part-of-an-array-is-a-view
        if self.view_taken(id, ty, taker) {
            return;
        }
        if !self.holds_object(ty) || self.is_new_object(id) {
            return;
        }
        // ownership #6
        // A function that is written or named here is made here.
        if self.names.function_passed(self.tree, id).is_some() {
            return;
        }
        // The value has an error of its own, and one is enough.
        if self.exprs.get(&id) == Some(&Type::Error) {
            return;
        }
        let moved_from = self.lent_path(id);
        if moved_from.is_none()
            && let Some(call) = self.borrowed_call_in(id)
        {
            self.takes_borrowed_result(id, call, ty, taker);
            return;
        }
        // ownership #1
        // The object moves from the side that is picked.
        if moved_from.is_none()
            && let Some(sides) = self.picked(id)
        {
            let what = match taker {
                Taker::Place | Taker::Return => {
                    for side in sides {
                        self.takes(side, ty, taker);
                    }
                    return;
                }
                Taker::Constant(_) => "a second name for an object picked with `? :` or `??`",
                Taker::Declaration => "a second name declared with `let` outside a function",
                Taker::Default => "a default that is an object with a name",
            };
            self.unbuilt(self.tree.expr_span(id), what);
            return;
        }
        let what = match (taker, moved_from) {
            (_, None) => "picking the object that moves",
            (Taker::Declaration, Some(_)) => "a second name declared with `let` outside a function",
            (Taker::Default, Some(_)) => "a default that is an object with a name",
            // ownership #1
            (Taker::Constant(name), Some(_)) => {
                if !self.flows.has_origin(name) {
                    "a second name declared outside a function"
                } else {
                    let found = self.exprs.get(&id).map(|&found| self.resolve(found));
                    if found != Some(self.resolve(ty)) {
                        self.widened.insert(id);
                    }
                    return;
                }
            }
            // Whether the object is there to move, or stays where it is
            // and is borrowed, is a question for the ownership rules.
            (Taker::Place | Taker::Return, Some(_)) => return,
        };
        self.unbuilt(self.tree.expr_span(id), what);
    }

    /// Reports a call that lends an object with a later argument that
    /// changes where the object is kept.
    // ownership #5
    pub(super) fn lent_once(
        &mut self,
        callee: ExprId,
        function: FunctionId,
        args: &[Argument],
        params: &[Type],
    ) {
        for (index, argument) in args.iter().enumerate() {
            let Some(&found) = self.exprs.get(&argument.value) else {
                continue;
            };
            if !self.holds_object(found) || self.is_of_new_object(argument.value) {
                continue;
            }
            // types #a-part-of-an-array-is-a-view
            // A view is passed as the value it is, and writes where its
            // array is.
            if let Type::View(..) = self.resolve(found) {
                continue;
            }
            let span = self.tree.expr_span(argument.value);
            // ownership #3
            // A borrow that may be `null` is passed as a copy of what it
            // stands for, which would take the changes in its place.
            if self.flows.changes_in(callee, function, index)
                && self.is_lent_or_null(argument.value)
            {
                let what = "changing an object through a borrow that may be `null`, where a \
                            function is passed it before it is checked for `null`";
                self.unbuilt(span, what);
                continue;
            }
            // A copy of the object would take the changes in its place.
            if self.flows.changes_in(callee, function, index)
                && !self.is_lent_in_place(argument.value)
            {
                self.unbuilt(
                    span,
                    "changing an object picked between a new one and a named one, or between two types",
                );
                continue;
            }
            // An object lent as a wider type is moved out for the call and
            // back after it, so nothing may change even its fields in
            // between.
            let widened = params
                .get(index)
                .is_some_and(|&param| self.resolve(param) != self.resolve(found));
            for side in self.picked_from(argument.value) {
                if self.is_of_new_object(side) {
                    continue;
                }
                let Some(path) = self.lent_path(side) else {
                    // ownership #3
                    // What a borrowed result is protected from while the
                    // other arguments are worked out is a question for
                    // the ownership rules.
                    if self.borrowed_call_in(side).is_none() {
                        self.unbuilt(span, "passing an object picked with `?.`");
                    }
                    continue;
                };
                let later = || args[index + 1..].iter().map(|later| later.value);
                if let Some(replaces) = later().find(|&later| self.can_change([later], &path)) {
                    let found = format!("{} is passed here", self.named(side));
                    let message = format!(
                        "{} is passed to this call, and a later argument can replace it before \
                         the call starts",
                        self.named(side)
                    );
                    self.replaced_before_use((side, found), replaces, message);
                } else if widened && self.can_change_within(later(), &path) {
                    self.unbuilt(
                        span,
                        "lending an object as a wider type that a later argument of the call changes",
                    );
                }
            }
        }
    }

    /// The two values an expression gives one of, when it is `a ? b : c`
    /// or `b ?? c`.
    pub(super) fn picked(&self, id: ExprId) -> Option<[ExprId; 2]> {
        match self.tree.expr(id) {
            Expr::Conditional {
                then, otherwise, ..
            } => Some([*then, *otherwise]),
            Expr::Binary {
                op: BinaryOp::NullishOr,
                left,
                right,
            } => Some([*left, *right]),
            _ => None,
        }
    }

    /// The expressions the value of `id` comes from: `id` itself, or each
    /// side of a `? :` or a `??`, and of those inside one.
    pub(super) fn picked_from(&self, id: ExprId) -> Vec<ExprId> {
        match self.picked(id) {
            Some(sides) => {
                let sides = sides.into_iter();
                sides.flat_map(|side| self.picked_from(side)).collect()
            }
            None => vec![id],
        }
    }

    /// Whether a function that is passed `id` is lent the object where it
    /// is kept: under a name, in a borrowed result, or on each side of a
    /// `? :` or a `??` whose sides are kept as the one type it gives.
    // ownership #2
    pub(super) fn is_lent_in_place(&self, id: ExprId) -> bool {
        let Some([first, second]) = self.picked(id) else {
            return self.lent_path(id).is_some() || self.borrowed_call_in(id).is_some();
        };
        let found = |id: ExprId| self.exprs.get(&id).map(|&found| self.resolve(found));
        let ty = found(id);
        // The left side of a `??` is kept with `null` beside it.
        let is_conditional = matches!(self.tree.expr(id), Expr::Conditional { .. });
        let first_ty = found(first).map(|first| {
            if is_conditional {
                first
            } else {
                self.without_null(first)
            }
        });
        first_ty == ty
            && found(second) == ty
            && self.is_lent_in_place(first)
            && self.is_lent_in_place(second)
    }

    /// Reports a `console.log` that prints an object which a later
    /// argument changes the place of. An object that has a place is read
    /// there once every argument is worked out, so it shows what a later
    /// argument did to its fields. One that an argument assigns is read
    /// right then, so no later argument may change it at all.
    // projects #the-program-entry, ownership #5
    pub(super) fn read_when_printed(&mut self, args: &[Argument]) {
        for (index, argument) in args.iter().enumerate() {
            let ty = self.exprs.get(&argument.value).copied();
            if !ty.is_some_and(|ty| self.holds_object(ty)) {
                continue;
            }
            // types #a-part-of-an-array-is-a-view
            // A view is in use until the call, and the ownership rules
            // keep its array as it is until then.
            if let Some(Type::View(..)) = ty.map(|ty| self.resolve(ty)) {
                continue;
            }
            let later = || args[index + 1..].iter().map(|later| later.value);
            // A borrowed result is read right then, as an assigned object
            // is.
            let read_now = self.lent_path(argument.value).is_none()
                || matches!(self.tree.expr(argument.value), Expr::Assign { .. });
            let mut paths = self.read_from(argument.value).into_iter();
            let changes = paths.any(|path| {
                self.can_change(later(), &path)
                    || (read_now && self.can_change_within(later(), &path))
            });
            if changes {
                self.unbuilt(
                    self.tree.expr_span(argument.value),
                    "printing an object that a later argument of the call changes",
                );
            }
        }
    }

    /// Reports each of `values` that changes the object `compared` names
    /// as it is worked out, where the two are then compared. The object
    /// is read before the value is worked out, and compared as it is
    /// after.
    // objects #equality, ownership #5
    pub(super) fn compared_as_it_is(&mut self, compared: ExprId, values: &[ExprId]) {
        let ty = self.exprs.get(&compared).copied();
        if !ty.is_some_and(|ty| self.holds_object(ty)) {
            return;
        }
        let paths = self.read_from(compared);
        for &value in values {
            if paths
                .iter()
                .any(|path| self.can_change_within([value], path))
            {
                self.unbuilt(
                    self.tree.expr_span(value),
                    "comparing an object with a value that changes it",
                );
            }
        }
    }

    /// Reports `object.field = value` where working out the value changes
    /// `object`, which is found before the value is worked out.
    // ownership #5
    pub(super) fn kept_while_assigned(&mut self, target: ExprId, value: ExprId) {
        let Expr::Member { object, .. } = self.tree.expr(target) else {
            return;
        };
        let Some(path) = self.lent_path(*object) else {
            return;
        };
        if self.can_change([value], &path) {
            let found = format!("a field of {} is given this value", self.named(*object));
            let message = format!(
                "{} can be replaced while the value for its field is worked out",
                self.named(*object)
            );
            self.replaced_before_use((*object, found), value, message);
        }
    }

    /// What a message calls the object that `id` names: its path in
    /// backticks.
    fn named(&self, id: ExprId) -> String {
        match self.path_text(id) {
            Some(path) => format!("`{path}`"),
            None => "the object".to_owned(),
        }
    }

    /// Reports `replaces`, which can give the place that `used` names
    /// another object before the code that found the object there has
    /// used it. `found` is what to say at `used`.
    // ownership #5
    fn replaced_before_use(
        &mut self,
        (used, found): (ExprId, String),
        replaces: ExprId,
        message: String,
    ) {
        let label = format!("this can give {} another object", self.named(used));
        let diagnostic = Diagnostic::new(
            ErrorName::BorrowedWhileChanged,
            message,
            self.tree.expr_span(replaces),
            label,
        )
        .with_secondary(self.tree.expr_span(used), found)
        .with_help("work this value out in a `const` on the line before".to_owned());
        self.diagnostics.push(diagnostic);
    }

    /// `object.clone()`, a separate object with what `object` holds.
    // ownership #1
    pub(super) fn clone_of(
        &mut self,
        body: &mut Body,
        span: Span,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Type {
        let ty = self.value(body, object);
        for argument in args {
            self.value(body, argument.value);
        }
        if ty == Type::Error {
            return Type::Error;
        }
        // types #a-part-of-an-array-is-a-view
        if let Type::View(array, _) = self.resolve(ty) {
            return Type::Array(array);
        }
        // objects #built-in-interfaces
        if self.is_not_cloned(ty) {
            let parameter = self.type_text(ty);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!("`clone` needs a value that can be copied, and nothing says a `{parameter}` can"),
                    name.span,
                    format!("called on a `{parameter}`"),
                )
                .with_help(format!(
                    "write the type parameter as `{parameter} extends Clone`, and the function \
                     is used only with types that can"
                )),
            );
            return ty;
        }
        // A value that is copied wherever it goes is its own copy.
        if !self.holds_object(ty) {
            return ty;
        }
        if let Type::Optional(_) = self.resolve(ty) {
            let described = self.described(ty);
            let (subject, help) = match self.path_text(object) {
                Some(path) => (
                    format!("`{path}`"),
                    format!("check it first, as in `if ({path} !== null)`"),
                ),
                None => ("this value".to_owned(), "check it first".to_owned()),
            };
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::MayBeNull,
                    format!("{subject} may be `null`, and `null` has no `clone`"),
                    self.tree.expr_span(object),
                    format!("this is {described}"),
                )
                .with_help(help),
            );
            return Type::Error;
        }
        // objects #classes
        if self.clone_with_cleanup(name.span, ty) {
            return Type::Error;
        }
        // types #arrays-map-and-set
        if self.array_in_choice(ty, false) {
            let what = "a copy of a value with an array in a part that may be `null` or of \
                        several types";
            return self.unbuilt(name.span, what);
        }
        if !args.is_empty() {
            let given = match args.len() {
                1 => "1 is".to_owned(),
                count => format!("{count} are"),
            };
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`clone` takes no argument, and {given} given"),
                Span::new(name.span.end, span.end),
                "`clone` copies the object as it is".to_owned(),
            ));
            return Type::Error;
        }
        ty
    }

    /// The type of `object?.clone(args)`: a copy of the object where
    /// there is one, and `null` where there is none.
    // types #optional
    pub(super) fn clone_where_present(
        &mut self,
        body: &mut Body,
        span: Span,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Type {
        let ty = self.value(body, object);
        for argument in args {
            self.value(body, argument.value);
        }
        let inner = self.without_null(ty);
        if self.resolve(ty) == Type::Error || self.clone_with_cleanup(name.span, inner) {
            return Type::Error;
        }
        // types #arrays-map-and-set
        if self.array_in_choice(inner, false) {
            let what = "a copy of a value with an array in a part that may be `null` or of \
                        several types";
            return self.unbuilt(name.span, what);
        }
        if !args.is_empty() {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                "`clone` takes no argument".to_owned(),
                Span::new(name.span.end, span.end),
                "`clone` copies the object as it is".to_owned(),
            ));
            return Type::Error;
        }
        match self.resolve(ty) {
            Type::Optional(_) => ty,
            _ => self.optional(ty),
        }
    }

    /// Whether nothing else holds the value of the expression: it makes
    /// its object, or its value is no object.
    pub(super) fn is_new_object(&self, id: ExprId) -> bool {
        let found = self.exprs.get(&id);
        if found.is_some_and(|&found| found != Type::Error && !self.holds_object(found)) {
            return true;
        }
        // ownership #6
        // A closure or a declared function is made into a value where it
        // is named.
        if self.names.function_passed(self.tree, id).is_some() {
            return true;
        }
        match self.tree.expr(id) {
            // ownership #3
            Expr::Call { .. } => !self.borrowed_calls.contains(&id),
            Expr::Object(_)
            | Expr::Array(_)
            | Expr::Null
            | Expr::New { .. }
            | Expr::Catch { .. } => true,
            // concurrency #starting-tasks, errors #try-pass-the-error-up
            Expr::Unary {
                op: UnaryOp::Await | UnaryOp::Try,
                ..
            } => true,
            Expr::Conditional {
                then: first,
                otherwise: second,
                ..
            }
            | Expr::Binary {
                op: BinaryOp::NullishOr,
                left: first,
                right: second,
            } => self.is_new_object(*first) && self.is_new_object(*second),
            Expr::Postfix {
                op: PostfixOp::NonNull,
                operand,
            } => self.is_new_object(*operand),
            _ => false,
        }
    }

    /// Whether the value of the expression is a new object or a part of
    /// one, as `load().home` is: nothing with a name holds it.
    fn is_of_new_object(&self, id: ExprId) -> bool {
        match self.tree.expr(id) {
            Expr::Member { object, .. } => self.is_of_new_object(*object),
            Expr::Postfix {
                op: PostfixOp::NonNull,
                operand,
            } => self.is_of_new_object(*operand),
            _ => self.is_new_object(id),
        }
    }

    /// An object type as a message names it: "a `Point`", or its fields
    /// when no declaration names it.
    pub(super) fn object_described(&self, object: Object) -> String {
        let shape = &self.objects.shapes[object.index()];
        match shape.name {
            Some(_) => Self::with_article(&self.type_text(Type::Object(object))),
            None => format!("an object `{}`", self.type_text(Type::Object(object))),
        }
    }

    /// A type written as `text`, as a message names it: "an `i32?`".
    pub(super) fn with_article(text: &str) -> String {
        let is_vowel = |letter: char| "aeiou".contains(letter.to_ascii_lowercase());
        let is_consonant = |letter: char| letter.is_ascii_alphabetic() && !is_vowel(letter);
        let mut letters = text.chars();
        let article = match (letters.next(), letters.next(), letters.next()) {
            // "a `User`" and "a `u8`", but "an `Update`".
            (Some('U' | 'u'), second, third) => {
                if second.is_some_and(is_consonant) && third.is_some_and(is_consonant) {
                    "an"
                } else {
                    "a"
                }
            }
            (Some(first), ..) if is_vowel(first) => "an",
            _ => "a",
        };
        format!("{article} `{text}`")
    }

    /// The type as it is written in code.
    pub(super) fn type_text(&self, ty: Type) -> String {
        match self.resolve(ty) {
            Type::Number | Type::Undecided(_) => "number".to_owned(),
            Type::F32 => "f32".to_owned(),
            Type::Integer(integer) => integer.name().to_owned(),
            Type::Boolean => "boolean".to_owned(),
            Type::String => "string".to_owned(),
            Type::StringPos => "StringPos".to_owned(),
            Type::Void => "void".to_owned(),
            Type::Null => "null".to_owned(),
            Type::StringSet(set) => self.string_set_text(set),
            // errors #returning-a-result
            ty @ Type::Union(union) => match self.outcomes.of(ty) {
                Some(outcome) => format!(
                    "Result<{}, {}>",
                    self.type_text(outcome.value),
                    self.type_text(outcome.error)
                ),
                None => self.union_text(union),
            },
            Type::Enum(of) => self.tree.text(self.enums.name(of)).to_owned(),
            // types #a-part-of-an-array-is-a-view
            Type::View(array, writes) => {
                let element = self.type_text(self.arrays.element(array));
                match writes {
                    ViewKind::Reads => format!("View<{element}>"),
                    ViewKind::Writes => format!("mut View<{element}>"),
                    ViewKind::Picks => format!("lazy View<{element}>"),
                }
            }
            // types #arrays-map-and-set
            Type::Array(array) => {
                let element = self.arrays.element(array);
                let text = self.type_text(element);
                let needs_brackets = matches!(
                    self.resolve(element),
                    Type::Union(_) | Type::Function(_) | Type::StringSet(_)
                ) && text.contains(' ');
                if needs_brackets {
                    format!("({text})[]")
                } else {
                    format!("{text}[]")
                }
            }
            Type::Function(callable) => self.callable_text(callable),
            Type::Promise(promise) => {
                format!(
                    "Promise<{}>",
                    self.type_text(self.promises.awaited(promise))
                )
            }
            Type::Channel(channel) => {
                format!("Channel<{}>", self.type_text(self.channels.sent(channel)))
            }
            Type::Shared(shared) => {
                format!("Shared<{}>", self.type_text(self.shareds.held(shared)))
            }
            Type::Weak(shared) => {
                format!("Weak<{}>", self.type_text(self.shareds.held(shared)))
            }
            Type::TaskGroup => "TaskGroup".to_owned(),
            Type::Optional(optional) => match self.optionals.inner(optional) {
                inner if self.outcomes.of(inner).is_some() => format!("{}?", self.type_text(inner)),
                Type::Union(union) => self.union_or_null_text(union),
                Type::StringSet(set) => self.string_set_or_null_text(set),
                inner => format!("{}?", self.type_text(inner)),
            },
            Type::Error => "?".to_owned(),
            Type::Object(object) => {
                let shape = &self.objects.shapes[object.index()];
                // objects #generics
                if let (Some(name), Some((_, args))) = (shape.name, self.class_args.get(&object)) {
                    let args: Vec<String> = args.iter().map(|&arg| self.type_text(arg)).collect();
                    return format!("{}<{}>", self.tree.text(name), args.join(", "));
                }
                if let Some(name) = shape.name {
                    return self.tree.text(name).to_owned();
                }
                let fields: Vec<String> = shape
                    .fields
                    .iter()
                    .map(|field| {
                        let readonly = if field.readonly { "readonly " } else { "" };
                        let name = self.tree.text(field.name);
                        let ty = match field.always {
                            Some(always) => always.to_string(),
                            None => self.type_text(field.ty),
                        };
                        format!("{readonly}{name}: {ty}")
                    })
                    .collect();
                if fields.is_empty() {
                    "{}".to_owned()
                } else {
                    format!("{{ {} }}", fields.join("; "))
                }
            }
        }
    }
}
