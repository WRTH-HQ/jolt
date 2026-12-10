//! The syntax tree of one source file.
//!
//! Nodes live in arrays inside [`Tree`] and refer to each other by index.
//! Brackets leave no node: `(a + b)` is the node for `a + b`.

mod copy;

use std::collections::HashMap;

use crate::source::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExprId(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeId(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StmtId(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PatternId(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FunctionId(u32);

/// A piece of source text kept once per tree: a name, or a literal exactly
/// as it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Symbol(u32);

/// A name where it is written. Two names are equal when their text is.
#[derive(Debug, Clone, Copy)]
pub struct Name {
    pub symbol: Symbol,
    pub span: Span,
}

impl PartialEq for Name {
    fn eq(&self, other: &Self) -> bool {
        self.symbol == other.symbol
    }
}

/// Where something is written. Places never differ when trees are compared.
#[derive(Debug, Clone, Copy)]
pub struct Place(pub Span);

impl PartialEq for Place {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

/// A node that is not in an array of its own, with where it is written.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed<T> {
    pub place: Place,
    pub node: T,
}

#[derive(Debug)]
struct Arena<T> {
    nodes: Vec<T>,
    spans: Vec<Span>,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            spans: Vec::new(),
        }
    }
}

impl<T> Arena<T> {
    fn add(&mut self, node: T, span: Span) -> u32 {
        self.nodes.push(node);
        self.spans.push(span);
        self.nodes.len() as u32 - 1
    }

    fn truncate(&mut self, length: usize) {
        self.nodes.truncate(length);
        self.spans.truncate(length);
    }
}

#[derive(Debug, Default)]
pub struct Tree {
    exprs: Arena<Expr>,
    types: Arena<Type>,
    stmts: Arena<Stmt>,
    patterns: Arena<Pattern>,
    functions: Vec<Function>,
    /// For each function that was read in one go, how much of the tree
    /// there was before its parameters and after its end: its nodes are
    /// the ones in between.
    extents: Vec<Option<(TreeLength, TreeLength)>>,
    /// The copies made of functions, each with the function it is a
    /// copy of and the declarations it is made for.
    instances: Vec<Instance>,
    /// How many functions the file had as it was read, once a copy has
    /// been added after them.
    read_functions: Option<usize>,
    /// The modules of the library, when the file was read with the
    /// library after it: the name each is imported by and where its text
    /// starts, in the order they are written. The one with no name holds
    /// the methods of the types the language has.
    libraries: Vec<(&'static str, u32)>,
    /// The other files of the program, when the file was read with them
    /// after it and before the library: the name each is imported by
    /// and where its text starts, a file after the files it imports
    /// from.
    // projects #modules
    files: Vec<(String, u32)>,
    /// For each class, how much of the tree there was before it and
    /// after its end: its nodes are the ones in between.
    class_extents: HashMap<StmtId, (TreeLength, TreeLength)>,
    /// The copies made of classes, each with the class it is a copy of
    /// and the types it is made for.
    class_instances: Vec<ClassInstance>,
    symbols: Vec<String>,
    symbol_ids: HashMap<String, Symbol>,
    comments: Vec<Span>,
    root: Vec<StmtId>,
}

/// A copy of a function that is checked and compiled for the types the
/// function is used with there.
#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    /// The function as it is written.
    pub of: FunctionId,
    /// The types the copy is for, as a message writes them: one for each
    /// type parameter of the function, then one for each parameter that
    /// takes an object of any class an interface fits.
    pub types: String,
    /// The copy.
    pub function: FunctionId,
}

/// A copy of a class that is checked and compiled for the types its type
/// parameters stand for there.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassInstance {
    /// The statement that declares the class as it is written.
    pub of: StmtId,
    /// The types the copy is for, as a message writes them.
    pub types: String,
    /// The statement that declares the copy.
    pub class: StmtId,
}

/// How much of a [`Tree`] existed at some moment, so that everything added
/// since can be dropped again.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TreeLength {
    exprs: usize,
    types: usize,
    stmts: usize,
    patterns: usize,
    functions: usize,
    symbols: usize,
}

impl Tree {
    /// Whether two trees have the same nodes in the same arrangement.
    /// Positions, comments and brackets do not count.
    pub fn same_shape(&self, other: &Tree) -> bool {
        self.exprs.nodes == other.exprs.nodes
            && self.types.nodes == other.types.nodes
            && self.stmts.nodes == other.stmts.nodes
            && self.patterns.nodes == other.patterns.nodes
            && self.functions == other.functions
            && self.symbols == other.symbols
            && self.root == other.root
    }

