//! Interfaces with methods: what one asks of a class, and whether a class
//! written to implement one has it.
// objects #interfaces-with-methods

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::names::TypeDefinition;
use crate::source::Span;
use crate::syntax::{FunctionId, Name, Pattern, Placed, StmtId, TypeId, TypeMember};

use super::checker::Checker;
use super::ty::{Object, Type};

/// The interfaces of a program that have methods, by the type each
/// declares: the methods it asks for, in the order they are written.
#[derive(Debug, Default)]
pub struct Interfaces {
    by_object: HashMap<Object, Vec<(Name, FunctionId)>>,
}

impl Interfaces {
    /// The methods that the interface whose type is `object` asks for,
    /// when it is the type of an interface with methods.
    pub(super) fn methods(&self, object: Object) -> Option<&[(Name, FunctionId)]> {
        self.by_object.get(&object).map(Vec::as_slice)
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
    /// The type that an interface with methods declares: a type of its
    /// own, which a class has by having what it asks for.
    pub(super) fn interface_type(&mut self, name: Name, members: &[Placed<TypeMember>]) -> Type {
        let mut methods = Vec::new();
        let Some((fields, _)) = self.fields_written(members, Some(&mut methods)) else {
            return Type::Error;
        };
        let object = self.objects.declare(fields, name.symbol);
        self.interfaces.by_object.insert(object, methods);
        Type::Object(object)
    }

    /// Whether the type is that of an interface with methods.
    pub(super) fn is_interface(&self, ty: Type) -> bool {
        matches!(ty, Type::Object(object) if self.interfaces.methods(object).is_some())
    }

    /// Notes that the class `class` is written to implement what `named`
    /// names. Whether it does is checked once every class is known.
    pub(super) fn implements(&mut self, class: StmtId, named: TypeId) {
        let span = self.tree.type_span(named);
        let Some(TypeDefinition::Item(stmt)) = self.names.type_definition(named) else {
            // A name that is not declared has its own error.
            if self.names.type_definition(named).is_some() {
                self.not_an_interface(span);
            }
            return;
        };
        let asked = self.declared_type(stmt, span);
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
            "a class implements an interface, and this is another type".to_owned(),
            span,
            "not an interface".to_owned(),
        ));
    }

    /// Checks each class that is written to implement an interface: it
    /// has every field and every method the interface asks for, with the
    /// same types.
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
        let (Some(takes), Some(wanted)) = (
            self.signature(by).params.clone(),
            self.signature(asked).params.clone(),
        ) else {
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
            let wanted = self.result(asked).unwrap_or(Type::Void);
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
