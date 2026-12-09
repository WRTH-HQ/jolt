//! Statements and declarations.

use super::doc::{self, Doc};
use super::formatter::Formatter;
use super::function;
use crate::source::Span;
use crate::syntax::{
    Case, Class, ClassMember, Declarator, EnumMember, FunctionKind, Import, ImportName,
    ImportNames, Item, ItemKind, Placed, Stmt, StmtId, TypeId, VariableKind,
};

/// `{`, the lines indented, `}`.
fn braces(lines: Vec<Doc>) -> Doc {
    if lines.is_empty() {
        return doc::text("{}");
    }
    let mut inside = vec![Doc::HardLine];
    inside.extend(lines);
    doc::concat(vec![
        doc::text("{"),
        doc::indent(doc::concat(inside)),
        Doc::HardLine,
        doc::text("}"),
    ])
}

impl<'s> Formatter<'s> {
    pub(super) fn statement(&mut self, id: StmtId) -> Doc {
        let tree = self.tree;
        let span = tree.stmt_span(id);
        match tree.stmt(id) {
            Stmt::Error => doc::text(""),
            Stmt::Empty => doc::text(";"),
            Stmt::Expr(expr) => {
                let expr = self.statement_expr(*expr);
                doc::concat(vec![expr, doc::text(";")])
            }
            Stmt::Block(statements) => {
                self.block(statements, Span::new(span.start + 1, span.end - 1))
            }
            Stmt::Unsafe(statements) => {
                let open = self.find(span.start, '{');
                let block = self.block(statements, Span::new(open + 1, span.end - 1));
                doc::concat(vec![doc::text("unsafe "), block])
            }
            Stmt::Item(item) => self.item(item, span),
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                let mut parts = vec![
                    doc::text("if "),
                    self.condition(*condition),
                    self.body(*then),
                ];
                if let Some(otherwise) = otherwise {
                    if matches!(tree.stmt(*then), Stmt::Block(_)) {
                        parts.push(doc::text(" else"));
                    } else {
                        parts.extend([Doc::HardLine, doc::text("else")]);
                    }
                    if matches!(tree.stmt(*otherwise), Stmt::If { .. }) {
                        parts.extend([doc::text(" "), self.statement(*otherwise)]);
                    } else {
                        parts.push(self.body(*otherwise));
                    }
                }
                doc::concat(parts)
            }
            Stmt::For {
                init,
                condition,
                step,
                body,
            } => {
                let mut clauses = Vec::new();
                match init.map(|init| tree.stmt(init)) {
                    Some(Stmt::Item(item)) => {
                        if let ItemKind::Variable { kind, declarators } = &item.kind {
                            clauses.push(self.variable(*kind, declarators));
                        }
                    }
                    Some(Stmt::Expr(expr)) => clauses.push(self.expr(*expr)),
                    _ => {}
                }
                clauses.push(doc::text(";"));
                if let Some(condition) = condition {
                    clauses.extend([Doc::Line, self.expr(*condition)]);
                }
                clauses.push(doc::text(";"));
                if let Some(step) = step {
                    clauses.extend([Doc::Line, self.expr(*step)]);
                }
                let clauses = doc::bracketed("(", clauses, ")", false);
                doc::concat(vec![doc::text("for "), clauses, self.body(*body)])
            }
            Stmt::ForOf {
                is_await,
                kind,
                pattern,
                iterable,
                body,
            } => {
                let mut parts = vec![doc::text(if *is_await { "for await (" } else { "for (" })];
                parts.push(doc::text(variable_word(*kind)));
                parts.push(self.pattern(*pattern));
                parts.push(doc::text(" of "));
                parts.push(self.expr(*iterable));
                parts.push(doc::text(")"));
                parts.push(self.body(*body));
                doc::concat(parts)
            }
            Stmt::While { condition, body } => {
                let condition = self.condition(*condition);
                doc::concat(vec![doc::text("while "), condition, self.body(*body)])
            }
            Stmt::DoWhile { body, condition } => {
                let body = self.statement(*body);
                let condition = self.condition(*condition);
                doc::concat(vec![
                    doc::text("do "),
                    body,
                    doc::text(" while "),
                    condition,
                    doc::text(";"),
                ])
            }
            Stmt::Switch { subject, cases } => {
                let subject_end = tree.expr_span(*subject).end;
                let subject = self.condition(*subject);
                let open = self.find(subject_end, '{');
                let cases = self.lines(
                    cases,
                    Span::new(open + 1, span.end - 1),
                    |_, case| case.place.0,
                    Self::case,
                );
                doc::concat(vec![
                    doc::text("switch "),
                    subject,
                    doc::text(" "),
                    braces(cases),
                ])
            }
            Stmt::Return(None) => doc::text("return;"),
            Stmt::Return(Some(value)) => {
                let value = self.expr(*value);
                doc::concat(vec![doc::text("return "), value, doc::text(";")])
            }
            Stmt::Break => doc::text("break;"),
            Stmt::Continue => doc::text("continue;"),
            Stmt::Import(import) => self.import(import),
            Stmt::ExportList { names, source } => {
                let mut parts = vec![doc::text("export "), self.import_names(names)];
                if let Some(source) = source {
                    parts.extend([doc::text(" from "), self.symbol(*source)]);
                }
                parts.push(doc::text(";"));
                doc::concat(parts)
            }
        }
    }

    fn block(&mut self, statements: &'s [StmtId], inside: Span) -> Doc {
        let lines = self.lines(
            statements,
            inside,
            |formatter, &statement| formatter.tree.stmt_span(statement),
            |formatter, &statement| formatter.statement(statement),
        );
        braces(lines)
    }

    /// The statement that an `if` or a loop runs, with the space or line
    /// break in front of it.
    fn body(&mut self, id: StmtId) -> Doc {
        match self.tree.stmt(id) {
            Stmt::Block(_) => doc::concat(vec![doc::text(" "), self.statement(id)]),
            Stmt::Empty => doc::text(";"),
            _ => {
                let statement = self.statement(id);
                doc::group(doc::indent(doc::concat(vec![Doc::Line, statement])))
            }
        }
    }

    fn case(&mut self, case: &'s Case) -> Doc {
        let tree = self.tree;
        let mut parts = Vec::new();
        let mut lower = case.place.0.start;
        match case.test {
            Some(test) => {
                parts.extend([doc::text("case "), self.expr(test), doc::text(":")]);
                lower = tree.expr_span(test).end;
            }
            None => parts.push(doc::text("default:")),
        }
        if let [only] = case.body.as_slice()
            && matches!(tree.stmt(*only), Stmt::Block(_))
            && !self.comment_before(tree.stmt_span(*only).start)
        {
            parts.extend([doc::text(" "), self.statement(*only)]);
            return doc::concat(parts);
        }
        let lines = self.lines(
            &case.body,
            Span::new(lower, case.place.0.end),
            |formatter, &statement| formatter.tree.stmt_span(statement),
            |formatter, &statement| formatter.statement(statement),
        );
        if !lines.is_empty() {
            let mut inside = vec![Doc::HardLine];
            inside.extend(lines);
            parts.push(doc::indent(doc::concat(inside)));
        }
        doc::concat(parts)
    }

    fn import(&mut self, import: &Import) -> Doc {
        let mut parts = vec![doc::text("import ")];
        match &import.names {
            ImportNames::Named(names) => parts.push(self.import_names(names)),
            ImportNames::Namespace(name) => parts.extend([doc::text("* as "), self.name(*name)]),
            ImportNames::Default(name) => parts.push(self.name(*name)),
        }
        parts.extend([doc::text(" from "), self.symbol(import.source)]);
        if !import.attributes.is_empty() {
            let mut attributes = Vec::new();
            for (key, value) in &import.attributes {
                attributes.push(doc::concat(vec![
                    self.name(*key),
                    doc::text(": "),
                    self.symbol(*value),
                ]));
            }
            parts.push(doc::text(" with "));
            parts.push(doc::bracketed(
                "{",
                doc::separated(attributes, ",", true),
                "}",
                true,
            ));
        }
        parts.push(doc::text(";"));
        doc::concat(parts)
    }

    /// `{ a, b as c }` in an import or an export.
    fn import_names(&mut self, names: &[ImportName]) -> Doc {
        let mut items = Vec::new();
        for name in names {
            let mut parts = vec![self.name(name.name)];
            if let Some(alias) = name.alias {
                parts.extend([doc::text(" as "), self.name(alias)]);
            }
            items.push(doc::concat(parts));
        }
        doc::bracketed("{", doc::separated(items, ",", true), "}", true)
    }

    fn item(&mut self, item: &'s Item, span: Span) -> Doc {
        let tree = self.tree;
        let mut parts = Vec::new();
        let declared_name_start = match &item.kind {
            ItemKind::Variable { declarators, .. } => declarators
                .first()
                .map(|first| tree.pattern_span(first.pattern).start),
            ItemKind::Function { function, .. } => {
                tree.function(*function).name.map(|name| name.span.start)
            }
            ItemKind::Class(class) => Some(class.name.span.start),
            ItemKind::Interface { name, .. }
            | ItemKind::TypeAlias { name, .. }
            | ItemKind::Enum { name, .. } => Some(name.span.start),
        };
        for (index, attribute) in item.attributes.iter().enumerate() {
            parts.extend([doc::text("@"), self.name(attribute.name)]);
            let mut end = attribute.name.span.end;
            if let Some(last) = attribute.args.last() {
                let open = self.find(end, '(');
                let close = self.find(tree.expr_span(last.value).end, ')');
                parts.push(self.call_arguments(&attribute.args, Span::new(open + 1, close)));
                end = close + 1;
            }
            parts.extend(self.trailing_comment(end, span.end));
            parts.push(Doc::HardLine);
            let next_start = match item.attributes.get(index + 1) {
                Some(next) => Some(next.name.span.start),
                None => declared_name_start,
            };
            parts.extend(self.comments_before(next_start.unwrap_or(end)));
        }
        if item.exported {
            parts.push(doc::text("export "));
        }

        match &item.kind {
            ItemKind::Variable { kind, declarators } => {
                parts.extend([self.variable(*kind, declarators), doc::text(";")]);
            }
            ItemKind::Function { declared, function } => {
                let function = tree.function(*function);
                if *declared {
                    parts.push(doc::text("declare "));
                }
                if function.is_async {
                    parts.push(doc::text("async "));
                }
                parts.push(doc::text("function "));
                let mut lower = span.start;
                if let Some(name) = function.name {
                    parts.push(self.name(name));
                    lower = name.span.end;
                }
                parts.push(self.function_rest(function, lower));
                if *declared {
                    parts.push(doc::text(";"));
                }
            }
            ItemKind::Class(class) => parts.push(self.class(class, span)),
            ItemKind::Interface {
                name,
                type_params,
                extends,
                members,
            } => {
                parts.extend([doc::text("interface "), self.name(*name)]);
                parts.push(self.type_params(type_params));
                let mut header_end = self.type_params_end(type_params).unwrap_or(name.span.end);
                if let Some(&last) = extends.last() {
                    parts.push(doc::text(" extends "));
                    parts.push(self.type_names(extends));
                    header_end = tree.type_span(last).end;
                }
                let open = self.find(header_end, '{');
                let members = self.lines(
                    members,
                    Span::new(open + 1, span.end - 1),
                    |_, member| member.place.0,
                    |formatter, member| {
                        doc::concat(vec![formatter.type_member(member), doc::text(";")])
                    },
                );
                parts.extend([doc::text(" "), braces(members)]);
            }
            ItemKind::TypeAlias {
                name,
                type_params,
                ty,
            } => {
                parts.extend([doc::text("type "), self.name(*name)]);
                parts.push(self.type_params(type_params));
                parts.extend([self.aliased_type(*ty), doc::text(";")]);
            }
            ItemKind::Enum {
                name,
                stored_as,
                members,
            } => {
                parts.extend([doc::text("enum "), self.name(*name)]);
                let mut before_open = name.span.end;
                if let Some(stored_as) = *stored_as {
                    parts.extend([doc::text(": "), self.ty(stored_as)]);
                    before_open = self.tree.type_span(stored_as).end;
                }
                parts.push(doc::text(" "));
                let open = self.find(before_open, '{');
                let members = self.lines(
                    members,
                    Span::new(open + 1, span.end - 1),
                    |_, member| member.place.0,
                    Self::enum_member,
                );
                parts.push(braces(members));
            }
        }
        doc::concat(parts)
    }

    /// `const a = 1, b = 2`, without the `;`.
    fn variable(&mut self, kind: VariableKind, declarators: &[Declarator]) -> Doc {
        let mut items = Vec::new();
        for declarator in declarators {
            let mut parts = vec![self.pattern(declarator.pattern)];
            if let Some(ty) = declarator.ty {
                parts.extend([doc::text(": "), self.ty(ty)]);
            }
            if let Some(init) = declarator.init {
                parts.extend([doc::text(" ="), self.assigned(init)]);
            }
            items.push(doc::concat(parts));
        }
        let mut items = items.into_iter();
        let mut parts = vec![doc::text(variable_word(kind))];
        parts.extend(items.next());
        let rest: Vec<Doc> = items
            .flat_map(|item| [doc::text(","), Doc::Line, item])
            .collect();
        parts.push(doc::indent(doc::concat(rest)));
        doc::group(doc::concat(parts))
    }

    fn class(&mut self, class: &'s Class, span: Span) -> Doc {
        let tree = self.tree;
        let mut parts = vec![doc::text("class "), self.name(class.name)];
        parts.push(self.type_params(&class.type_params));
        let mut header_end = self
            .type_params_end(&class.type_params)
            .unwrap_or(class.name.span.end);
        if let Some(&last) = class.implements.last() {
            parts.push(doc::text(" implements "));
            parts.push(self.type_names(&class.implements));
            header_end = tree.type_span(last).end;
        }
        let open = self.find(header_end, '{');
        let members = self.lines(
            &class.members,
            Span::new(open + 1, span.end - 1),
            |_, member| member.place.0,
            Self::class_member,
        );
        parts.extend([doc::text(" "), braces(members)]);
        doc::concat(parts)
    }

    /// `A, B` after `implements` or `extends`.
    fn type_names(&mut self, types: &[TypeId]) -> Doc {
        let mut parts = Vec::new();
        for (index, &ty) in types.iter().enumerate() {
            if index > 0 {
                parts.push(doc::text(", "));
            }
            parts.push(self.ty(ty));
        }
        doc::concat(parts)
    }

    fn class_member(&mut self, member: &'s Placed<ClassMember>) -> Doc {
        match &member.node {
            ClassMember::Field {
                modifiers,
                name,
                ty,
                init,
            } => {
                let mut parts = vec![doc::text(&function::modifiers(*modifiers))];
                parts.push(self.property_name(name));
                if let Some(ty) = ty {
                    parts.extend([doc::text(": "), self.ty(*ty)]);
                }
                if let Some(init) = init {
                    parts.extend([doc::text(" ="), self.assigned(*init)]);
                }
                parts.push(doc::text(";"));
                doc::concat(parts)
            }
            ClassMember::Method {
                modifiers,
                name,
                function,
            } => {
                let function = self.tree.function(*function);
                let mut parts = vec![doc::text(&function::modifiers(*modifiers))];
                match function.kind {
                    FunctionKind::Getter => parts.push(doc::text("get ")),
                    FunctionKind::Setter => parts.push(doc::text("set ")),
                    _ if function.is_async => parts.push(doc::text("async ")),
                    _ => {}
                }
                let lower = self.property_name_end(name).unwrap_or(member.place.0.start);
                parts.push(self.property_name(name));
                parts.push(self.function_rest(function, lower));
                doc::concat(parts)
            }
        }
    }

    fn enum_member(&mut self, member: &'s Placed<EnumMember>) -> Doc {
        let mut parts = vec![self.name(member.node.name)];
        if let Some(value) = member.node.value {
            parts.extend([doc::text(" = "), self.expr(value)]);
        }
        parts.push(doc::text(","));
        doc::concat(parts)
    }
}

fn variable_word(kind: VariableKind) -> &'static str {
    match kind {
        VariableKind::Const => "const ",
        VariableKind::Let => "let ",
    }
}
