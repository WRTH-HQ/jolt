//! LSP language features built on `jolt_sema::pipeline::Analysis` and `jolt_fmt`:
//! diagnostics, hover, go-to-definition, formatting, and completions.

use std::collections::HashSet;
use std::path::Path;

use jolt_sema::names::{Definition, TypeDefinition};
use jolt_sema::pipeline::{self, Analysis};
use jolt_sema::types::Type;
use jolt_syntax::project::{self, RuntimeMode};
use jolt_syntax::source::{SourceFile, Span};
use jolt_syntax::syntax::{Class, ItemKind, Stmt, StmtId};

use crate::json::Json;
use crate::protocol::{path_to_uri, span_to_range};

pub(crate) fn analyze_document(path: &Path, text: &str) -> Option<Analysis> {
    let start = path.parent().unwrap_or(path);
    let runtime = project::find(start)
        .ok()
        .flatten()
        .map_or(RuntimeMode::Default, |(_, cfg)| cfg.runtime);
    let source = SourceFile::new(path.to_string_lossy().into_owned(), text.to_owned())?;
    Some(pipeline::analyze(&source, runtime))
}

pub(crate) fn diagnostics_json(text: &str, analysis: &Analysis) -> Vec<Json> {
    let mut items = Vec::new();
    for diag in &analysis.diagnostics {
        // Only publish diagnostics belonging to the active buffer (not imported files).
        if diag.file().is_some() {
            continue;
        }
        let mut msg = diag.message().to_owned();
        if !diag.primary.text.is_empty() && diag.primary.text != msg {
            msg.push('\n');
            msg.push_str(&diag.primary.text);
        }
        if let Some(help) = diag.help_text() {
            msg.push_str("\nhelp: ");
            msg.push_str(help);
        }
        items.push(Json::obj(vec![
            ("range", span_to_range(text, diag.primary.span)),
            ("severity", Json::Number(1.0)),
            ("code", Json::String(diag.name.as_str().to_owned())),
            ("source", Json::String("jolt".to_owned())),
            ("message", Json::String(msg)),
        ]));
    }
    items
}

pub(crate) fn hover(text: &str, analysis: &Analysis, offset: u32) -> Option<Json> {
    let tree = analysis.tree.as_ref()?;
    let names = analysis.names.as_ref()?;
    let types = analysis.types.as_ref()?;

    // 1. Check variable declaration names (let/const/param).
    for (var_id, var) in names.variables() {
        if var.is_result {
            continue;
        }
        let span = var.name.span;
        if span.start < analysis.parts.file_end && offset >= span.start && offset <= span.end {
            let ty = types.variable(var_id);
            if ty != Type::Error {
                let kind = if var.is_const { "const" } else { "let" };
                let label = format!(
                    "```ts\n{kind} {}: {}\n```",
                    tree.text(var.name.symbol),
                    types.format_type(tree, ty)
                );
                return Some(hover_card(text, span, &label));
            }
        }
    }

    // 2. Check tightest expression covering `offset`.
    let mut best_expr: Option<(Span, jolt_syntax::syntax::ExprId, Type)> = None;
    for (expr_id, ty) in types.expr_types() {
        if ty == Type::Error {
            continue;
        }
        let span = tree.expr_span(expr_id);
        if span.start < analysis.parts.file_end
            && offset >= span.start
            && offset <= span.end
            && best_expr.is_none_or(|(best, _, _)| span_len(span) < span_len(best))
        {
            best_expr = Some((span, expr_id, ty));
        }
    }
    if let Some((span, expr_id, ty)) = best_expr {
        let label = match names.definition(expr_id) {
            Some(Definition::Function(func_id)) => {
                format!("```ts\n{}\n```", format_function(tree, types, func_id))
            }
            Some(Definition::Variable(var_id)) => {
                let var = names.variable(var_id);
                let kw = if var.is_const { "const" } else { "let" };
                format!(
                    "```ts\n{kw} {}: {}\n```",
                    tree.text(var.name.symbol),
                    types.format_type(tree, ty)
                )
            }
            _ => format!("```ts\n{}\n```", types.format_type(tree, ty)),
        };
        return Some(hover_card(text, span, &label));
    }

    // 3. Check function declarations directly.
    for &stmt in tree.root() {
        if let Stmt::Item(item) = tree.stmt(stmt)
            && let ItemKind::Function { function, .. } = item.kind
            && let Some(name) = tree.function(function).name
            && name.span.start < analysis.parts.file_end
            && offset >= name.span.start
            && offset <= name.span.end
        {
            let label = format!("```ts\n{}\n```", format_function(tree, types, function));
            return Some(hover_card(text, name.span, &label));
        }
    }
    None
}

