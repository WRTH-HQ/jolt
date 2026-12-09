//! The checks on statements.

use std::mem;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::source::Span;
use crate::syntax::{
    Declarator, Expr, ExprId, Item, ItemKind, Pattern, Stmt, StmtId, VariableKind,
};

use super::checker::{Body, Checker};
use super::expression::Asked;
use super::narrowing::{NotNull, Path, Shown};
use super::object::Taker;
use super::ty::Type;

impl Checker<'_> {
    /// Checks a statement. Returns whether the statement after it can run.
    pub(super) fn stmt(&mut self, body: &mut Body, id: StmtId) -> bool {
        let span = self.tree.stmt_span(id);
        match self.tree.stmt(id) {
            Stmt::Error | Stmt::Empty => true,
            Stmt::Expr(expr) => {
                self.unused(body, *expr);
                true
            }
            Stmt::Block(stmts) => {
                let mut reaches_end = true;
                for &stmt in stmts {
                    reaches_end &= self.stmt(body, stmt);
                }
                reaches_end
            }
            Stmt::Item(item) => {
                self.local_item(body, id, item);
                true
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                self.condition(body, *condition, Asked::Test);
                let shown = self.shown(*condition);
                let before = body.not_null.clone();
                body.not_null.extend(shown.when_true);
                let then_ends = self.stmt(body, *then);
                let after_then = mem::replace(&mut body.not_null, before);
                body.not_null.extend(shown.when_false);
                let otherwise_ends = otherwise.is_none_or(|otherwise| self.stmt(body, otherwise));
                // What follows runs after whichever branch reaches its end.
                match (then_ends, otherwise_ends) {
                    (true, true) => body.not_null.retain(|path| after_then.contains(path)),
                    (true, false) => body.not_null = after_then,
                    (false, _) => {}
                }
                then_ends || otherwise_ends
            }
            Stmt::While {
                condition,
                body: inner,
            } => {
                let known = self.before_loop(body, &[Some(*condition)], *inner);
                self.condition(body, *condition, Asked::Test);
                let shown = self.shown(*condition);
                body.not_null.extend(shown.when_true);
                let left = self.loop_body(body, *inner);
                Self::after_loop(body, known, left, shown.when_false);
                left || !self.is_true(*condition)
            }
            Stmt::DoWhile {
                body: inner,
                condition,
            } => {
                let known = self.before_loop(body, &[Some(*condition)], *inner);
                let left = self.loop_body(body, *inner);
                // A `continue` comes here from anywhere in the body.
                body.not_null.clone_from(&known);
                self.condition(body, *condition, Asked::Test);
                Self::after_loop(body, known, left, self.shown(*condition).when_false);
                left || !self.is_true(*condition)
            }
            Stmt::For {
                init,
                condition,
                step,
                body: inner,
            } => {
                if let Some(init) = init {
                    self.stmt(body, *init);
                }
                let known = self.before_loop(body, &[*condition, *step], *inner);
                let mut shown = Shown::default();
                if let Some(condition) = condition {
                    self.condition(body, *condition, Asked::Test);
                    shown = self.shown(*condition);
                }
                body.not_null.extend(shown.when_true);
                let left = self.loop_body(body, *inner);
                // A `continue` comes to the step from anywhere in the body.
                body.not_null.clone_from(&known);
                if let Some(step) = step {
                    self.unused(body, *step);
                }
                Self::after_loop(body, known, left, shown.when_false);
                left || condition.is_some_and(|condition| !self.is_true(condition))
            }
            Stmt::Return(value) => {
                self.returned(body, span, *value);
                false
            }
            Stmt::Break => {
                match body.loops.last_mut() {
                    Some(left) => *left = true,
                    None => self.outside_loop(ErrorName::BreakOutsideLoop, span, "break"),
                }
                false
            }
            Stmt::Continue => {
                if body.loops.is_empty() {
                    self.outside_loop(ErrorName::ContinueOutsideLoop, span, "continue");
                }
                false
            }
            Stmt::Unsafe(_) => self.unbuilt_statement(span, "unsafe", "`unsafe` blocks"),
            Stmt::ForOf { .. } => self.unbuilt_statement(span, "for", "`for...of` loops"),
            Stmt::Switch { .. } => self.unbuilt_statement(span, "switch", "`switch`"),
            Stmt::Import(_) => self.unbuilt_statement(span, "import", "imports"),
            Stmt::ExportList { .. } => self.unbuilt_statement(span, "export", "export lists"),
        }
    }

    /// Reports a statement the checker does not handle, at its first word.
    fn unbuilt_statement(&mut self, span: Span, word: &str, what: &str) -> bool {
        let word_span = Span::new(span.start, span.start + word.len() as u32);
        self.unbuilt(word_span, what);
        true
    }

    /// Checks the body of a loop. Returns whether a `break` leaves the loop.
    fn loop_body(&mut self, body: &mut Body, inner: StmtId) -> bool {
        body.loops.push(false);
        self.stmt(body, inner);
        body.loops.pop().expect("pushed above")
    }

    /// Sets what is known after a loop: `known`, which the loop cannot
    /// change, and `when_false`, which its condition shows by being false,
    /// unless a `break` left the loop with the condition still true.
    // types #optional
    fn after_loop(body: &mut Body, known: NotNull, left: bool, when_false: Vec<Path>) {
        body.not_null = known;
        if !left {
            body.not_null.extend(when_false);
        }
    }

    fn is_true(&self, condition: ExprId) -> bool {
        matches!(self.tree.expr(condition), Expr::Bool(true))
    }

    // basics #loops
    fn outside_loop(&mut self, name: ErrorName, span: Span, word: &str) {
        self.diagnostics.push(Diagnostic::new(
            name,
            format!("`{word}` is used outside a loop"),
            span,
            "there is no loop around this".to_owned(),
        ));
    }

    fn local_item(&mut self, body: &mut Body, stmt: StmtId, item: &Item) {
        if let Some(attribute) = item.attributes.first() {
            self.unbuilt(attribute.name.span, "attributes");
            return;
        }
        match &item.kind {
            ItemKind::Variable { kind, declarators } => {
                for declarator in declarators {
                    self.declarator(body, *kind, declarator);
                }
            }
            ItemKind::Function { function, .. } => {
                let span = self.function_span(*function);
                self.unbuilt(span, "functions declared inside a function");
            }
            ItemKind::TypeAlias { name, .. } | ItemKind::Interface { name, .. } => {
                self.declared_type(stmt, name.span);
            }
            _ => self.unbuilt_item(item),
        }
    }

    // basics #variables
    fn declarator(&mut self, body: &mut Body, kind: VariableKind, declarator: &Declarator) {
        let tree = self.tree;
        let span = tree.pattern_span(declarator.pattern);
        let Pattern::Name(name) = tree.pattern(declarator.pattern) else {
            self.unbuilt(span, "declarations that take a value apart");
            return;
        };
        let name = tree.text(name.symbol);
        let written = declarator.ty.map(|ty| {
            let type_span = tree.type_span(ty);
            match self.written_type(ty) {
                Type::Void => (self.no_value_type(type_span), type_span),
                written => (written, type_span),
            }
        });
        let ty = match (written, declarator.init) {
            (Some((expected, type_span)), Some(init)) => {
                let fits = self.expect(body, init, expected, |described| {
                    (type_span, format!("`{name}` is declared as {described}"))
                });
                if fits {
                    self.takes(init, expected, Taker::Declaration);
                }
                expected
            }
            (None, Some(init)) => {
                let ty = self.value(body, init);
                self.takes(init, ty, Taker::Declaration);
                match self.resolve(ty) {
                    Type::Undecided(open) => {
                        self.decisions.mark_for_variable(open);
                        ty
                    }
                    Type::Null => self.null_needs_type(span, name),
                    _ => ty,
                }
            }
            (_, None) if kind == VariableKind::Const => {
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::ConstWithoutValue,
                        format!("the constant `{name}` has no value"),
                        span,
                        "a `const` is given its value where it is declared".to_owned(),
                    )
                    .with_help(format!(
                        "write `const {name} = ...`, or declare it with `let`"
                    )),
                );
                Type::Error
            }
            (_, None) => self.unbuilt(span, "variables declared without a value"),
        };
        if let Some(variable) = self.names.binding(declarator.pattern) {
            self.variables.insert(variable, ty);
            if let Some(init) = declarator.init {
                self.given(body, Some(Path::variable(variable)), ty, init);
            }
        }
    }

    // basics #functions
    fn returned(&mut self, body: &mut Body, span: Span, value: Option<ExprId>) {
        let tree = self.tree;
        let name = self.function_name(body.function).to_owned();
        let source = body
            .result_source
            .zip(body.result)
            .map(|(source, result)| (source, self.result_source_label(body, result)));
        match (body.result, value) {
            (None, Some(value)) => {
                let ty = self.expr(body, value);
                self.takes(value, ty, Taker::Return);
                body.result = Some(ty);
                body.result_source = Some(tree.expr_span(value));
            }
            (None, None) => {
                body.result = Some(Type::Void);
                body.result_source = Some(span);
            }
            (Some(Type::Void), Some(value)) => {
                let found = self.expr(body, value);
                if matches!(found, Type::Void | Type::Error) {
                    return;
                }
                let found = self.resolve(found);
                let mut diagnostic = Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!(
                        "`{name}` returns nothing, and this `return` gives {}",
                        self.described(found)
                    ),
                    tree.expr_span(value),
                    format!("this is {}", self.described(found)),
                );
                if let Some((source, label)) = source {
                    diagnostic = diagnostic.with_secondary(source, label);
                }
                self.diagnostics.push(diagnostic);
            }
            (Some(expected), Some(value)) => {
                let fits = self.expect(body, value, expected, |described| {
                    source.unwrap_or((span, format!("`{name}` returns {described}")))
                });
                if fits {
                    self.takes(value, expected, Taker::Return);
                }
            }
            (Some(Type::Void | Type::Error), None) => {}
            (Some(expected), None) => {
                let expected = self.resolve(expected);
                let mut diagnostic = Diagnostic::new(
                    ErrorName::MissingReturn,
                    format!(
                        "`{name}` returns {}, and this `return` gives no value",
                        self.described(expected)
                    ),
                    span,
                    "a value is needed here".to_owned(),
                );
                if let Some((source, label)) = source {
                    diagnostic = diagnostic.with_secondary(source, label);
                }
                self.diagnostics.push(diagnostic);
            }
        }
    }
}
