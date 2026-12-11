//! What name resolution found.

use std::collections::{HashMap, HashSet};

use crate::diagnostic::Diagnostic;
use crate::source::Span;
use crate::syntax::{
    Argument, ClassMember, Expr, ExprId, FunctionBody, FunctionId, FunctionKind, ItemKind, Name,
    PatternId, PropertyName, Stmt, StmtId, Symbol, Tree, TypeId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

/// What a module of the library exports under one name: the value and
/// the type the name stands for.
pub(super) type Exported = (Option<Definition>, Option<TypeDefinition>);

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

/// How a call waits for several tasks at once.
// concurrency #starting-tasks
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Together {
    /// `Promise.all`: for every task, or for the first that fails.
    All,
    /// `Promise.allSettled`: for every task.
    AllSettled,
    /// `Promise.race`: for the first task that is done.
    Race,
    /// `timeout`: for one task, or for a time to pass.
    Timeout,
}

/// The tasks that an `await` waits for through the `map` of an array.
// concurrency #A
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TasksOfMap {
    /// The array whose `map` is called.
    pub mapped: ExprId,
    /// The function `map` calls for each element.
    pub each: FunctionId,
    /// The call that function gives, which starts a task.
    pub call: ExprId,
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
    ("Number", Global::Library),
    ("Ok", Global::Library),
    ("panic", Global::Library),
    ("Pool", Global::Library),
    ("Promise", Global::Library),
    ("Set", Global::Library),
    ("Shared", Global::Library),
    ("String", Global::Library),
    ("Symbol", Global::Library),
    ("TaskGroup", Global::Library),
    ("isolate", Global::Library),
    ("spawn", Global::Library),
];

/// What to write in place of `name`, a name that a program may reach for
/// and that Jolt does not have.
pub(super) fn written_in_place_of(name: &str) -> Option<&'static str> {
    match name {
        // types #numbers
        "parseInt" => Some(
            "`i32.parse(text)` gives an `i32?`, which is `null` where the text is not a whole \
             number: check it, or give a value to use in its place with `??`",
        ),
        // projects #the-program-entry
        "process" => Some(
            "what the system gives a program comes from `std/os`: `import { args, env, exit } \
             from \"std/os\"`, then `args()` for the arguments, `env(name)` for a variable \
             of the environment and `exit(code)` to end the program",
        ),
        "NaN" => Some(
            "the value that is no number is `Number.NaN`, and `Number.isNaN(n)` says whether \
             `n` is it",
        ),
        "Infinity" => Some(
            "the number above every other is `Number.POSITIVE_INFINITY`, and the one below \
             every other is `Number.NEGATIVE_INFINITY`",
        ),
        "parseFloat" => Some(
            "`number.parse(text)` gives a `number?`, which is `null` where the text is not a \
             number: check it, or give a value to use in its place with `??`",
        ),
        _ => None,
    }
}

/// What to import from the module `library` in place of `name`, a name
/// that a program may reach for and that the module does not have.
// projects #the-standard-library
pub(super) fn imported_in_place_of(library: &str, name: &str) -> Option<&'static str> {
    match (library, name) {
        ("std/fs", "readFile") => Some(
            "`readText(path)` gives the whole of a file as text, a `Result<string, IoError>`, \
             and waits for it: import `readText`",
        ),
        ("std/fs", "writeFile") => Some(
            "`writeText(path, text)` makes a file hold a text, gives a `Result<void, \
             IoError>`, and waits for it: import `writeText`",
        ),
        _ => None,
    }
}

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
    /// A type parameter of the function or declaration around the name:
    /// for one of a function or a class, what declares it and the number
    /// of the parameter among those that is written with.
    Parameter(Option<(Generic, usize)>),
}