pub(crate) fn definition(
    entry_path: &Path,
    entry_text: &str,
    analysis: &Analysis,
    offset: u32,
) -> Option<Json> {
    let tree = analysis.tree.as_ref()?;
    let names = analysis.names.as_ref()?;

    // Tightest expression use under cursor.
    let mut best_expr: Option<(Span, Definition)> = None;
    for (expr_id, def) in names.expr_uses() {
        let span = tree.expr_span(expr_id);
        if span.start < analysis.parts.file_end
            && offset >= span.start
            && offset <= span.end
            && best_expr.is_none_or(|(best, _)| span_len(span) < span_len(best))
        {
            best_expr = Some((span, def));
        }
    }
    let target_span = if let Some((_, def)) = best_expr {
        match def {
            Definition::Variable(var_id) => Some(names.variable(var_id).name.span),
            Definition::Function(func_id) => tree.function(func_id).name.map(|n| n.span),
            Definition::Item(stmt) => item_name_span(tree, stmt),
            Definition::Global(_) | Definition::Builtin(_) => None,
        }
    } else {
        // Tightest type use under cursor.
        let mut best_type: Option<(Span, TypeDefinition)> = None;
        for (ty_id, def) in names.type_uses() {
            let span = tree.type_span(ty_id);
            if span.start < analysis.parts.file_end
                && offset >= span.start
                && offset <= span.end
                && best_type.is_none_or(|(best, _)| span_len(span) < span_len(best))
            {
                best_type = Some((span, def));
            }
        }
        match best_type {
            Some((_, TypeDefinition::Item(stmt))) => item_name_span(tree, stmt),
            _ => None,
        }
    }?;

    let entry_str = entry_path.to_string_lossy();
    let (file_path, local_start) = analysis.parts.locate(&entry_str, target_span.start)?;
    let local_end = local_start + (target_span.end.saturating_sub(target_span.start));
    let target_text = if file_path == entry_str {
        entry_text.to_owned()
    } else {
        std::fs::read_to_string(&file_path).ok()?
    };
    let uri = path_to_uri(Path::new(&file_path));
    Some(Json::obj(vec![
        ("uri", Json::String(uri)),
        (
            "range",
            span_to_range(&target_text, Span::new(local_start, local_end)),
        ),
    ]))
}

pub(crate) fn formatting(path: &Path, text: &str) -> Option<Vec<Json>> {
    let source = SourceFile::new(path.to_string_lossy().into_owned(), text.to_owned())?;
    let formatted = jolt_fmt::format(&source).ok()?;
    if formatted == text {
        return Some(Vec::new());
    }
    let full = Span::new(0, text.len() as u32);
    Some(vec![Json::obj(vec![
        ("range", span_to_range(text, full)),
        ("newText", Json::String(formatted)),
    ])])
}

