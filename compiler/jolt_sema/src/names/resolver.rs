//! The walk over a syntax tree that looks up every name.

use std::mem;

use jolt_syntax::diagnostic::{Diagnostic, Edit, ErrorName};
use jolt_syntax::modules;
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{
    ArrayLength, CatchHandler, Class, ClassMember, Expr, ExprId, FunctionBody, FunctionId,
    FunctionKind, Import, ImportNames, Item, ItemKind, Name, Pattern, PatternId, Placed, Property,
    PropertyName, Stmt, StmtId, Symbol, Tree, Type, TypeId, TypeMember, TypeParam, UnaryOp,
    VariableKind,
};

use super::scope::{Found, Scopes};
use super::table::{
    Definition, Generic, Global, GlobalType, Names, TypeDefinition, Variable, imported_in_place_of,
    written_in_place_of,
};

/// Looks up every name in `tree`.
pub fn resolve(tree: &Tree) -> Names {
    let mut resolver = Resolver {
        tree,
        scopes: Scopes::default(),
        names: Names::default(),
        at_top_level: false,
        functions: Vec::new(),
    };
    resolver.module();
    resolver.names.use_through_closures();
    resolver.names
}

struct Resolver<'t> {
    tree: &'t Tree,
    scopes: Scopes,
    names: Names,
    at_top_level: bool,
    functions: Vec<FunctionId>,
}

