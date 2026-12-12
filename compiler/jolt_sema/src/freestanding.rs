//! Checks that a program built with `"runtime": "none"` uses nothing that
//! needs the runtime or heap.

use std::collections::HashSet;

use crate::names::{Builtin, Definition, Global, Names};
use crate::types::{Object, Type, Types};
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::literal;
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{
    Argument, AssignOp, BinaryOp, CatchHandler, ClassMember, Expr, ExprId, FunctionBody,
    FunctionId, ItemKind, Pattern, PatternId, Property, PropertyName, Stmt, StmtId, Tree,
    TypeMember, UnaryOp,
};

/// Everything in the user's files that needs the Jolt runtime when
/// `"runtime": "none"` is active.
pub fn check(tree: &Tree, names: &Names, types: &Types) -> Vec<Diagnostic> {
    let mut checker = Checker {
        tree,
        names,
        types,
        diagnostics: Vec::new(),
        reported: HashSet::new(),
    };
    for &stmt in tree.root() {
        if tree.library_at(tree.stmt_span(stmt).start).is_some() {
            continue;
        }
        checker.stmt(stmt);
    }
    checker.diagnostics
}

struct Checker<'a> {
    tree: &'a Tree,
    names: &'a Names,
    types: &'a Types,
    diagnostics: Vec<Diagnostic>,
    reported: HashSet<Span>,
}

