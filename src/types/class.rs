//! Classes: the type each one declares, `new`, `this`, and calls of
//! methods.
// objects #classes

use std::collections::{HashMap, HashSet};

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::names::{Definition, VariableId};
use crate::path::Path;
use crate::source::Span;
use crate::syntax::{
    self, Argument, AssignOp, ClassMember, Expr, ExprId, FunctionBody, FunctionId, FunctionKind,
    ItemKind, Name, Pattern, PropertyName, Stmt, StmtId, Symbol, TypeId, Visibility,
};

use super::checker::{Body, Checker};
use super::expression::Call;
use super::narrowing::{Fact, Shows};
use super::object::Field;
use super::ty::{Object, Type};

/// What the checker knows of one class.
#[derive(Debug)]
pub(super) struct Class {
    name: Symbol,
    object: Object,
    methods: HashMap<Symbol, FunctionId>,
    constructor: Option<FunctionId>,
    /// The functions that a read of a member runs, and those that giving
    /// one a value runs.
    getters: HashMap<Symbol, FunctionId>,
    setters: HashMap<Symbol, FunctionId>,
    private: HashSet<Symbol>,
    /// The `static` fields, each with its type and the value it is
    /// written with.
    constants: HashMap<Symbol, (Type, ExprId)>,
    /// The fields that have a value before the first line of the
    /// constructor runs, each with where the value comes from.
    given: Vec<(Symbol, Start)>,
    /// The method written `[Symbol.dispose]`.
    cleanup: Option<FunctionId>,
}

/// Where a field gets the value it has before the first line of the
/// constructor runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// The value the field is written with.
    Value(ExprId),
    /// `null`: the field may be `null` and is written with no value.
    Null,
    /// A parameter of the constructor that is written as a field.
    Parameter(VariableId),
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

    /// The name of the class whose type is `object`, when it is the type
    /// of a class.
    pub(super) fn name(&self, object: Object) -> Option<Symbol> {
        Some(self.by_statement[self.by_object.get(&object)?].name)
    }

    /// The method named `name` of the class whose type is `object` that
    /// code outside the class can call, when it has one.
    pub(super) fn method(&self, object: Object, name: Symbol) -> Option<FunctionId> {
        let class = &self.by_statement[self.by_object.get(&object)?];
        let method = class.methods.get(&name).copied();
        method.filter(|_| !class.private.contains(&name))
    }

    /// Whether the member named `name` of the class whose type is
    /// `object` is private.
    pub(super) fn is_private(&self, object: Object, name: Symbol) -> bool {
        let class = self.by_object.get(&object);
        class.is_some_and(|class| self.by_statement[class].private.contains(&name))
    }

    /// The cleanup of the class whose type is `object`, when it is a
    /// class and has one.
    pub(super) fn cleanup(&self, object: Object) -> Option<FunctionId> {
        self.by_statement[self.by_object.get(&object)?].cleanup
    }

    /// The constructor of the class whose type is `object`, when it is a
    /// class and has one.
    pub(super) fn constructor(&self, object: Object) -> Option<FunctionId> {
        self.by_statement[self.by_object.get(&object)?].constructor
    }

    /// The fields of the class whose type is `object` that have a value
    /// before the first line of its constructor runs, each with where
    /// the value comes from.
    pub(super) fn given(&self, object: Object) -> &[(Symbol, Start)] {
        match self.by_object.get(&object) {
            Some(class) => &self.by_statement[class].given,
            None => &[],
        }
    }
}