impl Resolver<'_> {
    fn module(&mut self) {
        let tree = self.tree;
        let module_of = |stmt: &StmtId| tree.library_at(tree.stmt_span(*stmt).start);
        // projects #the-standard-library
        // Each module of the library is read on its own, before the file:
        // an import of the file names what one of them exports.
        for library in tree.libraries() {
            let written = tree.root().iter().copied();
            let stmts: Vec<StmtId> = written
                .filter(|stmt| module_of(stmt) == Some(library))
                .collect();
            self.scopes.push();
            self.declare_ahead(&stmts);
            for &stmt in &stmts {
                self.export(library, stmt);
                self.at_top_level = true;
                self.stmt(stmt);
            }
            self.scopes.pop();
        }
        // projects #modules
        // So is each other file of the program, a file after the files
        // it imports from.
        let file_of = |stmt: &StmtId| tree.file_at(tree.stmt_span(*stmt).start);
        for file in tree.files() {
            let written = tree.root().iter().copied();
            let stmts: Vec<StmtId> = written.filter(|stmt| file_of(stmt) == Some(file)).collect();
            self.scopes.push();
            self.declare_ahead(&stmts);
            for &stmt in &stmts {
                self.export(file, stmt);
                self.check_top_level(stmt);
                self.at_top_level = true;
                self.stmt(stmt);
            }
            self.scopes.pop();
        }
        let written = tree.root().iter().copied();
        let is_own = |stmt: &StmtId| module_of(stmt).is_none() && file_of(stmt).is_none();
        let own: Vec<StmtId> = written.filter(is_own).collect();
        self.scopes.push();
        self.declare_ahead(&own);
        for &stmt in &own {
            self.check_top_level(stmt);
            self.at_top_level = true;
            self.stmt(stmt);
        }
        self.scopes.pop();
    }

    fn module_source(
        &self,
        stmt: StmtId,
        source_sym: Symbol,
    ) -> (Option<&'static str>, Option<String>, String) {
        let source = self.tree.text(source_sym);
        let source = source.trim_matches(|quote| quote == '"' || quote == '\'');
        let library = self.tree.libraries().find(|&library| library == source);
        let importer = self.tree.file_at(self.tree.stmt_span(stmt).start);
        let file = modules::resolve_module_name(importer.unwrap_or(modules::ENTRY), source);
        let file = file.filter(|name| self.tree.files().any(|file| file == name));
        let module = library.map(str::to_owned).or(file);
        (library, module, source.to_owned())
    }

    fn record_import(&mut self, stmt: StmtId, library: &'static str) {
        if let Some(owner) = self.tree.library_at(self.tree.stmt_span(stmt).start) {
            self.names.import_from_library(owner, library);
        } else {
            self.names.import(library);
        }
    }

    fn export(&mut self, library: &str, stmt: StmtId) {
        if let Stmt::ExportList { names, source } = self.tree.stmt(stmt) {
            if let Some(source_sym) = source {
                let (std_lib, module, source_text) = self.module_source(stmt, *source_sym);
                let Some(module) = module else {
                    return;
                };
                if let Some(std_lib) = std_lib {
                    self.record_import(stmt, std_lib);
                }
                let shown = std_lib.unwrap_or(&source_text).to_owned();
                for exported in names {
                    let export_name = exported.alias.unwrap_or(exported.name);
                    match self
                        .names
                        .exported(self.tree, &module, exported.name.symbol)
                    {
                        Some(found) => {
                            self.names.export(library, export_name.symbol, found);
                        }
                        None => {
                            let text = self.tree.text(exported.name.symbol);
                            self.names.diagnostics.push(Diagnostic::new(
                                ErrorName::UnknownName,
                                format!("`{shown}` has no `{text}`"),
                                exported.name.span,
                                format!("not exported by `{shown}`"),
                            ));
                        }
                    }
                }
            } else {
                for exported in names {
                    let value = self.scopes.declared_value(exported.name.symbol);
                    let ty = self.scopes.ty(exported.name.symbol);
                    if value.is_some() || ty.is_some() {
                        let export_name = exported.alias.unwrap_or(exported.name);
                        self.names.export(library, export_name.symbol, (value, ty));
                    }
                }
            }
            return;
        }
        let Stmt::Item(item) = self.tree.stmt(stmt) else {
            return;
        };
        if library == "std/json"
            && let ItemKind::Function { function, .. } = &item.kind
            && let Some(name) = self.tree.function(*function).name
        {
            match self.tree.text(name.symbol) {
                "writeJsonValue" => self.names.set_json_write_value(*function),
                "readJsonValue" => self.names.set_json_read_value(*function),
                _ => {}
            }
        }
        if !item.exported {
            return;
        }
        let (name, value, ty) = match &item.kind {
            ItemKind::Function { function, .. } => {
                let Some(name) = self.tree.function(*function).name else {
                    return;
                };
                // projects #the-program-entry
                if library == "std/os" && self.tree.text(name.symbol) == "exit" {
                    self.names.end_program_with(*function);
                }
                if library == "std/time" && self.tree.text(name.symbol) == "timeout" {
                    self.names.time_out_with(*function);
                }
                if library == "std/json" {
                    match self.tree.text(name.symbol) {
                        "parse" => self.names.set_json_parse(*function),
                        "stringify" => self.names.set_json_stringify(*function),
                        _ => {}
                    }
                }
                (name, Some(Definition::Function(*function)), None)
            }
            ItemKind::Class(Class { name, .. }) | ItemKind::Enum { name, .. } => {
                if library == "std/json" {
                    match self.tree.text(name.symbol) {
                        "JsonError" => self.names.set_json_error(stmt),
                        "JsonValue" => self.names.set_json_value(stmt),
                        _ => {}
                    }
                }
                let ty = TypeDefinition::Item(stmt);
                (*name, Some(Definition::Item(stmt)), Some(ty))
            }
            ItemKind::Interface { name, .. } | ItemKind::TypeAlias { name, .. } => {
                (*name, None, Some(TypeDefinition::Item(stmt)))
            }
            // A constant is exported under each name it declares.
            ItemKind::Variable { declarators, .. } => {
                for declarator in declarators {
                    let named = match self.tree.pattern(declarator.pattern) {
                        Pattern::Name(name) => Some(*name),
                        _ => None,
                    };
                    let variable = self.names.binding(declarator.pattern);
                    if let (Some(name), Some(variable)) = (named, variable) {
                        let value = Some(Definition::Variable(variable));
                        self.names.export(library, name.symbol, (value, None));
                    }
                }
                return;
            }
        };
        self.names.export(library, name.symbol, (value, ty));
    }

    fn check_top_level(&mut self, stmt: StmtId) {
        let span = self.tree.stmt_span(stmt);
        let diagnostic = match self.tree.stmt(stmt) {
            Stmt::Item(item) => {
                let ItemKind::Variable {
                    kind: VariableKind::Let,
                    ..
                } = item.kind
                else {
                    return;
                };
                Diagnostic::new(
                    ErrorName::ModuleLevelLet,
                    "a module cannot hold a `let`".to_owned(),
                    span,
                    "every part of the program could change this at any time".to_owned(),
                )
                .with_help(
                    "use `const` for a value known when compiling, or make the value in a \
                     function and pass it to what needs it"
                        .to_owned(),
                )
            }
            Stmt::Error | Stmt::Empty | Stmt::Import(_) | Stmt::ExportList { .. } => return,
            _ => Diagnostic::new(
                ErrorName::TopLevelStatement,
                "the top of a module holds only declarations".to_owned(),
                span,
                "nothing runs when a module is loaded, so this would never run".to_owned(),
            )
            .with_help("move it into a function, such as `main`".to_owned()),
        };
        self.names.diagnostics.push(diagnostic);
    }

    fn export_inside_block(&mut self, stmt: StmtId) {
        let start = self.tree.stmt_span(stmt).start;
        let export = Span::new(start, start + "export".len() as u32);
        let diagnostic = Diagnostic::new(
            ErrorName::ExportInsideBlock,
            "only a declaration at the top of a module is exported".to_owned(),
            export,
            "this declaration is inside a block".to_owned(),
        );
        let help = "remove `export`, or move the declaration to the top of the file";
        self.names
            .diagnostics
            .push(diagnostic.with_help(help.to_owned()));
    }

    fn declare_ahead(&mut self, stmts: &[StmtId]) {
        for &stmt in stmts {
            match self.tree.stmt(stmt) {
                Stmt::Item(item) => self.declare_item(stmt, item),
                Stmt::Import(import) => self.declare_import(stmt, import),
                _ => {}
            }
        }
    }

    fn declare_item(&mut self, stmt: StmtId, item: &Item) {
        match &item.kind {
            ItemKind::Variable { kind, declarators } => {
                for declarator in declarators {
                    self.declare_pattern(declarator.pattern, *kind == VariableKind::Const, false);
                }
            }
            // types #arrays-map-and-set
            // A function of the library is reached as a method of an
            // array, and by no name of the module.
            ItemKind::Function { function, .. }
                if self.tree.is_library(*function)
                    && self.tree.function(*function).receiver.is_some() =>
            {
                if let Some(name) = self.tree.function(*function).name {
                    self.names.add_array_method(name.symbol, *function);
                }
            }
            ItemKind::Function { function, .. } => {
                if let Some(name) = self.tree.function(*function).name {
                    // ownership #6
                    // A function declared inside a function is a closure
                    // from the line that declares it.
                    let is_closure = !self.functions.is_empty();
                    self.declare(name, Definition::Function(*function), !is_closure);
                }
            }
            ItemKind::Class(Class { name, .. }) | ItemKind::Enum { name, .. } => {
                self.declare(*name, Definition::Item(stmt), true);
                self.declare_type(*name, TypeDefinition::Item(stmt));
                // objects #classes
                // A `static` method is called by its name on the class,
                // from anywhere in the file.
                if let ItemKind::Class(class) = &item.kind {
                    for member in &class.members {
                        if let ClassMember::Method {
                            modifiers,
                            name: PropertyName::Name(called),
                            function,
                        } = &member.node
                            && modifiers.is_static
                        {
                            self.names.add_method(*function, stmt, Some(called.symbol));
                        }
                    }
                }
            }
            ItemKind::Interface { name, .. } | ItemKind::TypeAlias { name, .. } => {
                self.declare_type(*name, TypeDefinition::Item(stmt));
            }
        }
    }

    fn declare_import(&mut self, stmt: StmtId, import: &Import) {
        // A name imported from a module of the library is a name for
        // what that module declares.
        let (library, module, source) = self.module_source(stmt, import.source);
        if let (Some(module), ImportNames::Namespace(name)) = (&module, &import.names) {
            if let Some(library) = library {
                self.record_import(stmt, library);
            }
            let shown = library.unwrap_or(&source).to_owned();
            self.names.add_namespace(stmt, module.clone(), shown);
            self.declare(*name, Definition::Item(stmt), true);
            self.declare_type(*name, TypeDefinition::Item(stmt));
            return;
        }
        if let (Some(module), ImportNames::Named(names)) = (module, &import.names) {
            if let Some(library) = library {
                self.record_import(stmt, library);
            }
            let library = library.unwrap_or(&source);
            for imported in names {
                let named = imported.alias.unwrap_or(imported.name);
                match self
                    .names
                    .exported(self.tree, &module, imported.name.symbol)
                {
                    Some((value, ty)) => {
                        if let Some(value) = value {
                            self.declare(named, value, true);
                        }
                        if let Some(ty) = ty {
                            self.declare_type(named, ty);
                        }
                    }
                    None => {
                        let text = self.tree.text(imported.name.symbol);
                        let diagnostic = Diagnostic::new(
                            ErrorName::UnknownName,
                            format!("`{library}` has no `{text}`"),
                            imported.name.span,
                            format!("not exported by `{library}`"),
                        );
                        let diagnostic = match imported_in_place_of(library, text) {
                            Some(help) => diagnostic.with_help(help.to_owned()),
                            None => diagnostic,
                        };
                        self.names.diagnostics.push(diagnostic);
                        // The name is declared all the same, so its uses
                        // are not reported one by one.
                        self.declare(named, Definition::Item(stmt), true);
                        self.declare_type(named, TypeDefinition::Item(stmt));
                    }
                }
            }
            return;
        }
        let mut declare = |name: Name| {
            self.declare(name, Definition::Item(stmt), true);
            self.declare_type(name, TypeDefinition::Item(stmt));
        };
        match &import.names {
            ImportNames::Named(names) => {
                for imported in names {
                    declare(imported.alias.unwrap_or(imported.name));
                }
            }
            ImportNames::Namespace(name) | ImportNames::Default(name) => declare(*name),
        }
    }

    fn declare(&mut self, name: Name, definition: Definition, declared: bool) {
        if let Some(earlier) = self.scopes.declare(name, definition, declared) {
            self.duplicate(name, earlier);
        }
    }

    fn declare_type(&mut self, name: Name, definition: TypeDefinition) {
        // basics #names
        let text = self.tree.text(name.symbol);
        let global = GlobalType::from_text(text);
        if global.is_some_and(|global| global != GlobalType::Library) {
            let diagnostic = Diagnostic::new(
                ErrorName::BuiltInTypeName,
                format!(
                    "`{text}` is a type of the language, and a declaration cannot take its name"
                ),
                name.span,
                "this name is taken".to_owned(),
            );
            self.names.diagnostics.push(diagnostic);
            return;
        }
        if let Some(earlier) = self.scopes.declare_type(name, definition) {
            self.duplicate(name, earlier);
        }
    }

    fn duplicate(&mut self, name: Name, earlier: Span) {
        // A class or an import is declared as a value and as a type, and
        // one error is enough for it.
        let reported = self.names.diagnostics.last().is_some_and(|last| {
            last.name == ErrorName::DuplicateName && last.primary.span == name.span
        });
        if reported {
            return;
        }
        let text = self.tree.text(name.symbol);
        let diagnostic = Diagnostic::new(
            ErrorName::DuplicateName,
            format!("`{text}` is declared twice in the same scope"),
            name.span,
            "the second declaration".to_owned(),
        )
        .with_secondary(earlier, "the first declaration".to_owned());
        self.names.diagnostics.push(diagnostic);
    }

    fn declare_variable(&mut self, name: Name, is_const: bool, declared: bool) {
        let variable = self.names.add_variable(Variable {
            name,
            is_const,
            is_result: false,
        });
        self.declare(name, Definition::Variable(variable), declared);
    }

    fn declare_pattern_name(
        &mut self,
        pattern: PatternId,
        name: Name,
        is_const: bool,
        declared: bool,
    ) {
        let variable = self.names.add_variable(Variable {
            name,
            is_const,
            is_result: false,
        });
        self.names.bind_name(pattern, name, variable);
        self.declare(name, Definition::Variable(variable), declared);
    }

    fn declare_pattern(&mut self, pattern: PatternId, is_const: bool, declared: bool) {
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This => {}
            Pattern::Name(name) => {
                let variable = self.names.add_variable(Variable {
                    name: *name,
                    is_const,
                    is_result: false,
                });
                self.names.bind(pattern, variable);
                self.declare(*name, Definition::Variable(variable), declared);
            }
            Pattern::Object { fields, rest } => {
                for field in fields {
                    match field.value {
                        Some(value) => self.declare_pattern(value, is_const, declared),
                        None => self.declare_pattern_name(pattern, field.key, is_const, declared),
                    }
                }
                if let Some(rest) = rest {
                    self.declare_pattern_name(pattern, *rest, is_const, declared);
                }
            }
            Pattern::Array { elements, rest } => {
                for element in elements.iter().flatten() {
                    self.declare_pattern(element.pattern, is_const, declared);
                }
                if let Some(rest) = rest {
                    self.declare_pattern(*rest, is_const, declared);
                }
            }
        }
    }

    fn pattern_symbols(&self, pattern: PatternId, symbols: &mut Vec<Symbol>) {
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This => {}
            Pattern::Name(name) => symbols.push(name.symbol),
            Pattern::Object { fields, rest } => {
                for field in fields {
                    match field.value {
                        Some(value) => self.pattern_symbols(value, symbols),
                        None => symbols.push(field.key.symbol),
                    }
                }
                symbols.extend(rest.map(|rest| rest.symbol));
            }
            Pattern::Array { elements, rest } => {
                for element in elements.iter().flatten() {
                    self.pattern_symbols(element.pattern, symbols);
                }
                if let Some(rest) = rest {
                    self.pattern_symbols(*rest, symbols);
                }
            }
        }
    }

    fn pattern_defaults(&mut self, pattern: PatternId) {
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This | Pattern::Name(_) => {}
            Pattern::Object { fields, .. } => {
                for field in fields {
                    if let Some(value) = field.value {
                        self.pattern_defaults(value);
                    }
                    if let Some(default) = field.default {
                        self.expr(default);
                    }
                }
            }
            Pattern::Array { elements, rest } => {
                for element in elements.iter().flatten() {
                    self.pattern_defaults(element.pattern);
                    if let Some(default) = element.default {
                        self.expr(default);
                    }
                }
                if let Some(rest) = rest {
                    self.pattern_defaults(*rest);
                }
            }
        }
    }

    fn block(&mut self, stmts: &[StmtId]) {
        self.scopes.push();
        self.statements(stmts);
        self.scopes.pop();
    }

    fn statements(&mut self, stmts: &[StmtId]) {
        self.declare_ahead(stmts);
        for &stmt in stmts {
            self.stmt(stmt);
        }
    }

    fn body(&mut self, stmt: StmtId) {
        self.block(&[stmt]);
    }

    /// Walks a block whose statements share a scope the caller has opened,
    /// as a function's body shares one with its parameters.
    fn open_block(&mut self, stmt: StmtId) {
        match self.tree.stmt(stmt) {
            Stmt::Block(stmts) => self.statements(stmts),
            _ => self.statements(&[stmt]),
        }
    }

    fn stmt(&mut self, id: StmtId) {
        let at_top_level = mem::replace(&mut self.at_top_level, false);
        match self.tree.stmt(id) {
            Stmt::Error | Stmt::Empty | Stmt::Break | Stmt::Continue | Stmt::Import(_) => {}
            Stmt::Expr(expr) => self.expr(*expr),
            Stmt::Block(stmts) | Stmt::Unsafe(stmts) => self.block(stmts),
            Stmt::Item(item) => {
                if item.exported && !at_top_level {
                    self.export_inside_block(id);
                }
                self.item(id, item);
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                self.expr(*condition);
                self.body(*then);
                if let Some(otherwise) = otherwise {
                    self.body(*otherwise);
                }
            }
            Stmt::For {
                init,
                condition,
                step,
                body,
            } => {
                self.scopes.push();
                if let Some(init) = init {
                    self.statements(&[*init]);
                }
                for expr in [condition, step].into_iter().flatten() {
                    self.expr(*expr);
                }
                self.body(*body);
                self.scopes.pop();
            }
            Stmt::ForOf {
                kind,
                pattern,
                iterable,
                body,
                ..
            } => {
                self.expr(*iterable);
                self.scopes.push();
                self.declare_pattern(*pattern, *kind == VariableKind::Const, true);
                self.pattern_defaults(*pattern);
                self.body(*body);
                self.scopes.pop();
            }
            Stmt::While { condition, body } => {
                self.expr(*condition);
                self.body(*body);
            }
            Stmt::DoWhile { body, condition } => {
                self.body(*body);
                self.expr(*condition);
            }
            // basics #switch
            Stmt::Switch { subject, cases } => {
                self.expr(*subject);
                for case in cases {
                    if let Some(test) = case.test {
                        self.expr(test);
                    }
                    self.block(&case.body);
                }
            }
            Stmt::Return(value) => {
                if let Some(value) = value {
                    if let (Expr::Function(function), Some(&by)) =
                        (self.tree.expr(*value), self.functions.last())
                    {
                        self.names.return_function(*function, by);
                    }
                    self.expr(*value);
                }
            }
            Stmt::ExportList { names, source } => {
                if !at_top_level {
                    self.export_inside_block(id);
                    return;
                }
                if let Some(source_sym) = source {
                    // Imported files already validated re-exports in `export`;
                    // validate entry-file re-exports here.
                    let in_imported = self.tree.file_at(self.tree.stmt_span(id).start).is_some()
                        || self
                            .tree
                            .library_at(self.tree.stmt_span(id).start)
                            .is_some();
                    if in_imported {
                        return;
                    }
                    let (std_lib, module, source_text) = self.module_source(id, *source_sym);
                    let Some(module) = module else {
                        return;
                    };
                    if let Some(std_lib) = std_lib {
                        self.record_import(id, std_lib);
                    }
                    let shown = std_lib.unwrap_or(&source_text).to_owned();
                    for exported in names {
                        if self
                            .names
                            .exported(self.tree, &module, exported.name.symbol)
                            .is_none()
                        {
                            let text = self.tree.text(exported.name.symbol);
                            self.names.diagnostics.push(Diagnostic::new(
                                ErrorName::UnknownName,
                                format!("`{shown}` has no `{text}`"),
                                exported.name.span,
                                format!("not exported by `{shown}`"),
                            ));
                        }
                    }
                    return;
                }
                for exported in names {
                    let name = exported.name;
                    if self.scopes.ty(name.symbol).is_none()
                        && self.scopes.declared_value(name.symbol).is_none()
                    {
                        self.value(name);
                    }
                }
            }
        }
    }

    fn item(&mut self, stmt: StmtId, item: &Item) {
        for attribute in &item.attributes {
            for argument in &attribute.args {
                self.expr(argument.value);
            }
        }
        match &item.kind {
            ItemKind::Variable { kind, declarators } => {
                for declarator in declarators {
                    if let Some(ty) = declarator.ty {
                        self.ty(ty);
                    }
                    self.pattern_defaults(declarator.pattern);
                    if let Some(init) = declarator.init {
                        self.closure(*kind, declarator.pattern, init);
                        // A closure may call itself by its name.
                        let binding = self.names.binding(declarator.pattern);
                        if binding.is_some_and(|variable| self.names.closure(variable).is_some()) {
                            let mut symbols = Vec::new();
                            self.pattern_symbols(declarator.pattern, &mut symbols);
                            for symbol in symbols {
                                self.scopes.mark_declared(symbol);
                            }
                        }
                        self.expr(init);
                        self.second_name_of_function(*kind, declarator.pattern, init);
                    }
                    let mut symbols = Vec::new();
                    self.pattern_symbols(declarator.pattern, &mut symbols);
                    for symbol in symbols {
                        self.scopes.mark_declared(symbol);
                    }
                }
            }
            ItemKind::Function { function, .. } => {
                if !self.functions.is_empty() {
                    if let Some(name) = self.tree.function(*function).name {
                        self.scopes.mark_declared(name.symbol);
                    }
                    self.names.write_local(*function);
                }
                self.function(*function);
                // objects #interfaces-with-methods
                // A copy of the function uses the names the function does.
                let tree = self.tree;
                let copies = tree.instances().iter().filter(|copy| copy.of == *function);
                for copy in copies {
                    self.function(copy.function);
                }
            }
            ItemKind::Class(class) => {
                self.class(stmt, class);
                // objects #generics
                // A copy of the class uses the names the class does.
                let tree = self.tree;
                let copies = tree.class_instances().iter().filter(|copy| copy.of == stmt);
                for copy in copies {
                    if let Stmt::Item(item) = tree.stmt(copy.class)
                        && let ItemKind::Class(class) = &item.kind
                    {
                        self.class(copy.class, class);
                    }
                }
            }
            ItemKind::Interface {
                type_params,
                extends,
                members,
                ..
            } => {
                self.scopes.push();
                self.type_params(type_params, Some(Generic::Type(stmt)));
                for &ty in extends {
                    self.ty(ty);
                }
                self.type_members(members);
                self.scopes.pop();
            }
            ItemKind::TypeAlias {
                type_params, ty, ..
            } => {
                self.scopes.push();
                self.type_params(type_params, Some(Generic::Type(stmt)));
                self.ty(*ty);
                self.scopes.pop();
            }
            ItemKind::Enum {
                stored_as, members, ..
            } => {
                if let Some(stored_as) = *stored_as {
                    self.ty(stored_as);
                }
                self.scopes.push();
                for member in members {
                    if let Some(value) = member.node.value {
                        self.expr(value);
                    }
                    self.declare_variable(member.node.name, true, true);
                }
                self.scopes.pop();
            }
        }
    }

    fn class(&mut self, stmt: StmtId, class: &Class) {
        self.scopes.push();
        self.type_params(&class.type_params, Some(Generic::Class(stmt)));
        for &ty in &class.implements {
            self.ty(ty);
        }
        for member in &class.members {
            match &member.node {
                ClassMember::Field { name, ty, init, .. } => {
                    self.property_name(name);
                    if let Some(ty) = ty {
                        self.ty(*ty);
                    }
                    if let Some(init) = init {
                        self.expr(*init);
                    }
                }
                ClassMember::Method {
                    modifiers,
                    name,
                    function,
                } => {
                    self.property_name(name);
                    if !modifiers.is_static {
                        self.names.add_method(*function, stmt, None);
                    }
                    if let PropertyName::Computed(name) = name
                        && self.names.names_cleanup(self.tree, *name)
                    {
                        self.names.clean_up_with(*function);
                    }
                    self.function(*function);
                    let tree = self.tree;
                    let copies = tree.instances().iter().filter(|copy| copy.of == *function);
                    for copy in copies {
                        if !modifiers.is_static {
                            self.names.add_method(copy.function, stmt, None);
                        }
                        self.function(copy.function);
                    }
                }
            }
        }
        self.scopes.pop();
    }

    fn type_params(&mut self, type_params: &[TypeParam], of: Option<Generic>) {
        for (index, type_param) in type_params.iter().enumerate() {
            let of = of.map(|of| (of, index));
            self.declare_type(type_param.name, TypeDefinition::Parameter(of));
        }
        for type_param in type_params {
            for ty in [type_param.constraint, type_param.default]
                .into_iter()
                .flatten()
            {
                self.ty(ty);
            }
        }
    }

    fn closure(&mut self, kind: VariableKind, pattern: PatternId, init: ExprId) {
        let variable = self.names.binding(pattern);
        if let (VariableKind::Const, Some(variable), Expr::Function(function), false) = (
            kind,
            variable,
            self.tree.expr(init),
            self.functions.is_empty(),
        ) {
            self.names.name_closure(variable, *function);
        }
        if let (VariableKind::Let, Some(variable), Expr::Function(function)) =
            (kind, variable, self.tree.expr(init))
        {
            self.names.hold_function(variable, *function);
        }
    }

    fn second_name_of_function(&mut self, kind: VariableKind, pattern: PatternId, init: ExprId) {
        let is_local = kind == VariableKind::Const && !self.functions.is_empty();
        let is_name = matches!(self.tree.expr(init), Expr::Name(_));
        let named = self
            .names
            .function_called(init)
            .filter(|_| is_local && is_name);
        if let (Some(variable), Some(function)) = (self.names.binding(pattern), named) {
            self.names.name_function_again(variable, function);
        }
    }

    fn captured(&mut self, symbol: Symbol, definition: Definition, at: ExprId) {
        let Definition::Variable(variable) = definition else {
            return;
        };
        let reaching = self.scopes.functions_reaching_for(symbol);
        let outermost = self.functions.len() - reaching;
        for index in (outermost..self.functions.len()).rev() {
            self.names.capture(self.functions[index], variable, at);
        }
    }

    fn function(&mut self, id: FunctionId) {
        let function = self.tree.function(id);
        self.functions.push(id);
        self.scopes.push_function();
        if function.kind == FunctionKind::Expression
            && let Some(name) = function.name
        {
            self.declare(name, Definition::Function(id), true);
            self.scopes.push();
        }
        let around = self.functions.iter().rev().skip(1);
        let class = self.names.class_of(id);
        let class = class.or_else(|| around.clone().find_map(|&f| self.names.class_around(f)));
        if let Some(class) = class {
            self.names.write_in_class(id, class);
        }
        // In a function of the library, `this` is the array it is called
        // on.
        let is_array_method = self.tree.is_library(id) && function.receiver.is_some();
        if self.names.has_receiver(id) || is_array_method {
            let span = function.name.map_or(Span::new(0, 0), |name| name.span);
            let symbol = self.tree.this();
            let this = self.names.add_variable(Variable {
                name: Name { symbol, span },
                is_const: true,
                is_result: false,
            });
            self.names.receive(id, this);
            self.declare(Name { symbol, span }, Definition::Variable(this), true);
        }
        self.type_params(&function.type_params, Some(Generic::Function(id)));
        if let Some(ty) = function.receiver.as_ref().and_then(|receiver| receiver.ty) {
            self.ty(ty);
        }
        for param in &function.params {
            if let Some(ty) = param.ty {
                self.ty(ty);
            }
            if !matches!(self.tree.pattern(param.pattern), Pattern::Name(_)) {
                let hidden = self.names.add_variable(Variable {
                    name: Name {
                        symbol: self.tree.this(),
                        span: self.tree.pattern_span(param.pattern),
                    },
                    is_const: false,
                    is_result: false,
                });
                self.names.bind(param.pattern, hidden);
            }
            self.declare_pattern(param.pattern, false, false);
        }
        // A default is worked out after the parameters before it, and may
        // use those.
        // basics #functions
        for param in &function.params {
            self.pattern_defaults(param.pattern);
            if let Some(default) = param.default {
                self.expr(default);
            }
            let mut symbols = Vec::new();
            self.pattern_symbols(param.pattern, &mut symbols);
            for symbol in symbols {
                self.scopes.mark_declared(symbol);
            }
        }
        if let Some(result) = &function.result {
            self.ty(result.ty);
        }
        match function.body {
            FunctionBody::None => {}
            FunctionBody::Block(body) => self.open_block(body),
            FunctionBody::Expr(body) => self.expr(body),
        }
        if function.kind == FunctionKind::Expression && function.name.is_some() {
            self.scopes.pop();
        }
        self.scopes.pop();
        self.functions.pop();
    }

    fn ty(&mut self, id: TypeId) {
        match self.tree.ty(id) {
            Type::Error | Type::Null | Type::Bool(_) | Type::Number(_) | Type::String(_) => {}
            Type::Name { path, args } => {
                self.type_name(id, path);
                let is_fixed_array = self.names.type_definition(id)
                    == Some(TypeDefinition::Global(GlobalType::Library))
                    && path.len() == 1
                    && self.tree.text(path[0].symbol) == "Array"
                    && args.len() == 2;
                for (index, &arg) in args.iter().enumerate() {
                    if is_fixed_array
                        && index == 1
                        && let Type::Name {
                            path: len_path,
                            args: len_args,
                        } = self.tree.ty(arg)
                        && len_path.len() == 1
                        && len_args.is_empty()
                    {
                        if let Some(Definition::Variable(var)) = self.value(len_path[0]) {
                            self.names.record_array_length(arg, var);
                        }
                    } else {
                        self.ty(arg);
                    }
                }
            }
            Type::Object(members) => self.type_members(members),
            Type::Tuple(types) | Type::Union(types) => {
                for &ty in types {
                    self.ty(ty);
                }
            }
            Type::Array(element) | Type::Optional(element) => self.ty(*element),
            Type::FixedArray { element, length } => {
                self.ty(*element);
                if let ArrayLength::Name(name) = length
                    && let Some(Definition::Variable(var)) = self.value(*name)
                {
                    self.names.record_array_length(id, var);
                }
            }
            Type::Function { params, result, .. } => {
                for param in params {
                    if let Some(ty) = param.ty {
                        self.ty(ty);
                    }
                }
                self.ty(result.ty);
            }
        }
    }

    fn type_name(&mut self, id: TypeId, path: &[Name]) {
        let [first, rest @ ..] = path else {
            return;
        };
        if !rest.is_empty() {
            if let [member] = rest
                && let Some(Definition::Item(import_stmt)) = self.value(*first)
                && let Some(module) = self.names.namespace(import_stmt).map(str::to_owned)
            {
                if let Some((_, Some(ty_def))) =
                    self.names.exported(self.tree, &module, member.symbol)
                {
                    self.names.record_type(id, ty_def);
                } else {
                    let shown = self
                        .names
                        .namespace_shown(import_stmt)
                        .unwrap_or(&module)
                        .to_owned();
                    let text = self.tree.text(member.symbol);
                    self.names.diagnostics.push(Diagnostic::new(
                        ErrorName::UnknownType,
                        format!("`{shown}` has no type named `{text}`"),
                        member.span,
                        format!("not a type exported by `{shown}`"),
                    ));
                }
                return;
            }
            // `fs.File`: the first name is an imported module.
            self.value(*first);
            return;
        }
        let tree = self.tree;
        let text = tree.text(first.symbol);
        let definition = self.scopes.ty(first.symbol);
        // A type the library declares for every program, such as `Map`.
        let built_in = self.names.exported(self.tree, "", first.symbol);
        let definition = definition.or_else(|| built_in.and_then(|(_, ty)| ty));
        let definition =
            definition.or_else(|| GlobalType::from_text(text).map(TypeDefinition::Global));
        match definition {
            Some(definition) => self.names.record_type(id, definition),
            None => {
                let declared = self.scopes.type_symbols().map(|symbol| tree.text(symbol));
                let similar = closest(text, declared.chain(GlobalType::names()));
                let diagnostic = Diagnostic::new(
                    ErrorName::UnknownType,
                    format!("there is no type named `{text}`"),
                    first.span,
                    "not declared in this file and not imported".to_owned(),
                );
                self.names
                    .diagnostics
                    .push(with_similar(diagnostic, first.span, similar));
            }
        }
    }

    fn type_members(&mut self, members: &[Placed<TypeMember>]) {
        for member in members {
            match &member.node {
                TypeMember::Field { name, ty, .. } => {
                    self.property_name(name);
                    self.ty(*ty);
                }
                TypeMember::Method { name, function } => {
                    self.property_name(name);
                    self.function(*function);
                }
            }
        }
    }

    fn property_name(&mut self, name: &PropertyName) {
        if let PropertyName::Computed(expr) = name {
            self.expr(*expr);
        }
    }

    fn value(&mut self, name: Name) -> Option<Definition> {
        let tree = self.tree;
        let text = tree.text(name.symbol);
        match self.scopes.value(name.symbol) {
            Found::Value(definition) => Some(definition),
            Found::NotYetDeclared(declaration) => {
                let diagnostic = Diagnostic::new(
                    ErrorName::UsedBeforeDeclared,
                    format!("`{text}` is used before it is declared"),
                    name.span,
                    "used here".to_owned(),
                )
                .with_secondary(declaration, "declared here".to_owned());
                self.names.diagnostics.push(diagnostic);
                None
            }
            Found::Nothing => {
                // A class the library declares for every program, such
                // as `Map`.
                if let Some((Some(built_in), _)) = self.names.exported(self.tree, "", name.symbol) {
                    return Some(built_in);
                }
                if let Some(global) = Global::from_text(text) {
                    return Some(Definition::Global(global));
                }
                // types #numbers
                // The name of a number type is where its `parse` is
                // found, as in `i32.parse(text)`.
                if let Some(GlobalType::Number | GlobalType::SizedNumber) =
                    GlobalType::from_text(text)
                {
                    return Some(Definition::Global(Global::Library));
                }
                let diagnostic = Diagnostic::new(
                    ErrorName::UnknownName,
                    format!("`{text}` is not declared"),
                    name.span,
                    "no variable, function or import has this name here".to_owned(),
                );
                let diagnostic = match written_in_place_of(text) {
                    Some(help) => diagnostic.with_help(help.to_owned()),
                    None => {
                        let declared = self.scopes.value_symbols().map(|symbol| tree.text(symbol));
                        let similar = closest(text, declared.chain(Global::names()));
                        with_similar(diagnostic, name.span, similar)
                    }
                };
                self.names.diagnostics.push(diagnostic);
                None
            }
        }
    }

    fn expr(&mut self, id: ExprId) {
        match self.tree.expr(id) {
            Expr::Error | Expr::Null | Expr::Bool(_) | Expr::Number(_) | Expr::String(_) => {}
            Expr::This => {
                let symbol = self.tree.this();
                if let Found::Value(definition) = self.scopes.value(symbol) {
                    self.names.record(id, definition);
                    self.captured(symbol, definition, id);
                }
            }
            Expr::Name(symbol) => {
                let name = Name {
                    symbol: *symbol,
                    span: self.tree.expr_span(id),
                };
                if let Some(definition) = self.value(name) {
                    self.names.record(id, definition);
                    self.captured(*symbol, definition, id);
                }
            }
            Expr::Template { values, .. } => {
                for &value in values {
                    self.expr(value);
                }
            }
            Expr::Array(elements) => {
                for element in elements {
                    self.expr(element.value);
                }
            }
            Expr::Object(properties) => {
                for property in properties {
                    self.property(&property.node);
                }
            }
            Expr::Function(function) => {
                if !self.functions.is_empty() {
                    self.names.write_local(*function);
                }
                self.function(*function);
                let tree = self.tree;
                let copies = tree.instances().iter().filter(|copy| copy.of == *function);
                for copy in copies {
                    if !self.functions.is_empty() {
                        self.names.write_local(copy.function);
                    }
                    self.function(copy.function);
                }
            }
            Expr::Unary { operand, op } => {
                self.expr(*operand);
                // concurrency #A
                if let (UnaryOp::Await, Some(tasks)) =
                    (op, self.names.tasks_of_map(self.tree, *operand))
                    && let Expr::Call { callee, .. } = self.tree.expr(tasks.call)
                {
                    self.names.lend_through_map(tasks.call, *callee);
                }
            }
            Expr::Postfix { operand, .. } => self.expr(*operand),
            Expr::Binary { left, right, .. } => {
                self.expr(*left);
                self.expr(*right);
            }
            Expr::Assign { target, value, .. } => {
                self.expr(*target);
                self.expr(*value);
            }
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.expr(*condition);
                self.expr(*then);
                self.expr(*otherwise);
            }
            Expr::As { value, ty } => {
                self.expr(*value);
                self.ty(*ty);
            }
            Expr::Catch { call, handler } => {
                self.expr(*call);
                self.catch_handler(id, handler);
            }
            Expr::Member {
                object,
                name,
                optional,
            } => {
                self.expr(*object);
                if let Some(Definition::Item(import_stmt)) = self.names.definition(*object)
                    && let Some(module) = self.names.namespace(import_stmt).map(str::to_owned)
                {
                    if *optional {
                        self.names.diagnostics.push(Diagnostic::new(
                            ErrorName::NeverNull,
                            "`?.` reads a field unless the object is `null`, and an imported \
                             module is never `null`"
                                .to_owned(),
                            self.tree.expr_span(*object),
                            "this is never `null`".to_owned(),
                        ));
                    } else if let Some((Some(def), _)) =
                        self.names.exported(self.tree, &module, name.symbol)
                    {
                        self.names.record(id, def);
                    } else if self
                        .names
                        .exported(self.tree, &module, name.symbol)
                        .is_some()
                    {
                        let shown = self
                            .names
                            .namespace_shown(import_stmt)
                            .unwrap_or(&module)
                            .to_owned();
                        let text = self.tree.text(name.symbol);
                        self.names.diagnostics.push(Diagnostic::new(
                            ErrorName::UnknownMember,
                            format!("`{text}` in `{shown}` is a type, not a value"),
                            name.span,
                            "types cannot be used as values".to_owned(),
                        ));
                    } else {
                        let shown = self
                            .names
                            .namespace_shown(import_stmt)
                            .unwrap_or(&module)
                            .to_owned();
                        let text = self.tree.text(name.symbol);
                        self.names.diagnostics.push(Diagnostic::new(
                            ErrorName::UnknownMember,
                            format!("`{shown}` has no `{text}`"),
                            name.span,
                            format!("not exported by `{shown}`"),
                        ));
                    }
                    return;
                }
                if let Some(Definition::Item(class)) = self.names.definition(*object)
                    && let Some(method) = self.names.static_method(class, name.symbol)
                {
                    self.names.record(id, Definition::Function(method));
                }
            }
            Expr::Index { object, index, .. } => {
                self.expr(*object);
                self.expr(*index);
            }
            Expr::Call {
                callee,
                type_args,
                args,
                ..
            }
            | Expr::New {
                callee,
                type_args,
                args,
            } => {
                self.expr(*callee);
                // ownership #3
                let gives_result = match self.names.definition(*callee) {
                    Some(Definition::Function(_)) => true,
                    Some(Definition::Variable(variable)) => self.names.closure(variable).is_some(),
                    _ => {
                        self.names.is_spawn(self.tree, *callee)
                            || self.names.is_isolate(self.tree, *callee)
                    }
                };
                if let (Expr::Call { .. }, Expr::Name(symbol), true) =
                    (self.tree.expr(id), self.tree.expr(*callee), gives_result)
                {
                    let span = self.tree.expr_span(*callee);
                    let symbol = *symbol;
                    self.names.name_result(id, Name { symbol, span });
                }
                // What a method returns can be a part of its object.
                if let (Expr::Call { .. }, Expr::Member { object, name, .. }) =
                    (self.tree.expr(id), self.tree.expr(*callee))
                    && !matches!(self.names.definition(*object), Some(Definition::Global(_)))
                {
                    self.names.name_result(id, *name);
                }
                for &ty in type_args {
                    self.ty(ty);
                }
                for argument in args {
                    if let (Expr::Function(function), false) =
                        (self.tree.expr(argument.value), self.functions.is_empty())
                    {
                        self.names.pass_function(*function, *callee);
                    }
                    self.expr(argument.value);
                }
            }
        }
    }

    fn property(&mut self, property: &Property) {
        match property {
            Property::Field { name, value } => {
                self.property_name(name);
                self.expr(*value);
            }
            Property::Shorthand { value, .. } => self.expr(*value),
            Property::Spread(value) => self.expr(*value),
            Property::Method { name, function } => {
                self.property_name(name);
                self.function(*function);
            }
        }
    }

    fn catch_handler(&mut self, catch: ExprId, handler: &CatchHandler) {
        match handler {
            CatchHandler::Fallback(value) => self.expr(*value),
            CatchHandler::Block { binding, body } => {
                self.scopes.push();
                if let Some(binding) = binding {
                    let error = self.names.add_variable(Variable {
                        name: *binding,
                        is_const: true,
                        is_result: false,
                    });
                    self.names.catch_as(catch, error);
                    self.declare(*binding, Definition::Variable(error), true);
                }
                self.open_block(*body);
                self.scopes.pop();
            }
            CatchHandler::Arrow(function) => {
                if !self.functions.is_empty() {
                    self.names.write_local(*function);
                }
                self.names.handle_with(*function);
                self.function(*function);
            }
        }
    }
}

