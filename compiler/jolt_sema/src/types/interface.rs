//! Interfaces with methods: what one asks of a class, and whether a class
//! written to implement one has it.
// objects #interfaces-with-methods

use std::collections::HashMap;

use crate::names::TypeDefinition;
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{
    Argument, ExprId, FunctionId, Name, Pattern, Placed, StmtId, Symbol, TypeId, TypeMember,
};

use super::checker::{Body, Checker};
use super::expression::Call;
use super::object::Field;
use super::ty::{Object, Type};

/// The interfaces of a program that have methods, by the type each
/// declares: the methods it asks for, in the order they are written.
#[derive(Debug, Default)]
pub struct Interfaces {
    by_object: HashMap<Object, Vec<(Name, FunctionId)>>,
    method_signatures: HashMap<(Object, Symbol), (Vec<Type>, Type)>,
}

impl Interfaces {
    pub(super) fn methods(&self, object: Object) -> Option<&[(Name, FunctionId)]> {
        self.by_object.get(&object).map(Vec::as_slice)
    }

    pub(super) fn method_signature(
        &self,
        object: Object,
        name: Symbol,
    ) -> Option<&(Vec<Type>, Type)> {
        self.method_signatures.get(&(object, name))
    }
}

/// A method of a class and the method of an interface it stands in for,
/// with where the interface declares that one.
#[derive(Debug, Clone, Copy)]
pub struct Implemented {
    pub by: FunctionId,
    pub asked: FunctionId,
    pub declared: Span,
}