impl Checker<'_> {
    fn reject(&mut self, span: Span, message: impl Into<String>, label: &str, help: Option<&str>) {
        if !self.reported.insert(span) {
            return;
        }
        let mut diagnostic = Diagnostic::new(
            ErrorName::RuntimeRequired,
            message.into(),
            span,
            label.to_owned(),
        );
        if let Some(help) = help {
            diagnostic = diagnostic.with_help(help.to_owned());
        }
        self.diagnostics.push(diagnostic);
    }

    fn check_type(&mut self, ty: Type, span: Span, allow_interface: bool) {
        let mut seen = HashSet::new();
        self.check_type_seen(ty, span, allow_interface, &mut seen);
    }

    fn check_type_seen(
        &mut self,
        ty: Type,
        span: Span,
        allow_interface: bool,
        seen: &mut HashSet<Object>,
    ) {
        match ty {
            Type::Array(_) => self.reject(
                span,
                "growable arrays need the runtime allocator, which is turned off by `\"runtime\": \"none\"`",
                "needs the runtime allocator",
                Some("use a fixed-size array `Array<T, N>` instead"),
            ),
            Type::Object(object) if self.types.is_map(object) == Some(true) => self.reject(
                span,
                "`Map` needs the runtime allocator, which is turned off by `\"runtime\": \"none\"`",
                "needs the runtime allocator",
                None,
            ),
            Type::Object(object) if self.types.is_map(object) == Some(false) => self.reject(
                span,
                "`Set` needs the runtime allocator, which is turned off by `\"runtime\": \"none\"`",
                "needs the runtime allocator",
                None,
            ),
            Type::Object(object) if self.types.is_recursive(object) => self.reject(
                span,
                "recursive types are boxed on the heap and need the runtime allocator",
                "needs heap boxing from the runtime",
                None,
            ),
            Type::Object(object) if !allow_interface && self.types.is_interface(object) => {
                self.reject(
                    span,
                    "interface values are boxed on the heap and need the runtime allocator",
                    "needs heap boxing from the runtime",
                    None,
                )
            }
            Type::Object(object) => {
                if !seen.insert(object) {
                    return;
                }
                for field in self.types.fields(object) {
                    self.check_type_seen(field.ty, span, false, seen);
                }
            }
            Type::Promise(_) => self.reject(
                span,
                "`Promise` needs the runtime scheduler, which is turned off by `\"runtime\": \"none\"`",
                "needs the runtime scheduler",
                None,
            ),
            Type::Channel(_) => self.reject(
                span,
                "`Channel` needs the runtime scheduler, which is turned off by `\"runtime\": \"none\"`",
                "needs the runtime scheduler",
                None,
            ),
            Type::Shared(_) | Type::Weak(_) => self.reject(
                span,
                "`Shared` needs the runtime allocator, which is turned off by `\"runtime\": \"none\"`",
                "needs the runtime allocator",
                None,
            ),
            Type::TaskGroup => self.reject(
                span,
                "`TaskGroup` needs the runtime scheduler, which is turned off by `\"runtime\": \"none\"`",
                "needs the runtime scheduler",
                None,
            ),
            Type::FixedArray(fixed) => {
                self.check_type_seen(self.types.fixed_element(fixed), span, false, seen);
            }
            Type::Optional(optional) => {
                self.check_type_seen(self.types.inner(optional), span, allow_interface, seen);
            }
            Type::Union(union) => {
                for &member in self.types.members(union) {
                    self.check_type_seen(member, span, false, seen);
                }
            }
            Type::View(array, _) => {
                self.check_type_seen(self.types.element(array), span, false, seen);
            }
            Type::Pointer(pointer) => {
                self.check_type_seen(self.types.pointee(pointer), span, false, seen);
            }
            _ => {}
        }
    }

    fn stmt(&mut self, id: StmtId) {
        let span = self.tree.stmt_span(id);
        match self.tree.stmt(id) {
            Stmt::Error | Stmt::Empty | Stmt::Break | Stmt::Continue | Stmt::ExportList { .. } => {}
            Stmt::Expr(expr) => self.expr(*expr, false),
            Stmt::Block(stmts) | Stmt::Unsafe(stmts) => {
                for &stmt in stmts {
                    self.stmt(stmt);
                }
            }
            Stmt::Import(import) => {
                if let Ok(module) = literal::string(self.tree.text(import.source))
                    && module.starts_with("std/")
                    && !matches!(module.as_str(), "std/math" | "std/mem")
                {
                    self.reject(
                        span,
                        format!(
                            "`{module}` needs the runtime, which is turned off by `\"runtime\": \"none\"`"
                        ),
                        "needs the runtime",
                        Some("only `std/math` and `std/mem` are available without the runtime"),
                    );
                }
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                self.expr(*condition, false);
                self.stmt(*then);
                if let Some(otherwise) = otherwise {
                    self.stmt(*otherwise);
                }
            }
            Stmt::For {
                init,
                condition,
                step,
                body,
            } => {
                if let Some(init) = init {
                    self.stmt(*init);
                }
                if let Some(condition) = condition {
                    self.expr(*condition, false);
                }
                if let Some(step) = step {
                    self.expr(*step, false);
                }
                self.stmt(*body);
            }
            Stmt::ForOf {
                is_await,
                pattern,
                iterable,
                body,
                ..
            } => {
                if *is_await {
                    self.reject(
                        span,
                        "`for await` needs the runtime scheduler, which is turned off by `\"runtime\": \"none\"`",
                        "needs the runtime scheduler",
                        None,
                    );
                }
                if self.types.used_as(*iterable) == Type::String {
                    self.reject(
                        self.tree.expr_span(*iterable),
                        "iterating over a `string` needs the runtime",
                        "needs the runtime",
                        None,
                    );
                }
                self.pattern(*pattern);
                self.expr(*iterable, false);
                self.stmt(*body);
            }
            Stmt::While { condition, body } | Stmt::DoWhile { body, condition } => {
                self.expr(*condition, false);
                self.stmt(*body);
            }
            Stmt::Switch { subject, cases } => {
                self.expr(*subject, false);
                for case in cases {
                    if let Some(test) = case.test {
                        self.expr(test, false);
                    }
                    for &stmt in &case.body {
                        self.stmt(stmt);
                    }
                }
            }
            Stmt::Return(value) => {
                if let Some(value) = value {
                    self.expr(*value, false);
                }
            }
            Stmt::Item(item) => match &item.kind {
                ItemKind::Variable { declarators, .. } => {
                    for declarator in declarators {
                        self.pattern(declarator.pattern);
                        if let Some(init) = declarator.init {
                            self.expr(init, false);
                        }
                    }
                }
                ItemKind::Function { function, .. } => {
                    self.function(*function, span);
                }
                ItemKind::Class(class) => {
                    for member in &class.members {
                        match &member.node {
                            ClassMember::Field { init, .. } => {
                                if let Some(init) = init {
                                    self.expr(*init, false);
                                }
                            }
                            ClassMember::Method { function, .. } => {
                                self.function(*function, member.place.0);
                            }
                        }
                    }
                }
                ItemKind::TypeAlias { ty, .. } => {
                    self.type_annotation(*ty);
                }
                ItemKind::Interface { members, .. } => {
                    for member in members {
                        if let TypeMember::Field { ty, .. } = &member.node {
                            self.type_annotation(*ty);
                        }
                    }
                }
                ItemKind::Enum { members, .. } => {
                    for member in members {
                        if let Some(value) = member.node.value {
                            self.expr(value, false);
                        }
                    }
                }
            },
        }
    }

    fn type_annotation(&mut self, id: jolt_syntax::syntax::TypeId) {
        let span = self.tree.type_span(id);
        match self.tree.ty(id) {
            jolt_syntax::syntax::Type::Array(_) => self.reject(
                span,
                "growable arrays need the runtime allocator, which is turned off by `\"runtime\": \"none\"`",
                "needs the runtime allocator",
                Some("use a fixed-size array `Array<T, N>` instead"),
            ),
            jolt_syntax::syntax::Type::Name { path, args } => {
                if path.len() == 1 {
                    let name = self.tree.text(path[0].symbol);
                    match name {
                        "Bytes" | "Map" | "Set" | "Promise" | "Channel" | "Shared" | "Weak"
                        | "TaskGroup" => self.reject(
                            span,
                            format!(
                                "`{name}` needs the runtime, which is turned off by `\"runtime\": \"none\"`"
                            ),
                            "needs the runtime",
                            (name == "Bytes")
                                .then_some("use a fixed-size array `Array<u8, N>` instead"),
                        ),
                        _ => {}
                    }
                }
                for &arg in args {
                    self.type_annotation(arg);
                }
            }
            jolt_syntax::syntax::Type::Object(members) => {
                for member in members {
                    if let TypeMember::Field { ty, .. } = &member.node {
                        self.type_annotation(*ty);
                    }
                }
            }
            jolt_syntax::syntax::Type::Tuple(items) | jolt_syntax::syntax::Type::Union(items) => {
                for &item in items {
                    self.type_annotation(item);
                }
            }
            jolt_syntax::syntax::Type::FixedArray { element, .. }
            | jolt_syntax::syntax::Type::Optional(element) => {
                self.type_annotation(*element);
            }
            jolt_syntax::syntax::Type::Function { params, result, .. } => {
                for param in params {
                    if let Some(ty) = param.ty {
                        self.type_annotation(ty);
                    }
                }
                self.type_annotation(result.ty);
            }
            jolt_syntax::syntax::Type::Error
            | jolt_syntax::syntax::Type::Null
            | jolt_syntax::syntax::Type::Bool(_)
            | jolt_syntax::syntax::Type::Number(_)
            | jolt_syntax::syntax::Type::String(_) => {}
        }
    }

    fn pattern(&mut self, id: PatternId) {
        let span = self.tree.pattern_span(id);
        if let Some(var) = self.names.binding(id) {
            self.check_type(self.types.variable(var), span, false);
        }
        match self.tree.pattern(id) {
            Pattern::Error | Pattern::Name(_) | Pattern::This => {}
            Pattern::Object { fields, rest } => {
                for field in fields {
                    if let Some(var) = self.names.name_binding(id, field.key) {
                        self.check_type(self.types.variable(var), field.key.span, false);
                    }
                    if let Some(value) = field.value {
                        self.pattern(value);
                    }
                    if let Some(default) = field.default {
                        self.expr(default, false);
                    }
                }
                if let Some(rest) = rest
                    && let Some(var) = self.names.name_binding(id, *rest)
                {
                    self.check_type(self.types.variable(var), rest.span, false);
                }
            }
            Pattern::Array { elements, rest } => {
                for element in elements.iter().flatten() {
                    self.pattern(element.pattern);
                    if let Some(default) = element.default {
                        self.expr(default, false);
                    }
                }
                if let Some(rest) = rest {
                    self.pattern(*rest);
                }
            }
        }
    }

    fn function(&mut self, id: FunctionId, span: Span) {
        let function = self.tree.function(id);
        if function.is_async {
            self.reject(
                span,
                "`async` functions need the runtime scheduler, which is turned off by `\"runtime\": \"none\"`",
                "needs the runtime scheduler",
                None,
            );
        }
        let allow_interface = self.types.is_copied(id);
        for (index, param) in function.params.iter().enumerate() {
            let param_span = param.ty.map_or_else(
                || self.tree.pattern_span(param.pattern),
                |ty| self.tree.type_span(ty),
            );
            if let Some(&ty) = self.types.params(id).get(index) {
                self.check_type(ty, param_span, allow_interface);
            }
            if let Some(default) = param.default {
                self.expr(default, false);
            }
        }
        let result_span = function
            .result
            .as_ref()
            .map_or(span, |result| self.tree.type_span(result.ty));
        self.check_type(self.types.result(id), result_span, false);
        match function.body {
            FunctionBody::None => {}
            FunctionBody::Block(body) => self.stmt(body),
            FunctionBody::Expr(body) => self.expr(body, false),
        }
    }

    fn args(&mut self, args: &[Argument], lent_callbacks: bool) {
        for arg in args {
            self.expr(arg.value, lent_callbacks);
        }
    }

    fn expr(&mut self, id: ExprId, lent_callback: bool) {
        let span = self.tree.expr_span(id);
        match self.tree.expr(id) {
            Expr::Error
            | Expr::This
            | Expr::Null
            | Expr::Bool(_)
            | Expr::Number(_)
            | Expr::String(_) => {}
            Expr::Name(_) => {
                if matches!(
                    self.names.definition(id),
                    Some(Definition::Global(Global::Console))
                ) {
                    self.reject(
                        span,
                        "`console` needs the runtime, which is turned off by `\"runtime\": \"none\"`",
                        "needs the runtime",
                        Some("declare an `@extern(\"C\")` function to write output"),
                    );
                }
            }
            Expr::Template { values, .. } => {
                self.reject(
                    span,
                    "template strings build new text on the heap and need the runtime",
                    "needs the runtime allocator",
                    None,
                );
                for &value in values {
                    self.expr(value, false);
                }
            }
            Expr::Array(elements) => {
                if matches!(self.types.of(id), Type::Array(_)) {
                    self.reject(
                        span,
                        "growable arrays need the runtime allocator, which is turned off by `\"runtime\": \"none\"`",
                        "needs the runtime allocator",
                        Some("give it a fixed-size array type like `Array<T, N>`"),
                    );
                }
                self.args(elements, false);
            }
            Expr::Object(properties) => {
                for property in properties {
                    match &property.node {
                        Property::Field { name, value } => {
                            if let PropertyName::Computed(key) = name {
                                self.expr(*key, false);
                            }
                            self.expr(*value, false);
                        }
                        Property::Shorthand { value, .. } | Property::Spread(value) => {
                            self.expr(*value, false);
                        }
                        Property::Method { function, .. } => {
                            self.function(*function, property.place.0);
                        }
                    }
                }
            }
            Expr::Function(function) => {
                if !lent_callback && !self.names.captures(*function).is_empty() {
                    self.reject(
                        span,
                        "a closure that captures variables and is kept needs the runtime allocator",
                        "needs the runtime allocator",
                        None,
                    );
                }
                self.function(*function, span);
            }
            Expr::Unary { op, operand } => {
                if *op == UnaryOp::Await {
                    self.reject(
                        span,
                        "`await` needs the runtime scheduler, which is turned off by `\"runtime\": \"none\"`",
                        "needs the runtime scheduler",
                        None,
                    );
                }
                self.expr(*operand, false);
            }
            Expr::Postfix { operand, .. } => self.expr(*operand, false),
            Expr::Binary { op, left, right } => {
                match op {
                    BinaryOp::Add if self.types.of(id) == Type::String => self.reject(
                        span,
                        "joining strings builds new text on the heap and needs the runtime",
                        "needs the runtime allocator",
                        None,
                    ),
                    BinaryOp::Power => self.reject(
                        span,
                        "exponentiation `**` needs the runtime",
                        "needs the runtime",
                        None,
                    ),
                    BinaryOp::Equal
                    | BinaryOp::NotEqual
                    | BinaryOp::Less
                    | BinaryOp::Greater
                    | BinaryOp::LessEqual
                    | BinaryOp::GreaterEqual
                        if self.types.used_as(*left) == Type::String
                            || self.types.used_as(*right) == Type::String =>
                    {
                        self.reject(
                            span,
                            "comparing `string` values needs the runtime",
                            "needs the runtime",
                            None,
                        );
                    }
                    _ => {}
                }
                self.expr(*left, false);
                self.expr(*right, false);
            }
            Expr::Assign { op, target, value } => {
                if let AssignOp::Binary(BinaryOp::Add) = op
                    && self.types.of(*target) == Type::String
                {
                    self.reject(
                        span,
                        "joining strings builds new text on the heap and needs the runtime",
                        "needs the runtime allocator",
                        None,
                    );
                }
                if let AssignOp::Binary(BinaryOp::Power) = op {
                    self.reject(
                        span,
                        "exponentiation `**=` needs the runtime",
                        "needs the runtime",
                        None,
                    );
                }
                self.expr(*target, false);
                self.expr(*value, false);
            }
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.expr(*condition, false);
                self.expr(*then, false);
                self.expr(*otherwise, false);
            }
            Expr::As { value, ty } => {
                self.expr(*value, false);
                self.type_annotation(*ty);
            }
            Expr::Catch { call, handler } => {
                self.expr(*call, false);
                match handler {
                    CatchHandler::Fallback(expr) => self.expr(*expr, false),
                    CatchHandler::Block { body, .. } => self.stmt(*body),
                    CatchHandler::Arrow(function) => self.function(*function, span),
                }
            }
            Expr::Member { object, .. } => self.expr(*object, false),
            Expr::Index { object, index, .. } => {
                self.expr(*object, false);
                self.expr(*index, false);
            }
            Expr::Call { callee, args, .. } => {
                if self.names.is_panic(self.tree, id) {
                    self.reject(
                        span,
                        "`panic` needs the runtime, which is turned off by `\"runtime\": \"none\"`",
                        "needs the runtime",
                        None,
                    );
                } else if self.names.is_spawn(self.tree, *callee) {
                    self.reject(
                        span,
                        "`spawn` needs the runtime scheduler, which is turned off by `\"runtime\": \"none\"`",
                        "needs the runtime scheduler",
                        None,
                    );
                } else if self.names.waits_together(self.tree, *callee).is_some() {
                    self.reject(
                        span,
                        "waiting on tasks needs the runtime scheduler, which is turned off by `\"runtime\": \"none\"`",
                        "needs the runtime scheduler",
                        None,
                    );
                } else if self.names.library_called(self.tree, *callee) == Some("isolate") {
                    self.reject(
                        span,
                        "`isolate` needs the runtime, which is turned off by `\"runtime\": \"none\"`",
                        "needs the runtime",
                        None,
                    );
                } else if let Some((base, member)) = self.names.library_member(self.tree, *callee) {
                    let member_name = self.tree.text(member.symbol);
                    if (base == "Number" && matches!(member_name, "parse" | "isInteger"))
                        || (base == "Math"
                            && matches!(
                                member_name,
                                "round"
                                    | "sign"
                                    | "cbrt"
                                    | "tan"
                                    | "asin"
                                    | "acos"
                                    | "atan"
                                    | "atan2"
                                    | "hypot"
                                    | "pow"
                            ))
                        || matches!(
                            base,
                            "Promise" | "Shared" | "TaskGroup" | "Channel" | "Map" | "Set"
                        )
                    {
                        self.reject(
                            span,
                            format!("`{base}.{member_name}` needs the runtime"),
                            "needs the runtime",
                            None,
                        );
                    }
                } else if let Expr::Member { object, name, .. } = self.tree.expr(*callee) {
                    let method = self.tree.text(name.symbol);
                    if self.types.used_as(*object) == Type::String {
                        self.reject(
                            span,
                            format!("string method `{method}` needs the runtime"),
                            "needs the runtime",
                            None,
                        );
                    } else if matches!(method, "toString" | "toFixed" | "parse") {
                        self.reject(
                            span,
                            format!("`{method}` needs the runtime"),
                            "needs the runtime",
                            None,
                        );
                    }
                }
                if let Some(Definition::Builtin(
                    Builtin::MemAlloc | Builtin::MemRealloc | Builtin::MemFree,
                )) = self.names.definition(*callee)
                {
                    self.reject(
                        span,
                        "heap allocation needs the runtime, which is turned off by `\"runtime\": \"none\"`",
                        "needs the runtime",
                        Some("use `Arena.fromBuffer(ptr, size)` for freestanding memory"),
                    );
                }
                self.expr(*callee, false);
                self.args(args, true);
            }
            Expr::New { callee, args, .. } => {
                if self.names.definition(*callee) == Some(Definition::Builtin(Builtin::Arena)) {
                    self.reject(
                        span,
                        "`new Arena(...)` allocates on the heap and needs the runtime",
                        "needs the runtime",
                        Some("use `Arena.fromBuffer(ptr, size)` with a stack or static buffer"),
                    );
                }
                self.expr(*callee, false);
                self.args(args, false);
            }
        }
        self.check_type(self.types.of(id), span, false);
        self.check_type(self.types.used_as(id), span, false);
    }
}