fn with_similar(diagnostic: Diagnostic, span: Span, similar: Option<&str>) -> Diagnostic {
    match similar {
        Some(similar) => {
            let edit = Edit {
                span,
                replacement: similar.to_owned(),
            };
            diagnostic.with_fix(format!("`{similar}` has a similar name"), vec![edit])
        }
        None => diagnostic,
    }
}

fn closest<'c>(text: &str, candidates: impl Iterator<Item = &'c str>) -> Option<&'c str> {
    let length = text.chars().count();
    let limit = if length < 3 { 0 } else { length.div_ceil(3) };
    let scored = candidates.map(|candidate| (edit_distance(text, candidate), candidate));
    let (distance, candidate) = scored.min()?;
    (distance <= limit).then_some(candidate)
}

/// How many letters must be added, removed or replaced to turn `from` into
/// `to`.
fn edit_distance(from: &str, to: &str) -> usize {
    let to: Vec<char> = to.chars().collect();
    let mut row: Vec<usize> = (0..=to.len()).collect();
    for (i, from_char) in from.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, &to_char) in to.iter().enumerate() {
            let replaced = diagonal + usize::from(from_char != to_char);
            diagonal = row[j + 1];
            row[j + 1] = replaced.min(diagonal + 1).min(row[j] + 1);
        }
    }
    row[to.len()]
}