pub(crate) fn completions(text: &str, analysis: Option<&Analysis>, offset: u32) -> Vec<Json> {
    let prefix = &text[..(offset as usize).min(text.len())];

    // 1. Inside `from "std/...` import path.
    if is_std_import_context(prefix) {
        return pipeline::std_module_names()
            .map(|name| completion_item(name, 9, Some("Jolt standard library")))
            .collect();
    }

    // 2. Member completions after `.` using the type of the expression before `.`.
    if let Some(analysis) = analysis
        && let Some(dot_offset) = dot_before_cursor(prefix)
        && let Some(items) = member_completions(analysis, dot_offset)
    {
        return items;
    }

    // 3. General scope completions: declarations, locals, keywords, globals.
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut push = |label: &str, kind: u32, detail: Option<String>| {
        if seen.insert(label.to_owned()) {
            out.push(completion_item(label, kind, detail.as_deref()));
        }
    };

    if let Some(analysis) = analysis
        && let Some(tree) = analysis.tree.as_ref()
    {
        for &stmt in tree.root() {
            if tree.stmt_span(stmt).start >= analysis.parts.file_end {
                break;
            }
            if let Stmt::Item(item) = tree.stmt(stmt) {
                match &item.kind {
                    ItemKind::Function { function, .. } => {
                        if let Some(name) = tree.function(*function).name {
                            let detail = analysis
                                .types
                                .as_ref()
                                .map(|types| format_function(tree, types, *function));
                            push(tree.text(name.symbol), 3, detail);
                        }
                    }
                    ItemKind::Class(Class { name, .. }) => {
                        push(tree.text(name.symbol), 7, Some("class".to_owned()));
                    }
                    ItemKind::Interface { name, .. } => {
                        push(tree.text(name.symbol), 8, Some("interface".to_owned()));
                    }
                    ItemKind::Enum { name, .. } => {
                        push(tree.text(name.symbol), 13, Some("enum".to_owned()));
                    }
                    ItemKind::TypeAlias { name, .. } => {
                        push(tree.text(name.symbol), 22, Some("type".to_owned()));
                    }
                    ItemKind::Variable { .. } => {}
                }
            }
        }
        if let Some(names) = analysis.names.as_ref() {
            for (var_id, var) in names.variables() {
                if var.is_result || var.name.span.start >= analysis.parts.file_end {
                    continue;
                }
                let detail = analysis
                    .types
                    .as_ref()
                    .map(|types| types.format_type(tree, types.variable(var_id)));
                push(tree.text(var.name.symbol), 6, detail);
            }
        }
    }

    for kw in [
        "async",
        "await",
        "boolean",
        "break",
        "catch",
        "class",
        "const",
        "continue",
        "else",
        "enum",
        "export",
        "false",
        "for",
        "function",
        "if",
        "implements",
        "import",
        "interface",
        "let",
        "mut",
        "new",
        "null",
        "number",
        "return",
        "string",
        "switch",
        "true",
        "try",
        "type",
        "unsafe",
        "void",
        "while",
    ] {
        push(kw, 14, None);
    }
    for global in [
        "Array",
        "Bytes",
        "Channel",
        "Err",
        "Map",
        "Math",
        "Number",
        "Ok",
        "Promise",
        "Result",
        "Set",
        "Shared",
        "TaskGroup",
        "View",
        "Weak",
        "console",
        "isolate",
        "panic",
        "spawn",
    ] {
        push(global, 6, Some("global".to_owned()));
    }
    out
}

fn member_completions(analysis: &Analysis, dot_offset: u32) -> Option<Vec<Json>> {
    let tree = analysis.tree.as_ref()?;
    let types = analysis.types.as_ref()?;
    let names = analysis.names.as_ref()?;

    // Find tightest expression ending right at or just before the dot.
    let mut best: Option<(Span, Type)> = None;
    for (expr_id, ty) in types.expr_types() {
        if ty == Type::Error {
            continue;
        }
        let span = tree.expr_span(expr_id);
        if span.end <= dot_offset
            && dot_offset.saturating_sub(span.end) <= 2
            && best.is_none_or(|(b, _)| {
                span.end > b.end || (span.end == b.end && span_len(span) < span_len(b))
            })
        {
            best = Some((span, ty));
        }
    }
    let (_, ty) = best?;
    let mut items = Vec::new();
    match ty {
        Type::Object(obj) => {
            for field in types.fields(obj) {
                items.push(completion_item(
                    tree.text(field.name),
                    5,
                    Some(&types.format_type(tree, field.ty)),
                ));
            }
            if let Some(class_stmt) = types.class_of(obj) {
                for method in names.methods() {
                    if names.class_of(method) == Some(class_stmt)
                        && !names.is_cleanup(method)
                        && let Some(name) = tree.function(method).name
                    {
                        items.push(completion_item(
                            tree.text(name.symbol),
                            2,
                            Some(&format_function(tree, types, method)),
                        ));
                    }
                }
            }
        }
        Type::Array(_) => {
            for m in [
                "length", "push", "pop", "shift", "unshift", "at", "slice", "view", "map",
                "filter", "sort", "reverse", "clone", "clear",
            ] {
                items.push(completion_item(m, 2, None));
            }
        }
        Type::String => {
            for m in [
                "isEmpty",
                "startsWith",
                "endsWith",
                "includes",
                "indexOf",
                "lastIndexOf",
                "trim",
                "toLowerCase",
                "toUpperCase",
                "split",
                "replace",
                "repeat",
                "padStart",
                "padEnd",
                "first",
                "clone",
            ] {
                items.push(completion_item(m, 2, None));
            }
        }
        _ => return None,
    }
    Some(items)
}