    pub fn expr(&self, id: ExprId) -> &Expr {
        &self.exprs.nodes[id.0 as usize]
    }

    pub fn expr_span(&self, id: ExprId) -> Span {
        self.exprs.spans[id.0 as usize]
    }

    pub fn ty(&self, id: TypeId) -> &Type {
        &self.types.nodes[id.0 as usize]
    }

    pub fn type_span(&self, id: TypeId) -> Span {
        self.types.spans[id.0 as usize]
    }

    pub fn stmt(&self, id: StmtId) -> &Stmt {
        &self.stmts.nodes[id.0 as usize]
    }

    pub fn stmt_span(&self, id: StmtId) -> Span {
        self.stmts.spans[id.0 as usize]
    }

    pub fn pattern(&self, id: PatternId) -> &Pattern {
        &self.patterns.nodes[id.0 as usize]
    }

    pub fn pattern_span(&self, id: PatternId) -> Span {
        self.patterns.spans[id.0 as usize]
    }

    pub fn function(&self, id: FunctionId) -> &Function {
        &self.functions[id.0 as usize]
    }

    pub fn text(&self, symbol: Symbol) -> &str {
        &self.symbols[symbol.0 as usize]
    }

    /// The symbol of the word `this`, which a method's receiver is named
    /// by.
    pub fn this(&self) -> Symbol {
        self.symbol_ids["this"]
    }

    /// The symbol of a field of a `Result`: `ok`, `value` or `error`.
    // errors #keeping-a-result-for-later
    pub fn result_field(&self, name: &str) -> Symbol {
        self.symbol_ids[name]
    }