/// What is written with type parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Generic {
    Function(FunctionId),
    /// A class, by the statement that declares it.
    Class(StmtId),
    /// A type alias or an interface, by the statement that declares it.
    Type(StmtId),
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
    ("Clone", GlobalType::Library),
    ("Comparable", GlobalType::Library),
    ("Equatable", GlobalType::Library),
    ("Handle", GlobalType::Library),
    ("Hashable", GlobalType::Library),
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
    ("Weak", GlobalType::Library),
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
    /// The function each `const` declared with a function in a function
    /// body is, or with the name of one.
    closures: HashMap<VariableId, FunctionId>,
    /// The functions written inside a function, in the order they are
    /// written.
    local: Vec<FunctionId>,
    /// For each of those a call takes, what the call names.
    passed_to: HashMap<FunctionId, ExprId>,
    /// For each of those a `return` gives, the function it returns from.
    returned_by: HashMap<FunctionId, FunctionId>,
    /// The `const` each closure is declared with.
    closure_names: HashMap<FunctionId, VariableId>,
    /// The methods and constructors of the classes, in the order they
    /// are written, each with the statement that declares its class and
    /// the name it is called by on the class itself when it is `static`.
    // objects #classes
    methods: Vec<(FunctionId, StmtId, Option<Symbol>)>,
    /// The variable that stands for `this` in each of them.
    receivers: HashMap<FunctionId, VariableId>,
    /// The functions of the library that are called as methods of an
    /// array, by name.
    // types #arrays-map-and-set
    array_methods: HashMap<Symbol, FunctionId>,
    /// What each module of the library, and each other file of the
    /// program, exports under a name: a value, a type, or both.
    // projects #the-standard-library, projects #modules
    exports: HashMap<(String, Symbol), Exported>,
    /// The modules of the library that the file imports from.
    // projects #the-standard-library
    imported: HashSet<&'static str>,
    /// The function `exit` of `std/os`, which ends the program.
    // projects #the-program-entry
    exit: Option<FunctionId>,
    /// The calls that start the tasks an `await` waits for through the
    /// `map` of an array.
    // concurrency #A
    lent_through_map: HashSet<ExprId>,
    /// The function `timeout` of `std/time`, which waits for a task and
    /// for a time at once.
    // projects #the-standard-library
    timeout: Option<FunctionId>,
    /// The variable that the `(e)` of each `catch` declares, by the
    /// expression the `catch` is the end of.
    // errors #catch-deal-with-it-here
    caught: HashMap<ExprId, VariableId>,
    /// The methods written `[Symbol.dispose]`, which clean an object up.
    // objects #classes
    cleanups: HashSet<FunctionId>,
    /// The functions written after a `catch` to work out what it falls
    /// back to.
    // errors #catch-deal-with-it-here
    handlers: HashSet<FunctionId>,
    /// The class each function is written in: a method of the class, or
    /// a function inside one.
    inside_class: HashMap<FunctionId, StmtId>,
    /// The variable each function is kept in where it is written: one
    /// declared with `let`.
    held_in: HashMap<FunctionId, VariableId>,
    /// The variables each function uses that are declared in a function
    /// around it.
    captures: HashMap<FunctionId, Vec<VariableId>>,
    /// Where each function first uses each of those variables: the name,
    /// or the name of a closure that uses it.
    captured_at: HashMap<(FunctionId, VariableId), ExprId>,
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

    /// The function that `variable` is, when it is a `const` declared
    /// with a function inside a function body.
    // ownership #6
    pub fn closure(&self, variable: VariableId) -> Option<FunctionId> {
        self.closures.get(&variable).copied()
    }

    /// The closure that `expr` names, when it is the name of one.
    pub fn closure_called(&self, expr: ExprId) -> Option<FunctionId> {
        match self.definition(expr)? {
            Definition::Variable(variable) => self.closure(variable),
            _ => None,
        }
    }

    /// What a message calls `function`: the name it is declared with,
    /// for a closure the name of its `const`, for a function written
    /// where a call passes it, the function that call names, and for one
    /// written where a `return` gives it, the function that returns it.
    pub fn function_name(&self, tree: &Tree, function: FunctionId) -> String {
        let closure = self.closure_names.get(&function);
        let closure = closure.map(|&variable| self.variable(variable).name);
        if let Some(name) = tree.function(function).name.or(closure) {
            return format!("`{}`", tree.text(name.symbol));
        }
        // objects #classes
        if let Some(name) = self.method_name(tree, function) {
            return name;
        }
        // errors #catch-deal-with-it-here
        if self.is_handler(function) {
            return "the handler of the `catch`".to_owned();
        }
        // ownership #6
        let taker = self.passed_to.get(&function);
        if let Some(Expr::Name(taker)) = taker.map(|&taker| tree.expr(taker)) {
            return format!("the function passed to `{}`", tree.text(*taker));
        }
        if let Some(&holder) = self.held_in.get(&function) {
            let holder = self.variable(holder).name;
            return format!("the function that `{}` holds", tree.text(holder.symbol));
        }
        let by = self.returned_by.get(&function);
        match by.and_then(|&by| tree.function(by).name) {
            Some(by) => format!("the function that `{}` returns", tree.text(by.symbol)),
            None => "the function".to_owned(),
        }
    }

    /// Where `function` is named, when it is a method or the constructor
    /// of a class: the name of the method, or the word `constructor`.
    // objects #classes
    pub fn method_span(&self, tree: &Tree, function: FunctionId) -> Option<Span> {
        let Stmt::Item(item) = tree.stmt(self.class_of(function)?) else {
            return None;
        };
        let ItemKind::Class(class) = &item.kind else {
            return None;
        };
        let mut members = class.members.iter();
        members.find_map(|member| match &member.node {
            ClassMember::Method {
                name,
                function: method,
                ..
            } if *method == function => Some(match name {
                PropertyName::Name(name) => name.span,
                PropertyName::Computed(name) if self.is_cleanup(function) => {
                    Span::new(member.place.0.start, tree.expr_span(*name).end + 1)
                }
                _ => {
                    let start = member.place.0.start;
                    Span::new(start, start + "constructor".len() as u32)
                }
            }),
            _ => None,
        })
    }

    /// What a message calls `function` where it is a method or the
    /// constructor of a class.
    // objects #classes
    fn method_name(&self, tree: &Tree, function: FunctionId) -> Option<String> {
        let Stmt::Item(item) = tree.stmt(self.class_of(function)?) else {
            return None;
        };
        let ItemKind::Class(class) = &item.kind else {
            return None;
        };
        if tree.function(function).kind == FunctionKind::Constructor {
            let class = tree.text(class.name.symbol);
            return Some(format!("the constructor of `{class}`"));
        }
        if self.is_cleanup(function) {
            let class = tree.text(class.name.symbol);
            return Some(format!("the cleanup of `{class}`"));
        }
        let mut members = class.members.iter();
        let name = members.find_map(|member| match &member.node {
            ClassMember::Method {
                name: PropertyName::Name(name),
                function: method,
                ..
            } if *method == function => Some(name),
            _ => None,
        })?;
        Some(format!("`{}`", tree.text(name.symbol)))
    }

    /// Whether `function` has a name: the one it is declared with, or
    /// that of the `const` it is a closure of.
    pub fn has_name(&self, tree: &Tree, function: FunctionId) -> bool {
        tree.function(function).name.is_some() || self.closure_names.contains_key(&function)
    }

    /// The methods and constructors of the classes of the file, in the
    /// order they are written.
    // objects #classes
    pub fn methods(&self) -> impl Iterator<Item = FunctionId> + '_ {
        self.methods.iter().map(|&(method, _, _)| method)
    }

    /// The statement that declares the class `function` is a method or
    /// the constructor of.
    // objects #classes
    pub fn class_of(&self, function: FunctionId) -> Option<StmtId> {
        let mut methods = self.methods.iter();
        methods.find_map(|&(method, class, _)| (method == function).then_some(class))
    }

    /// The `static` method named `name` of the class that `class`
    /// declares.
    // objects #classes
    pub fn static_method(&self, class: StmtId, name: Symbol) -> Option<FunctionId> {
        let mut methods = self.methods.iter();
        methods.find_map(|&(method, of, called)| {
            (of == class && called == Some(name)).then_some(method)
        })
    }

    /// Whether `function` is a method that is called on an object, or a
    /// constructor: `this` stands for the object in it.
    // objects #classes
    pub fn has_receiver(&self, function: FunctionId) -> bool {
        let mut methods = self.methods.iter();
        methods.any(|&(method, _, called)| method == function && called.is_none())
    }

    /// The statement that declares the class `function` is written in,
    /// as a method of it or inside one.
    // objects #classes
    pub fn class_around(&self, function: FunctionId) -> Option<StmtId> {
        self.inside_class.get(&function).copied()
    }

    /// Whether the file imports from the module of the library named
    /// `library`.
    // projects #the-standard-library
    pub fn imports(&self, library: &str) -> bool {
        self.imported.contains(library)
    }

    /// The function of the library that a call of the method `name` on an
    /// array runs.
    // types #arrays-map-and-set
    pub fn array_method(&self, name: Symbol) -> Option<FunctionId> {
        self.array_methods.get(&name).copied()
    }

    /// The function of the library whose name is `name`, when it is one
    /// that runs as a method of an array.
    // types #a-part-of-an-array-is-a-view
    pub fn array_method_called(&self, tree: &Tree, name: &str) -> Option<FunctionId> {
        let mut methods = self.array_methods.iter();
        let found = methods.find(|&(&symbol, _)| tree.text(symbol) == name);
        found.map(|(_, &function)| function)
    }

    /// The variable that stands for `this` in `function`, when it is a
    /// method or a constructor.
    // objects #classes
    pub fn receiver(&self, function: FunctionId) -> Option<VariableId> {
        self.receivers.get(&function).copied()
    }

    /// The variable that stands for `this` in `function`, a method, with
    /// the number it has as a parameter: it comes after the written
    /// ones. A constructor makes its object and is passed none.
    // objects #classes
    pub fn receiver_parameter(
        &self,
        tree: &Tree,
        function: FunctionId,
    ) -> Option<(usize, VariableId)> {
        let written = tree.function(function);
        let this = self.receiver(function)?;
        (written.kind != FunctionKind::Constructor).then_some((written.params.len(), this))
    }

    /// The constructor of the class that `class` declares, when it has
    /// one.
    // objects #classes
    pub fn constructor(&self, tree: &Tree, class: StmtId) -> Option<FunctionId> {
        let mut methods = self.methods.iter();
        methods.find_map(|&(method, of, _)| {
            let is_constructor = tree.function(method).kind == FunctionKind::Constructor;
            (of == class && is_constructor).then_some(method)
        })
    }

    /// The function of the file that a call of `expr` runs: one declared
    /// with `function`, or a closure.
    pub fn function_called(&self, expr: ExprId) -> Option<FunctionId> {
        match self.definition(expr)? {
            Definition::Function(function) => Some(function),
            Definition::Variable(variable) => self.closure(variable),
            _ => None,
        }
    }

    /// The function of the file that `expr` is, where a call passes it or
    /// a `return` gives it: a function written there, the name of a
    /// closure or the name of a declared function.
    // ownership #6
    pub fn function_passed(&self, tree: &Tree, expr: ExprId) -> Option<FunctionId> {
        match tree.expr(expr) {
            Expr::Function(function) => Some(*function),
            _ => self.function_called(expr),
        }
    }

    /// The variable that the `(e)` of the `catch` that ends the
    /// expression `catch` declares, when it declares one.
    // errors #catch-deal-with-it-here
    pub fn caught(&self, catch: ExprId) -> Option<VariableId> {
        self.caught.get(&catch).copied()
    }

    /// Whether `function` is a method written `[Symbol.dispose]`: the
    /// cleanup of its class, which runs when an object of it is done with.
    // objects #classes
    pub fn is_cleanup(&self, function: FunctionId) -> bool {
        self.cleanups.contains(&function)
    }

    /// Whether `id` is `Symbol.dispose`, the name a cleanup is written
    /// with.
    // objects #classes
    pub fn names_cleanup(&self, tree: &Tree, id: ExprId) -> bool {
        let Expr::Member { object, name, .. } = tree.expr(id) else {
            return false;
        };
        let is_library = self.definition(*object) == Some(Definition::Global(Global::Library));
        let is_symbol =
            matches!(tree.expr(*object), Expr::Name(name) if tree.text(*name) == "Symbol");
        is_library && is_symbol && tree.text(name.symbol) == "dispose"
    }

    /// Whether `function` is written after a `catch`, which calls it with
    /// the error to get the value it falls back to.
    // errors #catch-deal-with-it-here
    pub fn is_handler(&self, function: FunctionId) -> bool {
        self.handlers.contains(&function)
    }

    /// The name of the library function that `callee`, which a call
    /// names, is: `Ok`, `Err`, `panic` and the like.
    pub fn library_called<'a>(&self, tree: &'a Tree, callee: ExprId) -> Option<&'a str> {
        let is_library = self.definition(callee) == Some(Definition::Global(Global::Library));
        match tree.expr(callee) {
            Expr::Name(name) if is_library => Some(tree.text(*name)),
            _ => None,
        }
    }

    /// The name of the library's `object` and the member `name` of it,
    /// where `id` is written `object.name`, as in `Number.isNaN`.
    pub fn library_member<'a>(&self, tree: &'a Tree, id: ExprId) -> Option<(&'a str, Name)> {
        let Expr::Member { object, name, .. } = tree.expr(id) else {
            return None;
        };
        let is_library = self.definition(*object) == Some(Definition::Global(Global::Library));
        match tree.expr(*object) {
            Expr::Name(object) if is_library => Some((tree.text(*object), *name)),
            _ => None,
        }
    }

    /// Whether `id` is a call that ends the program, so that nothing
    /// written after it runs: `panic`, or `exit` from `std/os`.
    // projects #the-program-entry
    pub fn stops_program(&self, tree: &Tree, id: ExprId) -> bool {
        let Expr::Call { callee, .. } = tree.expr(id) else {
            return false;
        };
        self.exits_program(*callee) || self.is_panic(tree, id)
    }

    /// Whether a call that names `callee` is a call of `exit` from
    /// `std/os`, under whatever name the file imports it.
    // projects #the-program-entry
    pub fn exits_program(&self, callee: ExprId) -> bool {
        self.exit.is_some() && self.function_called(callee) == self.exit
    }

    /// Whether `id` is a call of `panic`, which stops the program.
    // errors #errors-and-bugs-are-different-things
    pub fn is_panic(&self, tree: &Tree, id: ExprId) -> bool {
        let Expr::Call { callee, .. } = tree.expr(id) else {
            return false;
        };
        self.library_called(tree, *callee) == Some("panic")
    }

    /// Whether `callee`, which a call names, is `spawn`, which starts a
    /// task with the function it is passed.
    // concurrency #starting-tasks
    pub fn is_spawn(&self, tree: &Tree, callee: ExprId) -> bool {
        let is_library = self.definition(callee) == Some(Definition::Global(Global::Library));
        is_library && matches!(tree.expr(callee), Expr::Name(name) if tree.text(*name) == "spawn")
    }

    /// How a call that names `callee` waits for several tasks at once,
    /// where it names one of the functions of `Promise` that do.
    // concurrency #starting-tasks
    pub fn waits_together(&self, tree: &Tree, callee: ExprId) -> Option<Together> {
        let (object, name) = self.library_member(tree, callee)?;
        match (object, tree.text(name.symbol)) {
            ("Promise", "all") => Some(Together::All),
            ("Promise", "allSettled") => Some(Together::AllSettled),
            ("Promise", "race") => Some(Together::Race),
            _ => None,
        }
    }

    /// The promises that a call of `callee` with `args` waits for at
    /// once, each where it is written in the call, and how it waits for
    /// them: the elements of the array a function of `Promise` is passed,
    /// or the promise `timeout` from `std/time` is passed.
    // concurrency #starting-tasks
    pub fn waited_together<'a>(
        &self,
        tree: &'a Tree,
        callee: ExprId,
        args: &'a [Argument],
    ) -> Option<(Together, &'a [Argument])> {
        if let ([_, task], true) = (args, self.is_timeout(callee)) {
            return Some((Together::Timeout, std::slice::from_ref(task)));
        }
        let together = self.waits_together(tree, callee)?;
        match args {
            [array] if !array.spread => match tree.expr(array.value) {
                Expr::Array(elements) => Some((together, elements)),
                _ => None,
            },
            _ => None,
        }
    }

    /// The tasks that `operand`, which an `await` stands before, starts
    /// through the `map` of an array: it is a call of a function of
    /// `Promise` that waits for several tasks, passed `array.map(each)`,
    /// where `each` is a function written there whose value is one call.
    /// That call starts a task for each element, and the `await` waits
    /// for all of them, so the tasks borrow what the call lends.
    // concurrency #A
    pub fn tasks_of_map(&self, tree: &Tree, operand: ExprId) -> Option<TasksOfMap> {
        let Expr::Call { callee, args, .. } = tree.expr(operand) else {
            return None;
        };
        self.waits_together(tree, *callee)?;
        let [array] = &args[..] else {
            return None;
        };
        let Expr::Call { callee, args, .. } = tree.expr(array.value) else {
            return None;
        };
        let (Expr::Member { object, name, .. }, [each]) = (tree.expr(*callee), &args[..]) else {
            return None;
        };
        let Expr::Function(each) = tree.expr(each.value) else {
            return None;
        };
        let FunctionBody::Expr(call) = tree.function(*each).body else {
            return None;
        };
        let Expr::Call {
            callee: started, ..
        } = tree.expr(call)
        else {
            return None;
        };
        let is_map = tree.text(name.symbol) == "map" && !array.spread;
        let is_plain = !tree.function(*each).is_async && !self.is_spawn(tree, *started);
        (is_map && is_plain).then_some(TasksOfMap {
            mapped: *object,
            each: *each,
            call,
        })
    }

    /// Whether `call`, a call or what one names, starts a task for each
    /// element of an array whose `map` calls the function it is the
    /// value of, where an `await` waits for those tasks: the tasks
    /// borrow what the call lends.
    // concurrency #A
    pub fn lends_through_map(&self, call: ExprId) -> bool {
        self.lent_through_map.contains(&call)
    }

    /// Whether a call that names `callee` is a call of `timeout` from
    /// `std/time`, under whatever name the file imports it.
    // projects #the-standard-library
    pub fn is_timeout(&self, callee: ExprId) -> bool {
        self.timeout.is_some() && self.function_called(callee) == self.timeout
    }

    /// The function of the file that a call of `callee` with `args`
    /// starts as a task of its own: the call names `spawn`, and is passed
    /// that function.
    // concurrency #starting-tasks
    pub fn spawned(&self, tree: &Tree, callee: ExprId, args: &[Argument]) -> Option<FunctionId> {
        let [argument] = args else {
            return None;
        };
        let function = self.function_passed(tree, argument.value)?;
        self.is_spawn(tree, callee).then_some(function)
    }

    /// Every function written inside a function, in the order they are
    /// written.
    // ownership #6
    pub fn local_functions(&self) -> Vec<FunctionId> {
        let mut functions = self.local.clone();
        functions.sort();
        functions
    }

    /// Whether `function` is written inside a function.
    pub fn is_local(&self, function: FunctionId) -> bool {
        self.local.contains(&function)
    }

    /// The variables `function` uses that are declared in a function
    /// around it, in the order it first uses them. What a closure it calls
    /// uses counts as used by it.
    // ownership #6
    pub fn captures(&self, function: FunctionId) -> &[VariableId] {
        self.captures.get(&function).map_or(&[], Vec::as_slice)
    }

    /// The variables `function` uses that are declared in a function
    /// around it, each with the number it has as a parameter of
    /// `function`: they come after the written ones.
    // ownership #6
    pub fn captured_parameters<'a>(
        &'a self,
        tree: &Tree,
        function: FunctionId,
    ) -> impl Iterator<Item = (usize, VariableId)> + 'a {
        let receiver = self.receiver_parameter(tree, function);
        let written = tree.function(function).params.len() + usize::from(receiver.is_some());
        let captures = self.captures(function).iter().enumerate();
        captures.map(move |(index, &variable)| (written + index, variable))
    }

    /// Where `function` first uses `variable`, declared in a function
    /// around it: the name, or the name of a closure that uses it.
    // ownership #6
    pub fn captured_at(&self, function: FunctionId, variable: VariableId) -> Option<ExprId> {
        self.captured_at.get(&(function, variable)).copied()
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

    pub(super) fn pass_function(&mut self, function: FunctionId, to: ExprId) {
        self.passed_to.insert(function, to);
    }

    pub(super) fn add_method(&mut self, method: FunctionId, class: StmtId, called: Option<Symbol>) {
        self.methods.push((method, class, called));
    }

    pub(super) fn catch_as(&mut self, catch: ExprId, error: VariableId) {
        self.caught.insert(catch, error);
    }

    pub(super) fn clean_up_with(&mut self, function: FunctionId) {
        self.cleanups.insert(function);
    }

    pub(super) fn handle_with(&mut self, function: FunctionId) {
        self.handlers.insert(function);
    }

    pub(super) fn write_in_class(&mut self, function: FunctionId, class: StmtId) {
        self.inside_class.insert(function, class);
    }

    pub(super) fn export(&mut self, module: &str, name: Symbol, exported: Exported) {
        self.exports.insert((module.to_owned(), name), exported);
    }

    pub(super) fn end_program_with(&mut self, exit: FunctionId) {
        self.exit = Some(exit);
    }

    pub(super) fn lend_through_map(&mut self, call: ExprId, callee: ExprId) {
        self.lent_through_map.extend([call, callee]);
    }

    pub(super) fn time_out_with(&mut self, timeout: FunctionId) {
        self.timeout = Some(timeout);
    }

    pub(super) fn exported(&self, module: &str, name: Symbol) -> Option<Exported> {
        self.exports.get(&(module.to_owned(), name)).copied()
    }

    pub(super) fn import(&mut self, library: &'static str) {
        self.imported.insert(library);
    }

    pub(super) fn add_array_method(&mut self, name: Symbol, function: FunctionId) {
        self.array_methods.insert(name, function);
    }

    pub(super) fn receive(&mut self, method: FunctionId, this: VariableId) {
        self.receivers.insert(method, this);
    }

    pub(super) fn hold_function(&mut self, variable: VariableId, function: FunctionId) {
        self.held_in.insert(function, variable);
    }

    pub(super) fn write_local(&mut self, function: FunctionId) {
        self.local.push(function);
    }

    pub(super) fn return_function(&mut self, function: FunctionId, by: FunctionId) {
        self.returned_by.insert(function, by);
    }

    pub(super) fn name_closure(&mut self, variable: VariableId, function: FunctionId) {
        self.closures.insert(variable, function);
        self.closure_names.insert(function, variable);
    }

    /// Makes `variable` a second name for `function`, which keeps the
    /// name it has.
    pub(super) fn name_function_again(&mut self, variable: VariableId, function: FunctionId) {
        self.closures.insert(variable, function);
    }

    /// Records that `function` uses `variable`, declared in a function
    /// around it, at `at`.
    pub(super) fn capture(&mut self, function: FunctionId, variable: VariableId, at: ExprId) {
        let captures = self.captures.entry(function).or_default();
        if !captures.contains(&variable) {
            captures.push(variable);
            self.captured_at.insert((function, variable), at);
        }
    }

    /// Puts what each closure uses in the place of the closure, wherever
    /// a function uses one: a closure has no value of its own to use.
    pub(super) fn use_through_closures(&mut self) {
        let functions: Vec<FunctionId> = self.captures.keys().copied().collect();
        let mut changed = true;
        while changed {
            changed = false;
            for &function in &functions {
                let mut used = Vec::new();
                for &variable in &self.captures[&function] {
                    match self.closure(variable) {
                        Some(closure) if closure == function => changed = true,
                        Some(closure) => {
                            let at = self.captured_at[&(function, variable)];
                            let through = self.captures(closure).iter();
                            used.extend(through.map(|&variable| (variable, at)));
                            changed = true;
                        }
                        None => used.push((variable, self.captured_at[&(function, variable)])),
                    }
                }
                let mut captures: Vec<VariableId> = Vec::new();
                for (variable, at) in used {
                    if !captures.contains(&variable) {
                        captures.push(variable);
                        self.captured_at.entry((function, variable)).or_insert(at);
                    }
                }
                self.captures.insert(function, captures);
            }
        }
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