impl Checker<'_> {
    /// Notes where the constructor of the class that `stmt` declares
    /// gives a field that holds an object with a cleanup its first
    /// value: the assignments to fields of `this` that it starts with.
    /// The field holds nothing before, so there is nothing to clean up
    /// there. A field that gets its first value anywhere else is reported.
    // objects #classes
    fn first_values(&mut self, stmt: StmtId, class: &syntax::Class, object: Object) {
        let given: Vec<Symbol> = self.classes.by_statement[&stmt]
            .given
            .iter()
            .map(|&(name, _)| name)
            .collect();
        let mut first: Vec<Symbol> = Vec::new();
        let body = self
            .classes
            .constructor(object)
            .map(|constructor| &self.tree.function(constructor).body);
        if let Some(FunctionBody::Block(body)) = body
            && let Stmt::Block(statements) = self.tree.stmt(*body)
        {
            for &statement in statements {
                let Stmt::Expr(assignment) = self.tree.stmt(statement) else {
                    break;
                };
                let Expr::Assign {
                    op: AssignOp::Assign,
                    target,
                    ..
                } = self.tree.expr(*assignment)
                else {
                    break;
                };
                let Expr::Member {
                    object: on, name, ..
                } = self.tree.expr(*target)
                else {
                    break;
                };
                if !matches!(self.tree.expr(*on), Expr::This) {
                    break;
                }
                let field = self.objects.field(object, name.symbol);
                let cleans = field.is_some_and(|field| self.has_cleanup(field.ty));
                let is_first = !given.contains(&name.symbol) && !first.contains(&name.symbol);
                if cleans && is_first {
                    first.push(name.symbol);
                    self.first_given.insert(*assignment);
                }
            }
        }
        for member in &class.members {
            let ClassMember::Field {
                name: PropertyName::Name(name),
                modifiers,
                ..
            } = &member.node
            else {
                continue;
            };
            let field = self.objects.field(object, name.symbol);
            let cleans = field.is_some_and(|field| self.has_cleanup(field.ty));
            let has_start = given.contains(&name.symbol) || first.contains(&name.symbol);
            if cleans && !has_start && !modifiers.is_static {
                let what = "a field that holds an object with a cleanup and is not given its \
                            value where it is declared or by the first lines of the constructor";
                self.unbuilt(name.span, what);
            }
        }
    }

    /// Gives `this` its type, `ty`, in each method of the class that
    /// `stmt` declares.
    pub(super) fn receivers_of(&mut self, stmt: StmtId, ty: Type) {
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
    }

    /// The type that the class `class`, declared by `stmt`, is.
    pub(super) fn class_type(&mut self, stmt: StmtId, class: &syntax::Class) -> Type {
        // objects #generics
        for param in &class.type_params {
            for (written, what) in [
                (
                    param.constraint,
                    "a type parameter of a class with `extends`",
                ),
                (param.default, "a type parameter with a default"),
            ] {
                // objects #built-in-interfaces
                // What a type parameter of a class extends is checked
                // where the class is used with a type.
                if let Some(written) = written.filter(|&written| self.built_in(written).is_none()) {
                    return self.unbuilt(self.tree.type_span(written), what);
                }
            }
        }
        // objects #interfaces-with-methods
        for &named in &class.implements {
            self.implements(stmt, named);
        }
        let mut fields: Vec<Field> = Vec::new();
        let mut known = Class {
            name: class.name.symbol,
            object: Object::new(0),
            methods: HashMap::new(),
            constructor: None,
            getters: HashMap::new(),
            setters: HashMap::new(),
            private: HashSet::new(),
            constants: HashMap::new(),
            given: Vec::new(),
            cleanup: None,
        };
        let mut is_whole = true;
        let mut from_parameters: Vec<Field> = Vec::new();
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
            let cleanup = match &member.node {
                ClassMember::Method { function, .. } if self.names.is_cleanup(*function) => {
                    Some(*function)
                }
                _ => None,
            };
            if let (Some(cleanup), PropertyName::Computed(written)) = (cleanup, name) {
                let written = self.tree.expr_span(*written);
                let place = Span::new(written.start.saturating_sub(1), written.end + 1);
                self.cleanup_written(cleanup, modifiers, place);
                known.cleanup = Some(cleanup);
                continue;
            }
            let unbuilt = match (name, kind) {
                (_, Some(FunctionKind::Getter | FunctionKind::Setter)) if modifiers.is_static => {
                    Some("`static` getters and setters")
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
            if let (true, PropertyName::Name(name)) = (is_private, name) {
                known.private.insert(name.symbol);
            }
            // A `static` method is a function, and a `static` field is a
            // constant: neither is a part of an object.
            if modifiers.is_static {
                if let ClassMember::Field { ty, init, .. } = &member.node {
                    let PropertyName::Name(name) = name else {
                        unreachable!("a field that is built has a plain name");
                    };
                    is_whole &= self.static_field(&mut known, *name, *ty, *init);
                }
                continue;
            }
            match &member.node {
                ClassMember::Method { function, .. } if kind == Some(FunctionKind::Constructor) => {
                    match self.parameter_fields(*function, &mut known) {
                        Some(written) => from_parameters = written,
                        None => is_whole = false,
                    }
                    known.constructor = Some(*function);
                }
                ClassMember::Method { function, .. } => {
                    let PropertyName::Name(name) = name else {
                        unreachable!("a method that is built has a plain name");
                    };
                    let of_kind = match kind {
                        Some(FunctionKind::Getter) => &mut known.getters,
                        Some(FunctionKind::Setter) => &mut known.setters,
                        _ => &mut known.methods,
                    };
                    of_kind.insert(name.symbol, *function);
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
                    match init {
                        Some(init) => known.given.push((name.symbol, Start::Value(*init))),
                        None if is_optional => known.given.push((name.symbol, Start::Null)),
                        None => {}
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
        // A field that a parameter of the constructor declares comes
        // before the fields of the class body, as it does when the object
        // is printed.
        from_parameters.append(&mut fields);
        let fields = from_parameters;
        if !is_whole || fields.iter().any(|field| field.ty == Type::Error) {
            return Type::Error;
        }
        let object = self.objects.declare(fields, class.name.symbol);
        known.object = object;
        self.classes.by_object.insert(object, stmt);
        self.classes.by_statement.insert(stmt, known);
        Type::Object(object)
    }

    /// The fields that the parameters of `constructor` declare: each one
    /// written with `public`, `private` or `readonly` is a field that the
    /// parameter gives its value. Notes them in `known`. `None` when one
    /// of them is written in a way that is not built.
    fn parameter_fields(
        &mut self,
        constructor: FunctionId,
        known: &mut Class,
    ) -> Option<Vec<Field>> {
        let tree = self.tree;
        let mut fields = Vec::new();
        for param in &tree.function(constructor).params {
            if param.modifiers.visibility.is_none() && !param.modifiers.readonly {
                continue;
            }
            let span = tree.pattern_span(param.pattern);
            let (Pattern::Name(name), Some(variable)) = (
                tree.pattern(param.pattern),
                self.names.binding(param.pattern),
            ) else {
                self.unbuilt(
                    span,
                    "a field declared by a parameter that takes a value apart",
                );
                return None;
            };
            let Some(ty) = param.ty else {
                self.parameter_needs_type(span);
                return None;
            };
            let ty = self.written_type(ty);
            if param.modifiers.visibility == Some(Visibility::Private) {
                known.private.insert(name.symbol);
            }
            known.given.push((name.symbol, Start::Parameter(variable)));
            self.property_parameters.insert(variable);
            fields.push(Field {
                name: name.symbol,
                ty,
                readonly: param.modifiers.readonly,
                always: None,
            });
        }
        Some(fields)
    }

    /// Notes in `known` the `static` field `name`, written with the type
    /// `ty` and the value `value`. Returns whether it has both a type and
    /// a value.
    fn static_field(
        &mut self,
        known: &mut Class,
        name: Name,
        ty: Option<TypeId>,
        value: Option<ExprId>,
    ) -> bool {
        let Some(value) = value else {
            let text = self.tree.text(name.symbol);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::ConstWithoutValue,
                    format!("the `static` field `{text}` has no value"),
                    name.span,
                    "a `static` field is a constant, and is given its value here".to_owned(),
                )
                .with_help(format!("write `static {text} = ...`")),
            );
            return false;
        };
        let ty = match ty {
            Some(ty) => self.written_type(ty),
            None => self.type_of_field_value(name, value),
        };
        known.constants.insert(name.symbol, (ty, value));
        ty != Type::Error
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
        self.receivers_of(stmt, ty);
        let constants: Vec<(Type, ExprId)> = self.classes.by_statement[&stmt]
            .constants
            .values()
            .copied()
            .collect();
        for (ty, value) in constants {
            let mut body = Body::of_module();
            let tree = self.tree;
            self.settled(|checker| {
                checker.expect(&mut body, value, ty, |described| {
                    (tree.expr_span(value), format!("the field is {described}"))
                })
            });
        }
        // objects #classes
        self.first_values(stmt, class, object);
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
            let (Start::Value(value), Some(field)) = (value, self.objects.field(object, name))
            else {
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

    /// Reports `id`, which names a parameter of a constructor that is
    /// written as a field: the value is in the field from the first line
    /// on.
    pub(super) fn field_parameter_used(&mut self, id: ExprId, parameter: VariableId) {
        let name = self.names.variable(parameter).name;
        let text = self.tree.text(name.symbol);
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::UsedAfterMove,
                format!("`{text}` is used after it became the field `this.{text}`"),
                self.tree.expr_span(id),
                "used here".to_owned(),
            )
            .with_secondary(name.span, format!("`{text}` is written as a field here"))
            .with_help(format!("write `this.{text}`")),
        );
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

    /// The type of `new callee(args)`, the expression `id`. `expected`
    /// is the type of the place the object goes to, where that is known.
    pub(super) fn new_object(
        &mut self,
        body: &mut Body,
        id: ExprId,
        callee: ExprId,
        args: &[Argument],
        expected: Option<Type>,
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
        // objects #generics
        let ty = if class.type_params.is_empty() {
            self.declared_type(stmt, callee_span)
        } else {
            match self.generic_class_made(body, id, stmt, args, expected) {
                Some(ty) => ty,
                None => return Type::Error,
            }
        };
        let Type::Object(object) = ty else {
            for argument in args {
                self.value(body, argument.value);
            }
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
            // objects #interfaces-with-methods
            Type::Object(of) if self.interfaces.methods(of).is_some() => {
                let on = (receiver, of);
                return Some(self.interface_method_call(body, id, on, name, args, used));
            }
            Type::Object(of) => self.classes.of(of)?,
            // The object has the error. A function written as an
            // argument takes what the method would give it, which is
            // unknown, and has no error of its own for that.
            Type::Error => {
                for argument in args {
                    if let Expr::Function(function) = self.tree.expr(argument.value) {
                        let params = self.tree.function(*function).params.len();
                        self.contextual.insert(*function, vec![Type::Error; params]);
                    }
                    self.value(body, argument.value);
                }
                return Some(Type::Error);
            }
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
            // types #arrays-map-and-set
            let diagnostic = match (self.collection_of(receiver), text) {
                (Some(("Map", _)), "entries") => diagnostic.with_help(
                    "a `Map` is gone through itself, with a name for the key and one for the \
                     value: `for (const [key, value] of map)`"
                        .to_owned(),
                ),
                (Some(("Set", _)), "entries" | "keys") => diagnostic.with_help(
                    "a `Set` is gone through itself, as in `for (const value of set)`, and \
                     `values()` gives a view of what it holds"
                        .to_owned(),
                ),
                _ => diagnostic,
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
        // types #arrays-map-and-set
        let gives_keys = match self.collection_of(receiver) {
            Some(("Map", _)) => self.tree.text(name.symbol) == "keys",
            Some(("Set", _)) => self.tree.text(name.symbol) == "values",
            _ => false,
        };
        if gives_keys {
            self.key_views.insert(id);
        }
        // The function is handed each key where the collection keeps it.
        let key_at = match self.collection_of(receiver) {
            Some(("Map", _)) => 1,
            _ => 0,
        };
        let passed = args.first().map(|argument| argument.value);
        let taker = passed.and_then(|passed| self.names.function_passed(self.tree, passed));
        if let (Some(passed), Some(taker), true) = (
            passed,
            taker,
            self.collection_of(receiver).is_some() && self.tree.text(name.symbol) == "forEach",
        ) {
            self.key_takers.push((passed, taker, key_at));
        }
        let call = Call {
            span: self.tree.expr_span(id),
            callee_span: name.span,
            function,
            id,
            used,
        };
        Some(self.call_function(body, call, args))
    }

    /// The type of `object.name`, the expression `id`, where `object` is
    /// an object of a class with a getter of that name: what the getter
    /// returns. `None` when it has none.
    pub(super) fn getter_read(
        &mut self,
        body: &mut Body,
        id: ExprId,
        receiver: Type,
        name: Name,
    ) -> Option<Type> {
        let Type::Object(of) = self.resolve(receiver) else {
            return None;
        };
        let class = self.classes.of(of)?;
        let getter = *self.classes.by_statement[&class]
            .getters
            .get(&name.symbol)?;
        if self.classes.by_statement[&class]
            .private
            .contains(&name.symbol)
        {
            self.private_used(body, class, name, "getter");
        }
        self.methods_called.insert(id, getter);
        let Some(result) = self.result(getter) else {
            return Some(self.result_type_needed(name.span, getter));
        };
        self.lent(body, id, getter, &[]);
        // ownership #3
        if let Some(Some(_)) = self.borrowed_results.get(&getter) {
            return Some(self.unbuilt(name.span, "a getter that returns a borrow"));
        }
        Some(result)
    }

    /// The type of the value that `target`, which is `object.name`, is
    /// given, where `object` is an object of a class with a setter of
    /// that name: what the setter takes. `None` when the class has no
    /// getter or setter of that name.
    pub(super) fn setter_target(
        &mut self,
        body: &Body,
        target: ExprId,
        receiver: Type,
        name: Name,
    ) -> Option<Type> {
        let Type::Object(of) = self.resolve(receiver) else {
            return None;
        };
        let class = self.classes.of(of)?;
        let known = &self.classes.by_statement[&class];
        let Some(&setter) = known.setters.get(&name.symbol) else {
            known.getters.get(&name.symbol)?;
            let text = self.tree.text(name.symbol);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::ReadonlyField,
                format!("`{text}` has a getter and no setter, and cannot be given a value"),
                name.span,
                "changed here".to_owned(),
            ));
            return Some(Type::Error);
        };
        if known.private.contains(&name.symbol) {
            self.private_used(body, class, name, "setter");
        }
        self.methods_called.insert(target, setter);
        let params = self.signature(setter).params.clone()?;
        Some(params.first().copied().unwrap_or(Type::Error))
    }

    /// The setter that giving `target` a value runs, when it runs one.
    pub(super) fn setter_of(&self, target: ExprId) -> Option<FunctionId> {
        let method = self.methods_called.get(&target).copied()?;
        (self.tree.function(method).kind == FunctionKind::Setter).then_some(method)
    }

    /// The type of `object.name`, the expression `id`, where `object`
    /// names a class: the `static` field of that name. `None` when
    /// `object` names no class.
    pub(super) fn static_member(
        &mut self,
        body: &Body,
        id: ExprId,
        object: ExprId,
        name: Name,
    ) -> Option<Type> {
        let Some(Definition::Item(stmt)) = self.names.definition(object) else {
            return None;
        };
        let Stmt::Item(item) = self.tree.stmt(stmt) else {
            return None;
        };
        let ItemKind::Class(class) = &item.kind else {
            return None;
        };
        self.declared_type(stmt, self.tree.expr_span(object));
        let known = self.classes.by_statement.get(&stmt)?;
        let text = self.tree.text(name.symbol);
        let class_name = self.tree.text(class.name.symbol);
        let Some(&(ty, value)) = known.constants.get(&name.symbol) else {
            let what = match self.names.static_method(stmt, name.symbol) {
                Some(_) => {
                    return Some(self.unbuilt(name.span, "a `static` method used as a value"));
                }
                None => format!("`{class_name}` has no `static` field `{text}`"),
            };
            self.diagnostics.push(Diagnostic::new(
                ErrorName::UnknownMember,
                what,
                name.span,
                format!("not a `static` field of `{class_name}`"),
            ));
            return Some(Type::Error);
        };
        if known.private.contains(&name.symbol) {
            self.private_used(body, stmt, name, "field");
        }
        self.static_values.insert(id, value);
        Some(ty)
    }

    /// The type of `value instanceof class`, the expression `id`: whether
    /// the value is an object of the class that `class` names.
    pub(super) fn instance_of(
        &mut self,
        body: &mut Body,
        id: ExprId,
        value: ExprId,
        class: ExprId,
    ) -> Type {
        let found = self.value(body, value);
        let class_span = self.tree.expr_span(class);
        let asked = match self.names.definition(class) {
            Some(Definition::Item(stmt)) if self.is_class(class) => {
                self.declared_type(stmt, class_span)
            }
            Some(_) => {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::TypeMismatch,
                    "`instanceof` asks whether a value is an object of a class, and this is no \
                     class"
                        .to_owned(),
                    class_span,
                    "not the name of a class".to_owned(),
                ));
                Type::Error
            }
            None => Type::Error,
        };
        let found = self.resolve(found);
        let holds = match found {
            Type::Union(union) => self.unions.members(union).contains(&asked),
            _ => found == asked,
        };
        if asked == Type::Error || found == Type::Error {
            return Type::Boolean;
        }
        if let Type::Optional(_) = found {
            let span = self.tree.expr_span(value);
            return self.unbuilt(span, "`instanceof` on a value that may be `null`");
        }
        if !holds {
            let (found, asked) = (self.described(found), self.described(asked));
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("{found} is never {asked}"),
                self.tree.expr_span(value),
                format!("this is {found}"),
            ));
            return Type::Boolean;
        }
        self.instance_checks.insert(id, asked);
        Type::Boolean
    }

    /// Whether `id` is the name of a class.
    pub(super) fn is_class(&self, id: ExprId) -> bool {
        let Some(Definition::Item(stmt)) = self.names.definition(id) else {
            return false;
        };
        match self.tree.stmt(stmt) {
            Stmt::Item(item) => matches!(item.kind, ItemKind::Class(_)),
            _ => false,
        }
    }

    /// Reports the call of the `static` method `function` by `name` on
    /// the class `object` names, outside the class, when it is private.
    pub(super) fn static_method_called(&mut self, body: &Body, object: ExprId, name: Name) {
        let Some(Definition::Item(stmt)) = self.names.definition(object) else {
            return;
        };
        self.declared_type(stmt, self.tree.expr_span(object));
        let is_private = self
            .classes
            .by_statement
            .get(&stmt)
            .is_some_and(|known| known.private.contains(&name.symbol));
        if is_private {
            self.private_used(body, stmt, name, "method");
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