    /// Notes that the file ends where the first of `libraries` starts:
    /// each is a module of the library, by its name and where its text
    /// starts.
    pub fn set_libraries(&mut self, libraries: Vec<(&'static str, u32)>) {
        self.libraries = libraries;
    }

    /// Notes the other files of the program, which are written after
    /// the file and before the library: each by the name it is imported
    /// by and where its text starts.
    // projects #modules
    pub fn set_files(&mut self, files: Vec<(String, u32)>) {
        self.files = files;
    }

    /// The name of the file of the program that is written at `offset`,
    /// where that is not the file the program starts in. `None` for a
    /// place in that file or in the library.
    // projects #modules
    pub fn file_at(&self, offset: u32) -> Option<&str> {
        if self.library_at(offset).is_some() {
            return None;
        }
        let mut files = self.files.iter().rev();
        let found = files.find(|(_, from)| offset >= *from);
        found.map(|(name, _)| name.as_str())
    }

    /// The names of the other files of the program, a file after the
    /// files it imports from.
    // projects #modules
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|(name, _)| name.as_str())
    }

    /// The name of the module of the library that is written at `offset`.
    /// `None` for a place in the file itself.
    pub fn library_at(&self, offset: u32) -> Option<&'static str> {
        let mut libraries = self.libraries.iter().rev();
        let found = libraries.find(|(_, from)| offset >= *from);
        found.map(|&(name, _)| name)
    }

    /// The names of the modules of the library.
    pub fn libraries(&self) -> impl Iterator<Item = &'static str> {
        self.libraries.iter().map(|&(name, _)| name)
    }

    /// Whether `function` is a function of the library, or a copy of one.
    pub fn is_library(&self, function: FunctionId) -> bool {
        let name = self.function(function).name;
        name.is_some_and(|name| self.library_at(name.span.start).is_some())
    }

    /// Makes a `main` of the calls of `test` written at the top of a test
    /// file, in the order they are written, so that the tests run when
    /// the program does. `end` is where the text of the file ends.
    // projects #tests
    pub fn tests_as_main(&mut self, end: u32) {
        let is_test = |tree: &Self, stmt: StmtId| {
            let Stmt::Expr(expr) = tree.stmt(stmt) else {
                return false;
            };
            let Expr::Call { callee, .. } = tree.expr(*expr) else {
                return false;
            };
            let named_test =
                matches!(tree.expr(*callee), Expr::Name(name) if tree.text(*name) == "test");
            named_test && tree.stmt_span(stmt).start < end
        };
        let root = std::mem::take(&mut self.root);
        let (tests, mut rest): (Vec<StmtId>, Vec<StmtId>) =
            root.into_iter().partition(|&stmt| is_test(self, stmt));
        let at = Span::new(end, end);
        let body = self.add_stmt(Stmt::Block(tests), at);
        let symbol = self.intern("main");
        let function = self.add_function(Function {
            kind: FunctionKind::Declaration,
            name: Some(Name { symbol, span: at }),
            is_async: false,
            type_params: Vec::new(),
            receiver: None,
            params: Vec::new(),
            result: None,
            body: FunctionBody::Block(body),
        });
        let item = Item {
            attributes: Vec::new(),
            exported: false,
            kind: ItemKind::Function {
                declared: false,
                function,
            },
        };
        rest.push(self.add_stmt(Stmt::Item(Box::new(item)), at));
        self.root = rest;
    }

    /// The statements at the top of the file, in order.
    pub fn root(&self) -> &[StmtId] {
        &self.root
    }

    /// Every comment in the file, in order.
    pub fn comments(&self) -> &[Span] {
        &self.comments
    }

    /// The name that stands for the elements of an array in the place an
    /// expression names: `users[0].name` is `users`, its elements, `name`.
    // types #arrays-map-and-set
    pub fn element(&self) -> Symbol {
        self.symbol_ids["[…]"]
    }

    /// The names that stand for the keys and for the values of a `Map`
    /// in the place a loop through it names: the two are kept apart, so
    /// a value is changed while the name of its key is in use.
    // types #arrays-map-and-set
    pub fn entry_parts(&self) -> [Symbol; 2] {
        [self.symbol_ids["[key]"], self.symbol_ids["[value]"]]
    }

    pub(crate) fn add_expr(&mut self, expr: Expr, span: Span) -> ExprId {
        ExprId(self.exprs.add(expr, span))
    }

    pub(crate) fn add_type(&mut self, ty: Type, span: Span) -> TypeId {
        TypeId(self.types.add(ty, span))
    }

    pub(crate) fn add_stmt(&mut self, stmt: Stmt, span: Span) -> StmtId {
        StmtId(self.stmts.add(stmt, span))
    }

    pub(crate) fn add_pattern(&mut self, pattern: Pattern, span: Span) -> PatternId {
        PatternId(self.patterns.add(pattern, span))
    }

    pub(crate) fn add_function(&mut self, function: Function) -> FunctionId {
        self.functions.push(function);
        self.extents.push(None);
        FunctionId(self.functions.len() as u32 - 1)
    }

    /// Adds the statement that declares a class, whose nodes are the
    /// ones added since the tree had the length `start`.
    pub(crate) fn add_class(&mut self, class: Stmt, span: Span, start: TreeLength) -> StmtId {
        let extent = (start, self.length());
        let stmt = self.add_stmt(class, span);
        self.class_extents.insert(stmt, extent);
        stmt
    }

    /// The copy of the class that `of` declares that is made for
    /// `types`, the types its type parameters stand for as a message
    /// writes them. It is made when there is none yet. `None` for a
    /// class that cannot be copied.
    pub(crate) fn class_instance(&mut self, of: StmtId, types: &str) -> Option<StmtId> {
        if let Some(made) = self.class_instance_for(of, types) {
            return Some(made);
        }
        self.read_functions.get_or_insert(self.functions.len());
        let class = self.copy_of_class(of)?;
        self.class_instances.push(ClassInstance {
            of,
            types: types.to_owned(),
            class,
        });
        Some(class)
    }

    /// The copy of the class that `of` declares that was made for
    /// `types`, when there is one.
    pub fn class_instance_for(&self, of: StmtId, types: &str) -> Option<StmtId> {
        let mut made = self.class_instances.iter();
        let made = made.find(|made| made.of == of && made.types == types)?;
        Some(made.class)
    }

    /// The copies made of classes, in the order they were made.
    pub fn class_instances(&self) -> &[ClassInstance] {
        &self.class_instances
    }

    /// The class that `class` is a copy of, when it is a copy.
    pub fn class_copied(&self, class: StmtId) -> Option<StmtId> {
        let mut made = self.class_instances.iter();
        made.find(|made| made.class == class).map(|made| made.of)
    }

    /// Adds a function whose nodes are the ones added since the tree had
    /// the length `start`.
    pub(crate) fn add_function_since(
        &mut self,
        function: Function,
        start: TreeLength,
    ) -> FunctionId {
        let extent = (start, self.length());
        let id = self.add_function(function);
        self.extents[id.0 as usize] = Some(extent);
        id
    }

    /// The copy of the function `of` that is made for `types`, the
    /// types it is used with as a message writes them. It is made when
    /// there is none yet. `None` for a function that cannot be copied.
    pub(crate) fn instance(&mut self, of: FunctionId, types: &str) -> Option<FunctionId> {
        if let Some(made) = self.instance_for(of, types) {
            return Some(made);
        }
        self.read_functions.get_or_insert(self.functions.len());
        let function = self.copy_of(of)?;
        self.instances.push(Instance {
            of,
            types: types.to_owned(),
            function,
        });
        Some(function)
    }

    /// The copy of the function `of` that was made for `types`, when
    /// there is one.
    pub fn instance_for(&self, of: FunctionId, types: &str) -> Option<FunctionId> {
        let mut made = self.instances.iter();
        let made = made.find(|made| made.of == of && made.types == types)?;
        Some(made.function)
    }

    /// Whether `function` is a copy, or is written inside one: it was
    /// added after the file was read.
    pub fn is_copy(&self, function: FunctionId) -> bool {
        self.read_functions
            .is_some_and(|read| function.0 as usize >= read)
    }

    /// The copies made of functions, in the order they were made.
    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// Whether `function` is written inside `outer`.
    pub fn is_inside(&self, function: FunctionId, outer: FunctionId) -> bool {
        let extent = self.extents.get(outer.0 as usize).copied().flatten();
        extent.is_some_and(|(start, _)| {
            (start.functions..outer.0 as usize).contains(&(function.0 as usize))
        })
    }

    pub(crate) fn intern(&mut self, text: &str) -> Symbol {
        if let Some(&symbol) = self.symbol_ids.get(text) {
            return symbol;
        }
        let symbol = Symbol(self.symbols.len() as u32);
        self.symbols.push(text.to_owned());
        self.symbol_ids.insert(text.to_owned(), symbol);
        symbol
    }

    pub(crate) fn set_root(&mut self, root: Vec<StmtId>, comments: Vec<Span>) {
        for word in ["this", "ok", "value", "error", "[…]", "[key]", "[value]"] {
            self.intern(word);
        }
        self.root = root;
        self.comments = comments;
    }

    pub(crate) fn length(&self) -> TreeLength {
        TreeLength {
            exprs: self.exprs.nodes.len(),
            types: self.types.nodes.len(),
            stmts: self.stmts.nodes.len(),
            patterns: self.patterns.nodes.len(),
            functions: self.functions.len(),
            symbols: self.symbols.len(),
        }
    }

    pub(crate) fn truncate(&mut self, length: TreeLength) {
        self.exprs.truncate(length.exprs);
        self.types.truncate(length.types);
        self.stmts.truncate(length.stmts);
        self.patterns.truncate(length.patterns);
        self.functions.truncate(length.functions);
        self.extents.truncate(length.functions);
        self.symbols.truncate(length.symbols);
        self.symbol_ids
            .retain(|_, symbol| (symbol.0 as usize) < length.symbols);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// Stands in for an expression that could not be read.
    Error,
    Name(Symbol),
    This,
    Null,
    Bool(bool),
    Number(Symbol),
    String(Symbol),
    /// `strings` has one more entry than `values`: the text around each `${}`.
    Template {
        strings: Vec<Name>,
        values: Vec<ExprId>,
    },
    Array(Vec<Argument>),
    Object(Vec<Placed<Property>>),
    Function(FunctionId),
    Unary {
        op: UnaryOp,
        operand: ExprId,
    },
    Postfix {
        op: PostfixOp,
        operand: ExprId,
    },
    Binary {
        op: BinaryOp,
        left: ExprId,
        right: ExprId,
    },
    Assign {
        op: AssignOp,
        target: ExprId,
        value: ExprId,
    },
    Conditional {
        condition: ExprId,
        then: ExprId,
        otherwise: ExprId,
    },
    As {
        value: ExprId,
        ty: TypeId,
    },
    Catch {
        call: ExprId,
        handler: CatchHandler,
    },
    Member {
        object: ExprId,
        name: Name,
        optional: bool,
    },
    Index {
        object: ExprId,
        index: ExprId,
        optional: bool,
    },
    Call {
        callee: ExprId,
        type_args: Vec<TypeId>,
        args: Vec<Argument>,
        optional: bool,
    },
    New {
        callee: ExprId,
        type_args: Vec<TypeId>,
        args: Vec<Argument>,
    },
}

