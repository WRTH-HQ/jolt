//! Classes: the type each one declares, `new`, `this`, and calls of
//! methods.
// objects #classes

use std::collections::{HashMap, HashSet};

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::names::{Definition, VariableId};
use crate::path::Path;
use crate::source::Span;
use crate::syntax::{
    self, Argument, ClassMember, Expr, ExprId, FunctionId, FunctionKind, ItemKind, Name,
    PropertyName, Stmt, StmtId, Symbol, Visibility,
};

use super::checker::{Body, Checker};
use super::expression::Call;
use super::narrowing::{Fact, Shows};
use super::object::Field;
use super::ty::{Object, Type};

/// What the checker knows of one class.
#[derive(Debug)]
pub(super) struct Class {
    object: Object,
    methods: HashMap<Symbol, FunctionId>,
    constructor: Option<FunctionId>,
    private: HashSet<Symbol>,
    /// The fields that have a value before the constructor runs, each
    /// with the value it is written with. A field that may be `null` and
    /// is written with none holds `null`.
    given: Vec<(Symbol, Option<ExprId>)>,
}

/// The classes of a program, by the statement that declares each and by
/// the type it declares.
#[derive(Debug, Default)]
pub struct Classes {
    by_statement: HashMap<StmtId, Class>,
    by_object: HashMap<Object, StmtId>,
}

impl Classes {
    /// The statement that declares the class whose type is `object`,
    /// when it is the type of a class.
    pub(super) fn of(&self, object: Object) -> Option<StmtId> {
        self.by_object.get(&object).copied()
    }

    /// The constructor of the class whose type is `object`, when it is a
    /// class and has one.
    pub(super) fn constructor(&self, object: Object) -> Option<FunctionId> {
        self.by_statement[self.by_object.get(&object)?].constructor
    }

    /// The fields of the class whose type is `object` that have a value
    /// before its constructor runs, each with the value it is written
    /// with.
    pub(super) fn given(&self, object: Object) -> &[(Symbol, Option<ExprId>)] {
        match self.by_object.get(&object) {
            Some(class) => &self.by_statement[class].given,
            None => &[],
        }
    }
}

