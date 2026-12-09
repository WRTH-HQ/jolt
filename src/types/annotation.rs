//! The type a written type stands for.

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::names::{GlobalType, TypeDefinition};
use crate::syntax::{self, TypeId};

use super::checker::Checker;
use super::ty::{Integer, Type};

impl Checker<'_> {
    pub(super) fn written_type(&mut self, id: TypeId) -> Type {
        let span = self.tree.type_span(id);
        let what = match self.tree.ty(id) {
            syntax::Type::Error => return Type::Error,
            syntax::Type::Name { path, args } => {
                let [name] = path[..] else {
                    return self.unbuilt(span, "types from an imported module");
                };
                let text = self.tree.text(name.symbol);
                let global = match self.names.type_definition(id) {
                    Some(TypeDefinition::Global(global)) => global,
                    // The declaration behind the name has the error.
                    Some(TypeDefinition::Item(_) | TypeDefinition::Parameter) | None => {
                        return Type::Error;
                    }
                };
                let ty = match global {
                    GlobalType::Number => Type::Number,
                    GlobalType::Boolean => Type::Boolean,
                    GlobalType::String => Type::String,
                    GlobalType::Void => Type::Void,
                    GlobalType::SizedNumber => match Integer::named(text) {
                        Some(integer) => Type::Integer(integer),
                        None => return self.unbuilt(span, &format!("`{text}`")),
                    },
                    GlobalType::Never | GlobalType::Library => {
                        return self.unbuilt(span, &format!("`{text}`"));
                    }
                };
                if let Some(&first) = args.first() {
                    let last = args.last().copied().unwrap_or(first);
                    let args_span = self.tree.type_span(first).to(self.tree.type_span(last));
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::TypeArguments,
                        format!("`{text}` takes no type arguments"),
                        args_span,
                        "remove these".to_owned(),
                    ));
                }
                return ty;
            }
            syntax::Type::Null | syntax::Type::Optional(_) => "optional types",
            syntax::Type::Bool(_) | syntax::Type::Number(_) | syntax::Type::String(_) => {
                "types that are one value"
            }
            syntax::Type::Object(_) => "object types",
            syntax::Type::Tuple(_) => "tuples",
            syntax::Type::Array(_) => "arrays",
            syntax::Type::FixedArray { .. } => "fixed-size arrays",
            syntax::Type::Union(_) => "union types",
            syntax::Type::Function { .. } => "function types",
        };
        self.unbuilt(span, what)
    }
}