fn format_function(
    tree: &jolt_syntax::syntax::Tree,
    types: &jolt_sema::types::Types,
    func_id: jolt_syntax::syntax::FunctionId,
) -> String {
    let func = tree.function(func_id);
    let prefix = if func.is_async {
        "async function "
    } else {
        "function "
    };
    let name = func.name.map_or("<anonymous>", |n| tree.text(n.symbol));
    let param_types = types.params(func_id);
    let params: Vec<String> = func
        .params
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let ty_str = param_types
                .get(i)
                .map(|&t| types.format_type(tree, t))
                .unwrap_or_else(|| "unknown".to_owned());
            match tree.pattern(p.pattern) {
                jolt_syntax::syntax::Pattern::Name(n) => {
                    format!("{}: {ty_str}", tree.text(n.symbol))
                }
                _ => ty_str,
            }
        })
        .collect();
    let ret = types.format_type(tree, types.result(func_id));
    format!("{prefix}{name}({}): {ret}", params.join(", "))
}

fn item_name_span(tree: &jolt_syntax::syntax::Tree, stmt: StmtId) -> Option<Span> {
    let Stmt::Item(item) = tree.stmt(stmt) else {
        return None;
    };
    match &item.kind {
        ItemKind::Function { function, .. } => tree.function(*function).name.map(|n| n.span),
        ItemKind::Class(Class { name, .. })
        | ItemKind::Interface { name, .. }
        | ItemKind::Enum { name, .. }
        | ItemKind::TypeAlias { name, .. } => Some(name.span),
        ItemKind::Variable { .. } => Some(tree.stmt_span(stmt)),
    }
}

fn hover_card(text: &str, span: Span, markdown: &str) -> Json {
    Json::obj(vec![
        (
            "contents",
            Json::obj(vec![
                ("kind", Json::String("markdown".to_owned())),
                ("value", Json::String(markdown.to_owned())),
            ]),
        ),
        ("range", span_to_range(text, span)),
    ])
}

fn completion_item(label: &str, kind: u32, detail: Option<&str>) -> Json {
    let mut fields = vec![
        ("label", Json::String(label.to_owned())),
        ("kind", Json::Number(f64::from(kind))),
    ];
    if let Some(detail) = detail {
        fields.push(("detail", Json::String(detail.to_owned())));
    }
    Json::obj(fields)
}

fn is_std_import_context(prefix: &str) -> bool {
    let line = prefix.rsplit('\n').next().unwrap_or(prefix);
    line.contains("from \"std") || line.contains("from 'std")
}

fn dot_before_cursor(prefix: &str) -> Option<u32> {
    let trimmed = prefix.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    if trimmed.ends_with('.') {
        Some((trimmed.len() - 1) as u32)
    } else {
        None
    }
}

