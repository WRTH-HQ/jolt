//! The type a written type stands for.

use crate::names::{BuiltinType, GlobalType, TypeDefinition};
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::syntax::{self, ItemKind, Stmt, TypeId};

use super::checker::Checker;
use super::ty::{Integer, Type};

impl Checker<'_> {
    pub(super) fn written_type(&mut self, id: TypeId) -> Type {
        let span = self.tree.type_span(id);
        let what = match self.tree.ty(id) {
            syntax::Type::Error => return Type::Error,
            syntax::Type::Name { path, args } => {
                let name = match path.as_slice() {
                    [name] => *name,
                    [_, member] if self.names.type_definition(id).is_some() => *member,
                    [_, _] => return Type::Error,
                    _ => return self.unbuilt(span, "types from an imported module"),
                };
                let text = self.tree.text(name.symbol);
                let global = match self.names.type_definition(id) {
                    Some(TypeDefinition::Global(global)) => global,
                    Some(TypeDefinition::Builtin(BuiltinType::Pointer)) => {
                        return self.pointer_type(id);
                    }
                    Some(TypeDefinition::Builtin(BuiltinType::Atomic)) => {
                        return self.atomic_type(id);
                    }
                    Some(TypeDefinition::Builtin(BuiltinType::Arena)) => {
                        self.takes_no_type_arguments(text, args);
                        return Type::Arena;
                    }
                    Some(TypeDefinition::Item(stmt)) => {
                        // objects #generics
                        if let Stmt::Item(item) = self.tree.stmt(stmt)
                            && let ItemKind::Class(class) = &item.kind
                            && !class.type_params.is_empty()
                        {
                            return self.class_used_with(stmt, args, span);
                        }
                        if let Stmt::Item(item) = self.tree.stmt(stmt)
                            && let ItemKind::Interface { type_params, .. }
                            | ItemKind::TypeAlias { type_params, .. } = &item.kind
                            && !type_params.is_empty()
                        {
                            return self.type_used_with(stmt, args, span);
                        }
                        let ty = self.declared_type(stmt, span);
                        self.takes_no_type_arguments(text, args);
                        return ty;
                    }
                    // The declaration behind the name has the error.
                    Some(TypeDefinition::Parameter(Some((of, index)))) => {
                        self.takes_no_type_arguments(text, args);
                        return self.type_parameter(of, index);
                    }
                    Some(TypeDefinition::Parameter(None)) | None => return Type::Error,
                };
                let ty = match global {
                    GlobalType::Number => Type::Number,
                    GlobalType::Boolean => Type::Boolean,
                    GlobalType::String => Type::String,
                    GlobalType::Void => Type::Void,
                    GlobalType::SizedNumber => match Integer::named(text) {
                        Some(integer) => Type::Integer(integer),
                        None => Type::F32,
                    },
                    // low-level #fixed-size-arrays
                    GlobalType::Library if text == "Array" => return self.array_generic_type(id),
                    // low-level #bytes-and-views
                    GlobalType::Library if text == "Bytes" => {
                        self.array_of(Type::Integer(Integer::U8))
                    }
                    // types #strings
                    GlobalType::Library if text == "StringPos" => Type::StringPos,
                    // errors #returning-a-result
                    GlobalType::Library if text == "Result" => return self.result_type(id),
                    // types #a-part-of-an-array-is-a-view
                    GlobalType::Library if text == "View" => return self.view_type(id),
                    // concurrency #two-ways-for-tasks-to-exchange-data
                    GlobalType::Library if text == "Channel" => return self.channel_type(id),
                    GlobalType::Library if text == "Shared" => {
                        return self.shared_type(id, false);
                    }
                    GlobalType::Library if text == "Weak" => return self.shared_type(id, true),
                    // concurrency #starting-tasks
                    GlobalType::Library if text == "Promise" => return self.promise_type(id),
                    // concurrency #keeping-a-changing-set-of-tasks
                    GlobalType::Library if text == "TaskGroup" => Type::TaskGroup,
                    // errors #containing-a-bug-to-one-task
                    GlobalType::Library if text == "CrashError" => self.crash_error_type(),
                    GlobalType::Never | GlobalType::Library => {
                        return self.unbuilt(span, &format!("`{text}`"));
                    }
                };
                self.takes_no_type_arguments(text, args);
                return ty;
            }
            syntax::Type::Optional(inner) => return self.optional_type(id, *inner),
            syntax::Type::Null => "`null` as a type on its own",
            syntax::Type::String(literal) => return self.string_literal_type(span, *literal),
            syntax::Type::Bool(_) | syntax::Type::Number(_) => {
                "types that are one number or one `boolean`"
            }
            syntax::Type::Object(members) => return self.object_type(members),
            syntax::Type::Tuple(members) => return self.tuple_type(members),
            // types #arrays-map-and-set
            syntax::Type::Array(element) => return self.array_type(*element),
            syntax::Type::FixedArray { element, length } => {
                return self.fixed_array_suffix_type(id, *element, length);
            }
            syntax::Type::Union(members) => return self.union_type(span, members),
            syntax::Type::Function { .. } => return self.written_function_type(id),
        };
        self.unbuilt(span, what)
    }

    pub(super) fn takes_no_type_arguments(&mut self, name: &str, args: &[TypeId]) {
        let Some(&first) = args.first() else {
            return;
        };
        let last = args.last().copied().unwrap_or(first);
        let args_span = self.tree.type_span(first).to(self.tree.type_span(last));
        self.diagnostics.push(Diagnostic::new(
            ErrorName::TypeArguments,
            format!("`{name}` takes no type arguments"),
            args_span,
            "remove these".to_owned(),
        ));
    }
}
