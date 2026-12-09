//! What name resolution found.

use std::collections::HashMap;

use crate::diagnostic::Diagnostic;
use crate::syntax::{ExprId, FunctionId, Name, PatternId, StmtId, TypeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VariableId(u32);

/// A `const`, a `let`, a parameter or any other name a pattern binds, or
/// the result of a call of a function, which is given the function's name
/// so that its place can be followed as a variable's is.
#[derive(Debug, Clone, Copy)]
pub struct Variable {
    pub name: Name,
    pub is_const: bool,
    /// Whether this is the result of a call and not a name the program
    /// declares.
    pub is_result: bool,
}

/// What a name in an expression refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Definition {
    Variable(VariableId),
    Function(FunctionId),
    /// A class, an enum, an enum member or an imported name: the statement
    /// that declares it.
    Item(StmtId),
    Global(Global),
}

/// A value every module can use without declaring it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Global {
    Console,
    /// A name the standard library will provide.
    Library,
}

const GLOBALS: &[(&str, Global)] = &[
    ("console", Global::Console),
    ("Box", Global::Library),
    ("Channel", Global::Library),
    ("Err", Global::Library),
    ("Map", Global::Library),
    ("Math", Global::Library),
    ("Ok", Global::Library),
    ("Pool", Global::Library),
    ("Promise", Global::Library),
    ("Set", Global::Library),
    ("Shared", Global::Library),
    ("Symbol", Global::Library),
    ("TaskGroup", Global::Library),
    ("isolate", Global::Library),
    ("process", Global::Library),
    ("spawn", Global::Library),
];

impl Global {
    pub(super) fn from_text(text: &str) -> Option<Self> {
        let entry = GLOBALS.iter().find(|(name, _)| *name == text);
        entry.map(|&(_, global)| global)
    }

    pub(super) fn names<'a>() -> impl Iterator<Item = &'a str> {
        GLOBALS.iter().map(|&(name, _)| name)
    }
}

/// What a name in a type refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeDefinition {
    Global(GlobalType),
    /// A class, an interface, a type alias, an enum or an imported name: the
    /// statement that declares it.
    Item(StmtId),
    /// A type parameter of the function or declaration around the name.
    Parameter,
}

/// A type every module can use without declaring it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalType {
    /// `number` and its other name, `f64`.
    Number,
    Boolean,
    String,
    Void,
    Never,
    /// A sized integer or `f32`.
    SizedNumber,
    /// A type the standard library will provide.
    Library,
}

const GLOBAL_TYPES: &[(&str, GlobalType)] = &[
    ("boolean", GlobalType::Boolean),
    ("f32", GlobalType::SizedNumber),
    ("f64", GlobalType::Number),
    ("i16", GlobalType::SizedNumber),
    ("i32", GlobalType::SizedNumber),
    ("i64", GlobalType::SizedNumber),
    ("i8", GlobalType::SizedNumber),
    ("isize", GlobalType::SizedNumber),
    ("never", GlobalType::Never),
    ("number", GlobalType::Number),
    ("string", GlobalType::String),
    ("u16", GlobalType::SizedNumber),
    ("u32", GlobalType::SizedNumber),
    ("u64", GlobalType::SizedNumber),
    ("u8", GlobalType::SizedNumber),
    ("usize", GlobalType::SizedNumber),
    ("void", GlobalType::Void),
    ("Box", GlobalType::Library),
    ("Channel", GlobalType::Library),
    ("Handle", GlobalType::Library),
    ("Map", GlobalType::Library),
    ("Pool", GlobalType::Library),
    ("Promise", GlobalType::Library),
    ("Ptr", GlobalType::Library),
    ("Result", GlobalType::Library),
    ("Set", GlobalType::Library),
    ("Shared", GlobalType::Library),
    ("StringPos", GlobalType::Library),
    ("TaskGroup", GlobalType::Library),
    ("View", GlobalType::Library),
];

impl GlobalType {
    pub(super) fn from_text(text: &str) -> Option<Self> {
        let entry = GLOBAL_TYPES.iter().find(|(name, _)| *name == text);
        entry.map(|&(_, global)| global)
    }

    pub(super) fn names<'a>() -> impl Iterator<Item = &'a str> {
        GLOBAL_TYPES.iter().map(|&(name, _)| name)
    }
}

/// The declaration behind every name in one file, with the errors found
/// while looking.
#[derive(Debug, Default)]
pub struct Names {
    variables: Vec<Variable>,
    uses: HashMap<ExprId, Definition>,
    type_uses: HashMap<TypeId, TypeDefinition>,
    bindings: HashMap<PatternId, VariableId>,
    results: HashMap<ExprId, VariableId>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Names {
    /// What the name written as `expr` refers to. `None` when `expr` is not
    /// a name, or when the name has no declaration it may use: that error
    /// is already in `diagnostics`.
    pub fn definition(&self, expr: ExprId) -> Option<Definition> {
        self.uses.get(&expr).copied()
    }

    /// What the name written as `ty` refers to, under the same terms as
    /// [`Names::definition`]. A name with a path, such as `fs.File`, has no
    /// answer yet.
    pub fn type_definition(&self, ty: TypeId) -> Option<TypeDefinition> {
        self.type_uses.get(&ty).copied()
    }

    /// The variable a name pattern declares.
    pub fn binding(&self, pattern: PatternId) -> Option<VariableId> {
        self.bindings.get(&pattern).copied()
    }

    /// The variable that stands for the result of the call `call`, when
    /// it calls a function of the file by its name.
    // ownership #3
    pub fn result(&self, call: ExprId) -> Option<VariableId> {
        self.results.get(&call).copied()
    }

    pub fn variable(&self, id: VariableId) -> &Variable {
        &self.variables[id.0 as usize]
    }

    pub(super) fn add_variable(&mut self, variable: Variable) -> VariableId {
        self.variables.push(variable);
        VariableId(self.variables.len() as u32 - 1)
    }

    pub(super) fn name_result(&mut self, call: ExprId, function: Name) {
        let variable = self.add_variable(Variable {
            name: function,
            is_const: true,
            is_result: true,
        });
        self.results.insert(call, variable);
    }

    pub(super) fn bind(&mut self, pattern: PatternId, variable: VariableId) {
        self.bindings.insert(pattern, variable);
    }

    pub(super) fn record(&mut self, expr: ExprId, definition: Definition) {
        self.uses.insert(expr, definition);
    }

    pub(super) fn record_type(&mut self, ty: TypeId, definition: TypeDefinition) {
        self.type_uses.insert(ty, definition);
    }
}
