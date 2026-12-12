//! The names that can be seen from one place in a file.

use std::collections::HashMap;

use jolt_syntax::source::Span;
use jolt_syntax::syntax::{Name, Symbol};

use super::table::{Definition, TypeDefinition};

#[derive(Debug, Clone, Copy)]
pub(super) struct Value {
    pub definition: Definition,
    pub span: Span,
    pub declared: bool,
}

#[derive(Debug, Default)]
struct Scope {
    values: HashMap<Symbol, Value>,
    types: HashMap<Symbol, (TypeDefinition, Span)>,
    starts_function: bool,
}

pub(super) enum Found {
    Value(Definition),
    NotYetDeclared(Span),
    Nothing,
}

#[derive(Debug, Default)]
pub(super) struct Scopes {
    scopes: Vec<Scope>,
}

impl Scopes {
    pub fn push(&mut self) {
        self.scopes.push(Scope::default());
    }

    pub fn push_function(&mut self) {
        self.scopes.push(Scope {
            starts_function: true,
            ..Scope::default()
        });
    }

    pub fn pop(&mut self) {
        self.scopes.pop();
    }

    fn innermost(&mut self) -> &mut Scope {
        self.scopes
            .last_mut()
            .expect("a scope is open during the walk")
    }

    /// Adds a value to the innermost scope. Returns where the name was
    /// declared before, when the scope already has it.
    pub fn declare(&mut self, name: Name, definition: Definition, declared: bool) -> Option<Span> {
        let values = &mut self.innermost().values;
        if let Some(earlier) = values.get(&name.symbol) {
            return Some(earlier.span);
        }
        let value = Value {
            definition,
            span: name.span,
            declared,
        };
        values.insert(name.symbol, value);
        None
    }

    /// Adds a type to the innermost scope, as [`Scopes::declare`] adds a
    /// value.
    pub fn declare_type(&mut self, name: Name, definition: TypeDefinition) -> Option<Span> {
        let types = &mut self.innermost().types;
        if let Some(&(_, earlier)) = types.get(&name.symbol) {
            return Some(earlier);
        }
        types.insert(name.symbol, (definition, name.span));
        None
    }

    pub fn mark_declared(&mut self, symbol: Symbol) {
        if let Some(value) = self.innermost().values.get_mut(&symbol) {
            value.declared = true;
        }
    }

    pub fn declared_value(&self, symbol: Symbol) -> Option<Definition> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.values.get(&symbol).map(|value| value.definition))
    }

    pub fn value(&self, symbol: Symbol) -> Found {
        let mut left_function = false;
        for (depth, scope) in self.scopes.iter().enumerate().rev() {
            if let Some(value) = scope.values.get(&symbol) {
                // A function runs after the code of the module around it,
                // so it may use what the module declares below it. Inside
                // a function, a closure is checked where it is written,
                // and uses what is declared above it.
                // ownership #6
                let is_module = depth == 0;
                return if value.declared || (left_function && is_module) {
                    Found::Value(value.definition)
                } else {
                    Found::NotYetDeclared(value.span)
                };
            }
            left_function |= scope.starts_function;
        }
        Found::Nothing
    }

    /// How many of the functions around the code declare `symbol` outside
    /// themselves: the functions that reach out for it. None for a name
    /// of the module, which every function sees.
    pub fn functions_reaching_for(&self, symbol: Symbol) -> usize {
        let mut functions = 0;
        for (depth, scope) in self.scopes.iter().enumerate().rev() {
            if scope.values.contains_key(&symbol) {
                return if depth == 0 { 0 } else { functions };
            }
            functions += usize::from(scope.starts_function);
        }
        0
    }

    pub fn ty(&self, symbol: Symbol) -> Option<TypeDefinition> {
        let scopes = self.scopes.iter().rev();
        let mut found = scopes.filter_map(|scope| scope.types.get(&symbol));
        found.next().map(|&(definition, _)| definition)
    }

    pub fn value_symbols(&self) -> impl Iterator<Item = Symbol> {
        self.scopes
            .iter()
            .flat_map(|scope| scope.values.keys().copied())
    }

    pub fn type_symbols(&self) -> impl Iterator<Item = Symbol> {
        self.scopes
            .iter()
            .flat_map(|scope| scope.types.keys().copied())
    }
}