impl Checker<'_> {
    /// The type that the class `class`, declared by `stmt`, is.
    pub(super) fn class_type(&mut self, stmt: StmtId, class: &syntax::Class) -> Type {
        if let Some(type_param) = class.type_params.first() {
            return self.unbuilt(type_param.name.span, "types with type parameters");
        }
        if let Some(&first) = class.implements.first() {
            return self.unbuilt(self.tree.type_span(first), "`implements`");
        }
        let mut fields: Vec<Field> = Vec::new();
        let mut known = Class {
            object: Object::new(0),
            methods: HashMap::new(),
            constructor: None,
            private: HashSet::new(),
            given: Vec::new(),
        };
        let mut is_whole = true;
        for member in &class.members {
            let (modifiers, name) = match &member.node {
                ClassMember::Field {
                    modifiers, name, ..
                }
                | ClassMember::Method {
                    modifiers, name, ..
                } => (modifiers, name),
            };
            let kind = match &member.node {
                ClassMember::Method { function, .. } => Some(self.tree.function(*function).kind),
                ClassMember::Field { .. } => None,
            };
            let unbuilt = match (name, kind) {
                _ if modifiers.is_static => Some("`static`"),
                (_, Some(FunctionKind::Getter | FunctionKind::Setter)) => {
                    Some("getters and setters")
                }
                (PropertyName::Name(_), _) | (_, Some(FunctionKind::Constructor)) => None,
                _ => Some("members whose name is not a plain word"),
            };
            if let Some(what) = unbuilt {
                self.unbuilt(member.place.0, what);
                is_whole = false;
                continue;
            }
            let is_private = modifiers.visibility == Some(Visibility::Private);
            match &member.node {
                ClassMember::Method { function, .. } if kind == Some(FunctionKind::Constructor) => {
                    is_whole &= self.constructor_takes_values(*function);
                    known.constructor = Some(*function);
                }
                ClassMember::Method { function, .. } => {
                    let PropertyName::Name(name) = name else {
                        unreachable!("a method that is built has a plain name");
                    };
                    known.methods.insert(name.symbol, *function);
                    if is_private {
                        known.private.insert(name.symbol);
                    }
                }
                ClassMember::Field { ty, init, .. } => {
                    let PropertyName::Name(name) = name else {
                        unreachable!("a field that is built has a plain name");
                    };
                    let ty = match (ty, init) {
                        (Some(ty), _) => self.written_type(*ty),
                        (None, Some(init)) => self.type_of_field_value(*name, *init),
                        (None, None) => self.field_needs_type(*name),
                    };
                    let is_optional = matches!(self.resolve(ty), Type::Optional(_));
                    if init.is_some() || is_optional {
                        known.given.push((name.symbol, *init));
                    }
                    if is_private {
                        known.private.insert(name.symbol);
                    }
                    fields.push(Field {
                        name: name.symbol,
                        ty,
                        readonly: modifiers.readonly,
                        always: None,
                    });
                }
            }
        }
        if !is_whole || fields.iter().any(|field| field.ty == Type::Error) {
            return Type::Error;
        }
        let object = self.objects.declare(fields, class.name.symbol);
        known.object = object;
        self.classes.by_object.insert(object, stmt);
        self.classes.by_statement.insert(stmt, known);
        Type::Object(object)
    }

    /// Reports a constructor parameter that is written as a field of the
    /// class as well. Returns whether there is none.
    fn constructor_takes_values(&mut self, constructor: FunctionId) -> bool {
        let params = &self.tree.function(constructor).params;
        let property = params
            .iter()
            .find(|param| param.modifiers.visibility.is_some() || param.modifiers.readonly);
        if let Some(property) = property {
            let span = self.tree.pattern_span(property.pattern);
            self.unbuilt(span, "a constructor parameter that is a field as well");
        }
        property.is_none()
    }

    fn type_of_field_value(&mut self, name: Name, value: ExprId) -> Type {
        match self.tree.expr(value) {
            Expr::String(_) => return Type::String,
            Expr::Bool(_) => return Type::Boolean,
            _ if self.is_number_literal(value) => return Type::Number,
            _ => {}
        }
        let text = self.tree.text(name.symbol);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::VariableNeedsType,
                format!("the field `{text}` needs a type"),
                name.span,
                "no type is written for this field".to_owned(),
            )
            .with_secondary(
                self.tree.expr_span(value),
                "only a number, a string, `true` or `false` gives its type".to_owned(),
            )
            .with_help(format!(
                "write the type after the name, as in `{text}: number`"
            )),
        );
        Type::Error
    }

    fn field_needs_type(&mut self, name: Name) -> Type {
        let text = self.tree.text(name.symbol);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::VariableNeedsType,
                format!("the field `{text}` needs a type"),
                name.span,
                "no type is written for this field, and no value".to_owned(),
            )
            .with_help(format!(
                "write the type after the name, as in `{text}: number`"
            )),
        );
        Type::Error
    }

    /// Checks the class that `stmt` declares: the values its fields are
    /// written with, its constructor and its methods.
    pub(super) fn class(&mut self, stmt: StmtId, class: &syntax::Class) {
        let ty = self.declared_type(stmt, class.name.span);
        let Type::Object(object) = ty else {
            return;
        };
        for method in self.names.methods() {
            if self.names.class_of(method) != Some(stmt) {
                continue;
            }
            if let Some(this) = self.names.receiver(method) {
                self.variables.insert(this, ty);
            }
            if let Some((_, this)) = self.names.receiver_parameter(self.tree, method) {
                self.parameters.insert(this);
            }
        }
        if self.classes.constructor(object).is_none() {
            let mut body = Body::of_module();
            self.settled(|checker| checker.field_values(&mut body, object));
            self.fields_without_constructor(class, object);
        }
        for method in self.names.methods() {
            if self.names.class_of(method) == Some(stmt) {
                self.function(method);
            }
        }
    }

    /// Checks the value each field of the class `object` is written
    /// with, as the value a variable of the field's type is given.
    fn field_values(&mut self, body: &mut Body, object: Object) {
        let tree = self.tree;
        for (name, value) in self.classes.given(object).to_vec() {
            let (Some(value), Some(field)) = (value, self.objects.field(object, name)) else {
                continue;
            };
            let text = tree.text(name);
            self.expect(body, value, field.ty, |described| {
                (tree.expr_span(value), format!("`{text}` is {described}"))
            });
        }
    }

    /// Reports each field of a class with no constructor that nothing
    /// gives a value.
    fn fields_without_constructor(&mut self, class: &syntax::Class, object: Object) {
        let given: Vec<Symbol> = self
            .classes
            .given(object)
            .iter()
            .map(|&(name, _)| name)
            .collect();
        for field in self.objects.fields(object).to_vec() {
            if given.contains(&field.name) {
                continue;
            }
            let text = self.tree.text(field.name);
            let class_name = self.tree.text(class.name.symbol);
            let member = class.members.iter().find(|member| match &member.node {
                ClassMember::Field {
                    name: PropertyName::Name(name),
                    ..
                } => name.symbol == field.name,
                _ => false,
            });
            let span = member.map_or(class.name.span, |member| member.place.0);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::MissingField,
                    format!("nothing gives the field `{text}` of `{class_name}` a value"),
                    span,
                    "this field has no value, and the class has no constructor".to_owned(),
                )
                .with_help(format!(
                    "write a value for it, as in `{text} = ...`, or give `{class_name}` a \
                     constructor that sets it"
                )),
            );
        }
    }

    /// Starts the body of `function` where it is a constructor: checks
    /// the values the fields are written with, and notes which fields
    /// have a value before the first line.
    pub(super) fn constructor_starts(&mut self, body: &mut Body, function: FunctionId) {
        let Some((this, object)) = self.constructed_by(function) else {
            return;
        };
        self.unset.insert(this);
        self.field_values(body, object);
        for &(name, _) in self.classes.given(object) {
            let path = Path {
                root: this,
                fields: vec![name],
            };
            let shows = Shows::Given;
            body.known.insert(Fact { path, shows });
        }
    }

    /// The variable that stands for `this` in `function` and the type of
    /// the object it makes, where `function` is a constructor.
    fn constructed_by(&self, function: FunctionId) -> Option<(VariableId, Object)> {
        if self.tree.function(function).kind != FunctionKind::Constructor {
            return None;
        }
        let this = self.names.receiver(function)?;
        match self.variables.get(&this) {
            Some(&Type::Object(object)) => Some((this, object)),
            _ => None,
        }
    }

    /// The first field of the object a constructor is making that may
    /// have no value yet, where `this` stands for the object.
    fn field_not_given(&self, body: &Body, this: VariableId) -> Option<Symbol> {
        let Some(&Type::Object(object)) = self.variables.get(&this) else {
            return None;
        };
        let fields = self.objects.fields(object).iter();
        let mut names = fields.map(|field| field.name);
        names.find(|&name| {
            let path = Path {
                root: this,
                fields: vec![name],
            };
            let shows = Shows::Given;
            !body.known.contains(&Fact { path, shows })
        })
    }

    /// The type of `this`, the expression `id`. In a constructor it
    /// stands for an object that is being made, and is used for nothing
    /// but giving a field its value until every field has one.
    pub(super) fn this(&mut self, body: &mut Body, id: ExprId) -> Type {
        let span = self.tree.expr_span(id);
        let Some(Definition::Variable(this)) = self.names.definition(id) else {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::UnknownName,
                "`this` is used outside the methods of a class".to_owned(),
                span,
                "no object is being worked on here".to_owned(),
            ));
            return Type::Error;
        };
        let is_set_through = self.set_through.take() == Some(id);
        let missing = self
            .field_not_given(body, this)
            .filter(|_| self.unset.contains(&this));
        if let (Some(missing), false) = (missing, is_set_through) {
            let text = self.tree.text(missing);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::UsedBeforeAssigned,
                    format!("`this` is used before its field `{text}` has a value"),
                    span,
                    "used here".to_owned(),
                )
                .with_help(format!(
                    "give `this.{text}` a value on every way to this line: until every field \
                     has one, a constructor only gives fields their values"
                )),
            );
        }
        self.narrowed(body, id, self.variable_type(this))
    }

    /// Notes that the code is about to give a field of `object` a value,
    /// which a constructor may do before every field has one.
    pub(super) fn field_about_to_be_set(&mut self, object: ExprId) {
        if let Expr::This = self.tree.expr(object) {
            self.set_through = Some(object);
        }
    }

    /// Whether `object` is `this` in a constructor, which gives the
    /// fields of the object it makes their first values.
    pub(super) fn is_being_made(&self, body: &Body, object: ExprId) -> bool {
        let is_this = matches!(self.tree.expr(object), Expr::This);
        is_this
            && body
                .function
                .is_some_and(|function| self.constructed_by(function).is_some())
    }

    /// Reports a constructor that can end, at `end`, with a field that
    /// has no value.
    pub(super) fn constructor_ends(&mut self, body: &Body, end: Span) {
        let Some(function) = body.function else {
            return;
        };
        let Some((this, _)) = self.constructed_by(function) else {
            return;
        };
        let Some(missing) = self.field_not_given(body, this) else {
            return;
        };
        let text = self.tree.text(missing);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::MissingField,
                format!("the constructor can end without giving `{text}` a value"),
                end,
                format!("`this.{text}` may have no value here"),
            )
            .with_help(format!(
                "give `this.{text}` a value on every way through the constructor, or write \
                 one where the field is declared"
            )),
        );
    }

    /// The type of `new callee(args)`, the expression `id`.
    pub(super) fn new_object(
        &mut self,
        body: &mut Body,
        id: ExprId,
        callee: ExprId,
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        let callee_span = self.tree.expr_span(callee);
        let class = match self.names.definition(callee) {
            Some(Definition::Item(stmt)) => match self.tree.stmt(stmt) {
                Stmt::Item(item) => match &item.kind {
                    ItemKind::Class(class) => Some((stmt, class)),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        let Some((stmt, class)) = class else {
            for argument in args {
                self.value(body, argument.value);
            }
            if self.names.definition(callee).is_some() {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::NotAFunction,
                    "`new` makes an object of a class, and this is no class".to_owned(),
                    callee_span,
                    "not the name of a class".to_owned(),
                ));
            }
            return Type::Error;
        };
        let ty = self.declared_type(stmt, callee_span);
        let Type::Object(object) = ty else {
            return Type::Error;
        };
        match self.classes.constructor(object) {
            Some(function) => {
                let call = Call {
                    span,
                    callee_span,
                    function,
                    id,
                    used: false,
                };
                self.call_function(body, call, args);
            }
            None => {
                for argument in args {
                    self.value(body, argument.value);
                }
                let name = format!("`{}`", self.tree.text(class.name.symbol));
                self.argument_count(span, (&name, class.name.span), &[], args);
            }
        }
        ty
    }

    /// The type of the call `id` of `object.name(args)`, when `object` is
    /// an object of a class with a method of that name. `None` when it
    /// is not, with `object` checked.
    pub(super) fn method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (object, name): (ExprId, Name),
        args: &[Argument],
        used: bool,
    ) -> Option<Type> {
        let receiver = self.expr(body, object);
        let class = match self.resolve(receiver) {
            Type::Object(of) => self.classes.of(of)?,
            _ => return None,
        };
        let known = &self.classes.by_statement[&class];
        let Some(&function) = known.methods.get(&name.symbol) else {
            let field = self.objects.field(known.object, name.symbol);
            let text = self.tree.text(name.symbol);
            let described = self.described(receiver);
            let diagnostic = match field {
                Some(_) => Diagnostic::new(
                    ErrorName::NotAFunction,
                    format!("`{text}` is a field of {described}, not a method"),
                    name.span,
                    "called here".to_owned(),
                ),
                None => Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("{described} has no method `{text}`"),
                    name.span,
                    format!("not a method of {described}"),
                ),
            };
            self.diagnostics.push(diagnostic);
            for argument in args {
                self.value(body, argument.value);
            }
            return Some(Type::Error);
        };
        if known.private.contains(&name.symbol) {
            self.private_used(body, class, name, "method");
        }
        let Expr::Call { callee, .. } = self.tree.expr(id) else {
            unreachable!("a method is called by a call");
        };
        self.methods_called.insert(*callee, function);
        let call = Call {
            span: self.tree.expr_span(id),
            callee_span: name.span,
            function,
            id,
            used,
        };
        Some(self.call_function(body, call, args))
    }

    /// Whether a value of the type `ty` is an object of a class, or has
    /// one in a field.
    pub(super) fn holds_class(&self, ty: Type) -> bool {
        match self.resolve(ty) {
            Type::Object(object) => {
                let mut fields = self.objects.fields(object).iter();
                self.classes.of(object).is_some() || fields.any(|field| self.holds_class(field.ty))
            }
            Type::Optional(_) => self.holds_class(self.without_null(ty)),
            _ => false,
        }
    }

    /// Reports the use of `name`, a private field or method of the class
    /// that `class` declares, outside the class.
    fn private_used(&mut self, body: &Body, class: StmtId, name: Name, what: &str) {
        let inside = body
            .function
            .and_then(|function| self.names.class_around(function));
        if inside == Some(class) {
            return;
        }
        let Stmt::Item(item) = self.tree.stmt(class) else {
            return;
        };
        let ItemKind::Class(declared) = &item.kind else {
            return;
        };
        let text = self.tree.text(name.symbol);
        let class_name = self.tree.text(declared.name.symbol);
        self.diagnostics.push(Diagnostic::new(
            ErrorName::PrivateMember,
            format!("`{text}` is a private {what} of `{class_name}`"),
            name.span,
            format!("only the methods of `{class_name}` can use it"),
        ));
    }

    /// Reports the use of the field `name` of the class type `object`
    /// outside the class, when the field is private.
    pub(super) fn private_field_used(&mut self, body: &Body, object: Object, name: Name) {
        let Some(class) = self.classes.of(object) else {
            return;
        };
        if self.classes.by_statement[&class]
            .private
            .contains(&name.symbol)
        {
            self.private_used(body, class, name, "field");
        }
    }
}