impl Checker<'_> {
    /// The type that an interface declares: the members of the interfaces
    /// it extends, then its own. One with methods is a type of its own,
    /// which a class has by having what it asks for, and one with fields
    /// alone is the object type with those fields.
    pub(super) fn interface_type(
        &mut self,
        name: Name,
        extends: &[TypeId],
        members: &[Placed<TypeMember>],
    ) -> Type {
        let mut fields: Vec<Field> = Vec::new();
        let mut methods: Vec<(Name, FunctionId)> = Vec::new();
        let mut inherited_sigs: Vec<(Symbol, (Vec<Type>, Type))> = Vec::new();
        for &extended in extends {
            self.interface_allowed = true;
            let asked = self.written_type(extended);
            self.interface_allowed = false;
            let asked = match asked {
                Type::Object(asked) if self.classes.of(asked).is_none() => asked,
                Type::Error => return Type::Error,
                _ => {
                    self.not_an_interface(self.tree.type_span(extended));
                    return Type::Error;
                }
            };
            for field in self.objects.fields(asked).to_vec() {
                if !fields.iter().any(|known| known.name == field.name) {
                    fields.push(field);
                }
            }
            let inherited = self.interfaces.methods(asked).unwrap_or_default().to_vec();
            for (name, method) in inherited {
                if !methods.iter().any(|(known, _)| known.symbol == name.symbol) {
                    methods.push((name, method));
                    if let Some(sig) = self
                        .interfaces
                        .method_signature(asked, name.symbol)
                        .cloned()
                    {
                        inherited_sigs.push((name.symbol, sig));
                    }
                }
            }
        }
        let mut own_methods = Vec::new();
        let Some((own, start)) = self.fields_written(members, Some(&mut own_methods)) else {
            return Type::Error;
        };
        for field in own {
            match fields.iter().position(|known| known.name == field.name) {
                Some(known) => fields[known] = field,
                None => fields.push(field),
            }
        }
        let mut own_sigs: Vec<(Symbol, (Vec<Type>, Type))> = Vec::new();
        for (name, method) in own_methods {
            if !self.types_read.is_empty() {
                let func = self.tree.function(method);
                let param_ids: Vec<Option<TypeId>> = func.params.iter().map(|p| p.ty).collect();
                let result_id = func.result.as_ref().map(|r| r.ty);
                let params: Vec<Type> = param_ids
                    .into_iter()
                    .map(|ty| ty.map_or(Type::Error, |ty| self.written_type(ty)))
                    .collect();
                let result = result_id.map_or(Type::Void, |ty| self.written_type(ty));
                own_sigs.push((name.symbol, (params, result)));
            }
            match methods
                .iter()
                .position(|(known, _)| known.symbol == name.symbol)
            {
                Some(known) => methods[known] = (name, method),
                None => methods.push((name, method)),
            }
        }
        if methods.is_empty() {
            return Type::Object(self.objects.listed(fields, start));
        }
        let object = self.objects.declare(fields, name.symbol);
        self.interfaces.by_object.insert(object, methods);
        for (sym, sig) in inherited_sigs.into_iter().chain(own_sigs) {
            self.interfaces.method_signatures.insert((object, sym), sig);
        }
        Type::Object(object)
    }

    // objects #generics
    pub(super) fn extends_interface(&mut self, parameter: Object, asked: Object) {
        if let Some(methods) = self.interfaces.methods(asked) {
            let methods = methods.to_vec();
            for &(name, _) in &methods {
                if let Some(sig) = self
                    .interfaces
                    .method_signature(asked, name.symbol)
                    .cloned()
                {
                    self.interfaces
                        .method_signatures
                        .insert((parameter, name.symbol), sig);
                }
            }
            self.interfaces.by_object.insert(parameter, methods);
        }
    }

    pub(super) fn is_made_by_class(&self, object: Object) -> bool {
        self.classes.of(object).is_some()
            || self.interfaces.methods(object).is_some()
            || self.is_type_parameter(object)
    }

    pub(super) fn is_interface(&self, ty: Type) -> bool {
        matches!(ty, Type::Object(object)
            if self.interfaces.methods(object).is_some() && !self.is_type_parameter(object))
    }

    /// What the class type `class` lacks of what the interface type
    /// `interface` asks for, in words that follow the name of the class:
    /// the first field or method that is missing, private or of another
    /// type. `None` when it has everything.
    pub(super) fn lacks(&mut self, class: Object, interface: Object) -> Option<String> {
        let asks = self.type_text(Type::Object(interface));
        for field in self.objects.fields(interface).to_vec() {
            let text = self.tree.text(field.name);
            match self.objects.field(class, field.name) {
                None => return Some(format!("has no field `{text}`")),
                Some(_) if self.classes.is_private(class, field.name) => {
                    return Some(format!("keeps its field `{text}` private"));
                }
                Some(found) if self.resolve(found.ty) != self.resolve(field.ty) => {
                    return Some(format!(
                        "has {} as its field `{text}`, where `{asks}` asks for {}",
                        self.described(found.ty),
                        self.described(field.ty)
                    ));
                }
                Some(_) => {}
            }
        }
        let methods = self
            .interfaces
            .methods(interface)
            .unwrap_or_default()
            .to_vec();
        for (name, asked) in methods {
            let text = self.tree.text(name.symbol);
            // A type parameter has the methods of what it extends.
            let of_parameter = self.interfaces.methods(class).and_then(|methods| {
                let mut methods = methods.iter();
                let method = methods.find(|(known, _)| known.symbol == name.symbol);
                method.map(|&(_, by)| by)
            });
            let Some(by) = self.classes.method(class, name.symbol).or(of_parameter) else {
                return Some(if self.classes.is_private(class, name.symbol) {
                    format!("keeps its method `{text}` private")
                } else {
                    format!("has no method `{text}`")
                });
            };
            let takes = self.signature(by).params.clone();
            let (wanted, gives) = match self
                .interfaces
                .method_signature(interface, name.symbol)
                .cloned()
            {
                Some((params, result)) => (Some(params), self.resolve(result)),
                None => (
                    self.signature(asked).params.clone(),
                    self.result(asked).map_or(Type::Void, |ty| self.resolve(ty)),
                ),
            };
            let resolved = |checker: &Self, types: Option<Vec<Type>>| {
                types.map(|types| {
                    types
                        .into_iter()
                        .map(|ty| checker.resolve(ty))
                        .collect::<Vec<_>>()
                })
            };
            let returns = self.result(by).map(|ty| self.resolve(ty));
            if resolved(self, takes) != resolved(self, wanted)
                || returns.is_some_and(|ty| ty != gives)
            {
                return Some(format!(
                    "has a method `{text}` of another type than `{asks}` asks for"
                ));
            }
        }
        None
    }

    pub(super) fn fits_interface(&mut self, found: Object, expected: Object) -> bool {
        self.interfaces.methods(expected).is_some()
            && self.classes.of(found).is_some()
            && self.lacks(found, expected).is_none()
    }

    pub(super) fn with_what_lacks(
        &mut self,
        diagnostic: Diagnostic,
        found: Type,
        expected: Type,
    ) -> Diagnostic {
        let (Type::Object(class), Type::Object(interface)) = (found, expected) else {
            return diagnostic;
        };
        if self.interfaces.methods(interface).is_none() || self.classes.of(class).is_none() {
            return diagnostic;
        }
        match self.lacks(class, interface) {
            Some(lacks) => {
                let of = self.type_text(found);
                diagnostic.with_help(format!("`{of}` {lacks}"))
            }
            None => diagnostic,
        }
    }

    /// The copy of `function` that a call which names `callee` runs,
    /// when `function` is compiled as its copies: the one for the types
    /// the call uses it with. Those are `bound`, the types its type
    /// parameters stand for in the call, and the classes of the objects
    /// passed where it takes any class that an interface fits. Where the
    /// copy is not made yet, it is noted as wanted, and `function` itself
    /// is given.
    pub(super) fn copy_called(
        &mut self,
        callee: ExprId,
        function: FunctionId,
        args: &[Argument],
        params: &[Type],
        bound: &[(Object, Type)],
    ) -> FunctionId {
        let mut types: Vec<Type> = bound.iter().map(|&(_, to)| to).collect();
        let mut specialized_args: Vec<ExprId> = Vec::new();
        for (index, &param) in params.iter().enumerate() {
            let Type::Object(asked) = self.resolve(param) else {
                continue;
            };
            if self.interfaces.methods(asked).is_none() || self.is_type_parameter(asked) {
                continue;
            }
            let Some(argument) = args.get(index) else {
                return function;
            };
            let passed = self.exprs.get(&argument.value);
            // An object of any class the interface fits is passed on by
            // a function that is copied for each of them, and a class
            // that lacks what the interface asks for is reported where
            // it is passed.
            let Some(Type::Object(passed)) = passed.map(|&passed| self.resolve(passed)) else {
                return function;
            };
            if passed == asked {
                self.dynamic_interface_functions.insert(function);
                return function;
            }
            if self.classes.of(passed).is_none() || self.lacks(passed, asked).is_some() {
                return function;
            }
            self.implemented_by(passed, asked);
            types.push(Type::Object(passed));
            specialized_args.push(argument.value);
        }
        // A copy is made for types that are known in full.
        let known = |ty: &Type| *ty != Type::Error && !self.mentions_type_parameter(*ty);
        if types.is_empty() || !types.iter().all(known) {
            return function;
        }
        let texts: Vec<String> = types.iter().map(|&ty| self.type_text(ty)).collect();
        let texts = texts.join(", ");
        match self.tree.instance_for(function, &texts) {
            Some(copy) => {
                for arg_expr in specialized_args {
                    self.conversions.remove(&arg_expr);
                }
                self.bound.insert(copy, types);
                self.methods_called.insert(callee, copy);
                copy
            }
            None => {
                self.instances_wanted.push((function, texts));
                function
            }
        }
    }

    pub(super) fn implemented_by(&mut self, class: Object, interface: Object) {
        let methods = self
            .interfaces
            .methods(interface)
            .unwrap_or_default()
            .to_vec();
        for (name, asked) in methods {
            let Some(by) = self.classes.method(class, name.symbol) else {
                continue;
            };
            let known = self
                .implemented
                .iter()
                .any(|known| known.by == by && known.asked == asked);
            if !known {
                self.implemented.push(Implemented {
                    by,
                    asked,
                    declared: name.span,
                });
            }
        }
    }

    pub(super) fn interface_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (receiver, interface): (Type, Object),
        name: Name,
        args: &[Argument],
        used: bool,
    ) -> Type {
        let methods = self.interfaces.methods(interface).unwrap_or_default();
        let method = methods
            .iter()
            .find(|(known, _)| known.symbol == name.symbol);
        let Some(&(_, function)) = method else {
            let text = self.tree.text(name.symbol);
            let described = self.described(receiver);
            let diagnostic = match self.objects.field(interface, name.symbol) {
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
            return Type::Error;
        };
        if let Some((params, result)) = self
            .interfaces
            .method_signature(interface, name.symbol)
            .cloned()
        {
            self.library_arguments(body, id, name, &params, 0, args);
            return result;
        }
        let call = Call {
            span: self.tree.expr_span(id),
            callee_span: name.span,
            function,
            id,
            used,
        };
        self.call_function(body, call, args)
    }

    pub(super) fn implements(&mut self, class: StmtId, named: TypeId) {
        let span = self.tree.type_span(named);
        let Some(TypeDefinition::Item(_)) = self.names.type_definition(named) else {
            // A name that is not declared has its own error.
            if self.names.type_definition(named).is_some() {
                self.not_an_interface(span);
            }
            return;
        };
        let asked = self.written_type(named);
        match asked {
            Type::Object(interface) if self.classes.of(interface).is_none() => {
                self.to_implement.push((class, interface, span));
            }
            Type::Error => {}
            _ => self.not_an_interface(span),
        }
    }

    fn not_an_interface(&mut self, span: Span) {
        self.diagnostics.push(Diagnostic::new(
            ErrorName::TypeMismatch,
            "an interface is named here, and this is another type".to_owned(),
            span,
            "not an interface".to_owned(),
        ));
    }

    pub(super) fn implements_checked(&mut self) {
        for (class, interface, named) in std::mem::take(&mut self.to_implement) {
            let Some(Type::Object(object)) = self.declared.get(&class).copied().flatten() else {
                continue;
            };
            self.fields_implemented(object, interface, named);
            let asked = self
                .interfaces
                .methods(interface)
                .unwrap_or_default()
                .to_vec();
            for (name, asked) in asked {
                self.method_implemented(object, interface, (name, asked), named);
            }
        }
    }

    fn fields_implemented(&mut self, class: Object, interface: Object, named: Span) {
        let of = format!("`{}`", self.type_text(Type::Object(class)));
        let asks = self.type_text(Type::Object(interface));
        for field in self.objects.fields(interface).to_vec() {
            let text = self.tree.text(field.name);
            let found = self.objects.field(class, field.name);
            let wrong = match found {
                None => Some(format!("has no field `{text}`")),
                Some(_) if self.classes.is_private(class, field.name) => {
                    Some(format!("keeps its field `{text}` private"))
                }
                Some(found) if self.resolve(found.ty) != self.resolve(field.ty) => Some(format!(
                    "has {} as its field `{text}`, where `{asks}` asks for {}",
                    self.described(found.ty),
                    self.described(field.ty)
                )),
                Some(_) => None,
            };
            if let Some(wrong) = wrong {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::NotImplemented,
                    format!("{of} is written to implement `{asks}`, and {wrong}"),
                    named,
                    format!("`{asks}` asks for the field `{text}`"),
                ));
            }
        }
    }

    fn method_implemented(
        &mut self,
        class: Object,
        interface: Object,
        (name, asked): (Name, FunctionId),
        named: Span,
    ) {
        let of = format!("`{}`", self.type_text(Type::Object(class)));
        let asks = self.type_text(Type::Object(interface));
        let text = self.tree.text(name.symbol);
        let declared = (name.span, format!("`{asks}` declares `{text}` here"));
        let Some(by) = self.classes.method(class, name.symbol) else {
            let wrong = if self.classes.is_private(class, name.symbol) {
                format!("keeps its method `{text}` private")
            } else {
                format!("has no method `{text}`")
            };
            let diagnostic = Diagnostic::new(
                ErrorName::NotImplemented,
                format!("{of} is written to implement `{asks}`, and {wrong}"),
                named,
                format!("`{asks}` asks for the method `{text}`"),
            );
            self.diagnostics
                .push(diagnostic.with_secondary(declared.0, declared.1));
            return;
        };
        let declared_at = name.span;
        self.implemented.push(Implemented {
            by,
            asked,
            declared: declared_at,
        });
        let (wanted, wanted_result) = match self
            .interfaces
            .method_signature(interface, name.symbol)
            .cloned()
        {
            Some((params, result)) => (Some(params), Some(result)),
            None => (self.signature(asked).params.clone(), self.result(asked)),
        };
        let (Some(takes), Some(wanted)) = (self.signature(by).params.clone(), wanted) else {
            return;
        };
        let place = self.function_span(by);
        let wrong = if takes.len() != wanted.len() {
            let count = |count: usize| match count {
                0 => "nothing".to_owned(),
                1 => "1 value".to_owned(),
                count => format!("{count} values"),
            };
            Some(format!(
                "takes {}, and `{asks}` says it takes {}",
                count(takes.len()),
                count(wanted.len())
            ))
        } else {
            let mut pairs = takes.iter().zip(&wanted).enumerate();
            let differs =
                pairs.find(|&(_, (&takes, &wanted))| self.resolve(takes) != self.resolve(wanted));
            differs.map(|(index, (&takes, &wanted))| {
                let written = self.tree.function(by).params[index].pattern;
                let written = match self.tree.pattern(written) {
                    Pattern::Name(name) => format!("`{}`", self.tree.text(name.symbol)),
                    _ => format!("its parameter {}", index + 1),
                };
                format!(
                    "takes {} as {written}, and `{asks}` says {}",
                    self.described(takes),
                    self.described(wanted)
                )
            })
        };
        let wrong = wrong.or_else(|| {
            let returns = self.result(by)?;
            let wanted = wanted_result.unwrap_or(Type::Void);
            let (returns, wanted) = (self.resolve(returns), self.resolve(wanted));
            (returns != wanted && returns != Type::Error && wanted != Type::Error).then(|| {
                let describe = |ty| match ty {
                    Type::Void => "nothing".to_owned(),
                    ty => self.described(ty),
                };
                format!(
                    "returns {}, and `{asks}` says it returns {}",
                    describe(returns),
                    describe(wanted)
                )
            })
        });
        if let Some(wrong) = wrong {
            let diagnostic = Diagnostic::new(
                ErrorName::NotImplemented,
                format!("`{text}` of {of} {wrong}"),
                place,
                format!("not what `{asks}` asks for"),
            );
            self.diagnostics
                .push(diagnostic.with_secondary(declared.0, declared.1));
        }
    }
}