/// An argument of a call or an element of an array literal.
#[derive(Debug, Clone, PartialEq)]
pub struct Argument {
    pub spread: bool,
    pub value: ExprId,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Property {
    Field {
        name: PropertyName,
        value: ExprId,
    },
    /// `{ x }`: the field `x`, given the value of the name `x`. `value` is
    /// that name as an expression.
    Shorthand {
        name: Name,
        value: ExprId,
    },
    Spread(ExprId),
    Method {
        name: PropertyName,
        function: FunctionId,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum PropertyName {
    Name(Name),
    String(Symbol),
    Number(Symbol),
    Computed(ExprId),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CatchHandler {
    /// `f() catch value`
    Fallback(ExprId),
    /// `f() catch { ... }` and `f() catch (e) { ... }`
    Block { binding: Option<Name>, body: StmtId },
    /// `f() catch (e) => ...`
    Arrow(FunctionId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Not,
    Negate,
    Plus,
    BitNot,
    Typeof,
    Increment,
    Decrement,
    Await,
    Try,
    Unsafe,
    /// `mut` in front of what makes a view: the view writes to its array.
    // types #a-part-of-an-array-is-a-view
    Mut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostfixOp {
    Increment,
    Decrement,
    /// `x!`
    NonNull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    NullishOr,
    Or,
    And,
    BitOr,
    BitXor,
    BitAnd,
    Equal,
    NotEqual,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    Instanceof,
    ShiftLeft,
    ShiftRight,
    ShiftRightUnsigned,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Power,
}

impl BinaryOp {
    /// The precedence of the comparison operators, which `as` shares.
    pub const COMPARISON: u8 = 8;

    /// How tightly the operator binds: a higher number binds tighter.
    pub fn precedence(self) -> u8 {
        match self {
            Self::NullishOr => 1,
            Self::Or => 2,
            Self::And => 3,
            Self::BitOr => 4,
            Self::BitXor => 5,
            Self::BitAnd => 6,
            Self::Equal | Self::NotEqual => 7,
            Self::Less
            | Self::Greater
            | Self::LessEqual
            | Self::GreaterEqual
            | Self::Instanceof => Self::COMPARISON,
            Self::ShiftLeft | Self::ShiftRight | Self::ShiftRightUnsigned => 9,
            Self::Add | Self::Subtract => 10,
            Self::Multiply | Self::Divide | Self::Remainder => 11,
            Self::Power => 12,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::NullishOr => "??",
            Self::Or => "||",
            Self::And => "&&",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::BitAnd => "&",
            Self::Equal => "===",
            Self::NotEqual => "!==",
            Self::Less => "<",
            Self::Greater => ">",
            Self::LessEqual => "<=",
            Self::GreaterEqual => ">=",
            Self::Instanceof => "instanceof",
            Self::ShiftLeft => "<<",
            Self::ShiftRight => ">>",
            Self::ShiftRightUnsigned => ">>>",
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Remainder => "%",
            Self::Power => "**",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    Binary(BinaryOp),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    /// Stands in for a type that could not be read.
    Error,
    /// `User`, `fs.File`, `Map<string, User>`
    Name {
        path: Vec<Name>,
        args: Vec<TypeId>,
    },
    Null,
    Bool(bool),
    Number(Symbol),
    String(Symbol),
    Object(Vec<Placed<TypeMember>>),
    Tuple(Vec<TypeId>),
    Array(TypeId),
    FixedArray {
        element: TypeId,
        length: ArrayLength,
    },
    Optional(TypeId),
    Union(Vec<TypeId>),
    Function {
        mode: Option<Mode>,
        params: Vec<Param>,
        result: ResultType,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ArrayLength {
    Number(Symbol),
    Name(Name),
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeMember {
    Field {
        readonly: bool,
        name: PropertyName,
        ty: TypeId,
    },
    Method {
        name: PropertyName,
        function: FunctionId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Mut,
    Own,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResultType {
    /// Written `ref T`: the result borrows.
    pub is_ref: bool,
    pub ty: TypeId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub kind: FunctionKind,
    pub name: Option<Name>,
    pub is_async: bool,
    pub type_params: Vec<TypeParam>,
    /// `this` written before the parameters of a method, to say with
    /// `mut` or `own` what the method does to the object it is called on.
    pub receiver: Option<Param>,
    pub params: Vec<Param>,
    pub result: Option<ResultType>,
    pub body: FunctionBody,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionKind {
    Declaration,
    Expression,
    Arrow,
    Method,
    Getter,
    Setter,
    Constructor,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FunctionBody {
    /// A signature only: `declare function` and interface methods.
    None,
    Block(StmtId),
    Expr(ExprId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeParam {
    pub name: Name,
    pub constraint: Option<TypeId>,
    pub default: Option<TypeId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub modifiers: Modifiers,
    pub mode: Option<Placed<Mode>>,
    pub rest: bool,
    pub pattern: PatternId,
    pub ty: Option<TypeId>,
    pub default: Option<ExprId>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub visibility: Option<Visibility>,
    pub is_static: bool,
    pub readonly: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private,
    Protected,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    /// Stands in for a pattern that could not be read.
    Error,
    Name(Name),
    /// The `this` parameter of a method, written to give it a mode.
    This,
    Object {
        fields: Vec<ObjectPatternField>,
        rest: Option<Name>,
    },
    /// `None` is a skipped element: `[, second]`.
    Array {
        elements: Vec<Option<ArrayPatternElement>>,
        rest: Option<PatternId>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectPatternField {
    pub key: Name,
    /// `{ key: value }`. `None` binds the key's own name.
    pub value: Option<PatternId>,
    pub default: Option<ExprId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArrayPatternElement {
    pub pattern: PatternId,
    pub default: Option<ExprId>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// Stands in for a statement that could not be read.
    Error,
    Empty,
    Expr(ExprId),
    Block(Vec<StmtId>),
    Unsafe(Vec<StmtId>),
    Item(Box<Item>),
    If {
        condition: ExprId,
        then: StmtId,
        otherwise: Option<StmtId>,
    },
    For {
        init: Option<StmtId>,
        condition: Option<ExprId>,
        step: Option<ExprId>,
        body: StmtId,
    },
    ForOf {
        is_await: bool,
        kind: VariableKind,
        pattern: PatternId,
        iterable: ExprId,
        body: StmtId,
    },
    While {
        condition: ExprId,
        body: StmtId,
    },
    DoWhile {
        body: StmtId,
        condition: ExprId,
    },
    Switch {
        subject: ExprId,
        cases: Vec<Case>,
    },
    Return(Option<ExprId>),
    Break,
    Continue,
    Import(Box<Import>),
    ExportList {
        names: Vec<ImportName>,
        source: Option<Symbol>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub place: Place,
    /// `None` is `default:`.
    pub test: Option<ExprId>,
    pub body: Vec<StmtId>,
}

/// A declaration, with what may be written in front of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub attributes: Vec<Attribute>,
    pub exported: bool,
    pub kind: ItemKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub name: Name,
    pub args: Vec<Argument>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    Variable {
        kind: VariableKind,
        declarators: Vec<Declarator>,
    },
    /// `declared` is `declare function`: defined outside Jolt.
    Function {
        declared: bool,
        function: FunctionId,
    },
    Class(Class),
    Interface {
        name: Name,
        type_params: Vec<TypeParam>,
        extends: Vec<TypeId>,
        members: Vec<Placed<TypeMember>>,
    },
    TypeAlias {
        name: Name,
        type_params: Vec<TypeParam>,
        ty: TypeId,
    },
    Enum {
        name: Name,
        /// The integer type written after the name, as in `enum Level: u8`.
        stored_as: Option<TypeId>,
        members: Vec<Placed<EnumMember>>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariableKind {
    Const,
    Let,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Declarator {
    pub pattern: PatternId,
    pub ty: Option<TypeId>,
    pub init: Option<ExprId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub name: Name,
    pub type_params: Vec<TypeParam>,
    pub implements: Vec<TypeId>,
    pub members: Vec<Placed<ClassMember>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ClassMember {
    Field {
        modifiers: Modifiers,
        name: PropertyName,
        ty: Option<TypeId>,
        init: Option<ExprId>,
    },
    Method {
        modifiers: Modifiers,
        name: PropertyName,
        function: FunctionId,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumMember {
    pub name: Name,
    pub value: Option<ExprId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    pub names: ImportNames,
    pub source: Symbol,
    /// The `with { key: "value" }` pairs of an embedded file.
    pub attributes: Vec<(Name, Symbol)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ImportNames {
    Named(Vec<ImportName>),
    /// `import * as name`
    Namespace(Name),
    /// `import name from "./file" with { ... }`
    Default(Name),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportName {
    pub name: Name,
    pub alias: Option<Name>,
}