fn span_len(span: Span) -> u32 {
    span.end.saturating_sub(span.start)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SymbolTarget {
    Variable(jolt_sema::names::VariableId),
    Function(jolt_syntax::syntax::FunctionId),
    Item(StmtId),
}

fn target_at_offset(analysis: &Analysis, offset: u32) -> Option<SymbolTarget> {
    let tree = analysis.tree.as_ref()?;
    let names = analysis.names.as_ref()?;

    // 1. Check variable declaration names.
    for (var_id, var) in names.variables() {
        if var.is_result {
            continue;
        }
        let span = var.name.span;
        if span.start < analysis.parts.file_end && offset >= span.start && offset <= span.end {
            return Some(SymbolTarget::Variable(var_id));
        }
    }

    // 2. Check top-level item declarations.
    for &stmt in tree.root() {
        if let Some(span) = item_name_span(tree, stmt)
            && span.start < analysis.parts.file_end
            && offset >= span.start
            && offset <= span.end
        {
            if let Stmt::Item(item) = tree.stmt(stmt)
                && let ItemKind::Function { function, .. } = item.kind
            {
                return Some(SymbolTarget::Function(function));
            }
            return Some(SymbolTarget::Item(stmt));
        }
    }

    // 3. Tightest expression use under cursor.
    let mut best_expr: Option<(Span, Definition)> = None;
    for (expr_id, def) in names.expr_uses() {
        let span = tree.expr_span(expr_id);
        if span.start < analysis.parts.file_end
            && offset >= span.start
            && offset <= span.end
            && best_expr.is_none_or(|(best, _)| span_len(span) < span_len(best))
        {
            best_expr = Some((span, def));
        }
    }
    if let Some((_, def)) = best_expr {
        return match def {
            Definition::Variable(var_id) => Some(SymbolTarget::Variable(var_id)),
            Definition::Function(func_id) => Some(SymbolTarget::Function(func_id)),
            Definition::Item(stmt) => Some(SymbolTarget::Item(stmt)),
            Definition::Global(_) | Definition::Builtin(_) => None,
        };
    }

    // 4. Tightest type use under cursor.
    let mut best_type: Option<(Span, TypeDefinition)> = None;
    for (ty_id, def) in names.type_uses() {
        let span = tree.type_span(ty_id);
        if span.start < analysis.parts.file_end
            && offset >= span.start
            && offset <= span.end
            && best_type.is_none_or(|(best, _)| span_len(span) < span_len(best))
        {
            best_type = Some((span, def));
        }
    }
    match best_type {
        Some((_, TypeDefinition::Item(stmt))) => Some(SymbolTarget::Item(stmt)),
        _ => None,
    }
}

fn collect_target_spans(
    analysis: &Analysis,
    target: SymbolTarget,
    include_declaration: bool,
) -> Vec<Span> {
    let Some(tree) = analysis.tree.as_ref() else {
        return Vec::new();
    };
    let Some(names) = analysis.names.as_ref() else {
        return Vec::new();
    };
    let library_start = analysis.parts.library_start();
    let mut spans = Vec::new();
    let mut push_unique = |span: Span| {
        if span.start < library_start && !spans.contains(&span) {
            spans.push(span);
        }
    };

    if include_declaration {
        match target {
            SymbolTarget::Variable(var_id) => push_unique(names.variable(var_id).name.span),
            SymbolTarget::Function(func_id) => {
                if let Some(name) = tree.function(func_id).name {
                    push_unique(name.span);
                }
            }
            SymbolTarget::Item(stmt) => {
                if let Some(span) = item_name_span(tree, stmt) {
                    push_unique(span);
                }
            }
        }
    }

    for (expr_id, def) in names.expr_uses() {
        let matches = match (target, def) {
            (SymbolTarget::Variable(a), Definition::Variable(b)) => a == b,
            (SymbolTarget::Function(a), Definition::Function(b)) => a == b,
            (SymbolTarget::Item(a), Definition::Item(b)) => a == b,
            _ => false,
        };
        if matches {
            push_unique(tree.expr_span(expr_id));
        }
    }

    if let SymbolTarget::Item(stmt) = target {
        for (ty_id, def) in names.type_uses() {
            if matches!(def, TypeDefinition::Item(used) if used == stmt) {
                push_unique(tree.type_span(ty_id));
            }
        }
    }

    spans.sort_by_key(|s| (s.start, s.end));
    spans
}

fn locate_span_range(
    entry_path: &Path,
    entry_text: &str,
    analysis: &Analysis,
    span: Span,
) -> Option<(String, Json)> {
    let entry_str = entry_path.to_string_lossy();
    let (file_path, local_start) = analysis.parts.locate(&entry_str, span.start)?;
    let local_end = local_start + span.end.saturating_sub(span.start);
    let text = if file_path == entry_str {
        entry_text.to_owned()
    } else {
        std::fs::read_to_string(&file_path).ok()?
    };
    let uri = path_to_uri(Path::new(&file_path));
    Some((uri, span_to_range(&text, Span::new(local_start, local_end))))
}

pub(crate) fn references(
    entry_path: &Path,
    entry_text: &str,
    analysis: &Analysis,
    offset: u32,
    include_declaration: bool,
) -> Vec<Json> {
    let Some(target) = target_at_offset(analysis, offset) else {
        return Vec::new();
    };
    let mut locations = Vec::new();
    for span in collect_target_spans(analysis, target, include_declaration) {
        if let Some((uri, range)) = locate_span_range(entry_path, entry_text, analysis, span) {
            locations.push(Json::obj(vec![
                ("uri", Json::String(uri)),
                ("range", range),
            ]));
        }
    }
    locations
}

pub(crate) fn rename(
    entry_path: &Path,
    entry_text: &str,
    analysis: &Analysis,
    offset: u32,
    new_name: &str,
) -> Option<Json> {
    if new_name.is_empty() {
        return None;
    }
    let target = target_at_offset(analysis, offset)?;
    let spans = collect_target_spans(analysis, target, true);
    if spans.is_empty() {
        return None;
    }
    let mut by_uri: Vec<(String, Vec<Json>)> = Vec::new();
    for span in spans {
        let Some((uri, range)) = locate_span_range(entry_path, entry_text, analysis, span) else {
            continue;
        };
        let edit = Json::obj(vec![
            ("range", range),
            ("newText", Json::String(new_name.to_owned())),
        ]);
        if let Some((_, list)) = by_uri.iter_mut().find(|(u, _)| u == &uri) {
            list.push(edit);
        } else {
            by_uri.push((uri, vec![edit]));
        }
    }
    let changes = Json::Object(
        by_uri
            .into_iter()
            .map(|(uri, edits)| (uri, Json::Array(edits)))
            .collect(),
    );
    Some(Json::obj(vec![("changes", changes)]))
}

pub(crate) fn code_actions(
    uri: &str,
    text: &str,
    analysis: &Analysis,
    start_offset: u32,
    end_offset: u32,
) -> Vec<Json> {
    let mut actions = Vec::new();
    for diag in &analysis.diagnostics {
        if diag.file().is_some() {
            continue;
        }
        let dspan = diag.primary.span;
        if dspan.end < start_offset || dspan.start > end_offset {
            continue;
        }
        let Some((title, edits)) = diag.fix_edits() else {
            continue;
        };
        let text_edits: Vec<Json> = edits
            .iter()
            .map(|e| {
                Json::obj(vec![
                    ("range", span_to_range(text, e.span)),
                    ("newText", Json::String(e.replacement.clone())),
                ])
            })
            .collect();
        let edit = Json::obj(vec![(
            "changes",
            Json::Object(vec![(uri.to_owned(), Json::Array(text_edits))]),
        )]);
        actions.push(Json::obj(vec![
            ("title", Json::String(title.to_owned())),
            ("kind", Json::String("quickfix".to_owned())),
            ("edit", edit),
        ]));
    }
    actions
}

pub(crate) fn document_symbols(text: &str, analysis: &Analysis) -> Vec<Json> {
    let Some(tree) = analysis.tree.as_ref() else {
        return Vec::new();
    };
    let mut symbols = Vec::new();
    for &stmt in tree.root() {
        let full_span = tree.stmt_span(stmt);
        if full_span.start >= analysis.parts.file_end {
            break;
        }
        let Stmt::Item(item) = tree.stmt(stmt) else {
            continue;
        };
        let (name_text, sel_span, kind) = match &item.kind {
            ItemKind::Function { function, .. } => {
                let Some(name) = tree.function(*function).name else {
                    continue;
                };
                (tree.text(name.symbol).to_owned(), name.span, 12.0)
            }
            ItemKind::Class(Class { name, .. }) => {
                (tree.text(name.symbol).to_owned(), name.span, 5.0)
            }
            ItemKind::Interface { name, .. } => {
                (tree.text(name.symbol).to_owned(), name.span, 11.0)
            }
            ItemKind::Enum { name, .. } => (tree.text(name.symbol).to_owned(), name.span, 10.0),
            ItemKind::TypeAlias { name, .. } => {
                (tree.text(name.symbol).to_owned(), name.span, 26.0)
            }
            ItemKind::Variable { declarators, .. } => {
                for decl in declarators {
                    if let jolt_syntax::syntax::Pattern::Name(name) = tree.pattern(decl.pattern) {
                        symbols.push(Json::obj(vec![
                            ("name", Json::String(tree.text(name.symbol).to_owned())),
                            ("kind", Json::Number(14.0)),
                            ("range", span_to_range(text, full_span)),
                            ("selectionRange", span_to_range(text, name.span)),
                        ]));
                    }
                }
                continue;
            }
        };
        symbols.push(Json::obj(vec![
            ("name", Json::String(name_text)),
            ("kind", Json::Number(kind)),
            ("range", span_to_range(text, full_span)),
            ("selectionRange", span_to_range(text, sel_span)),
        ]));
    }
    symbols
}
