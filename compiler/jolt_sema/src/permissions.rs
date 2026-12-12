//! Compile-time capability permission enforcement for dependency packages.
// projects #what-a-dependency-is-allowed-to-do

use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::modules::PackageInfo;
use jolt_syntax::project::{Permission, grants};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{Expr, ItemKind, Stmt, Tree, UnaryOp};

use crate::names::{Global, Names};
use crate::pipeline::Parts;

/// Checks every file belonging to a dependency package against the permissions
/// granted to it in `jolt.json`.
pub fn check(tree: &Tree, names: &Names, parts: &Parts) -> Vec<Diagnostic> {
    if parts.packages.is_empty() {
        return Vec::new();
    }
    let mut diagnostics = Vec::new();
    for &(start, end, ref pkg) in &parts.packages {
        check_package_span(tree, names, start, end, pkg, &mut diagnostics);
    }
    diagnostics
}

fn required_for_std(module: &str) -> Option<Permission> {
    match module {
        "std/fs" => Some(Permission::Fs),
        "std/net" | "std/http" => Some(Permission::Net),
        "std/os" | "std/process" => Some(Permission::Os),
        "std/io" => Some(Permission::Io),
        "std/mem" => Some(Permission::Unsafe),
        _ => None,
    }
}

fn package_label(pkg: &PackageInfo) -> String {
    match &pkg.version {
        Some(ver) => format!("package `{}` {ver}", pkg.name),
        None => format!("package `{}`", pkg.name),
    }
}

fn deny(
    pkg: &PackageInfo,
    required: Permission,
    action: &str,
    span: Span,
    label: &str,
) -> Diagnostic {
    let who = package_label(pkg);
    let perm = required.name();
    let desc = required.description();
    Diagnostic::new(
        ErrorName::PermissionDenied,
        format!("{who} {action}, which it is not allowed to use"),
        span,
        label.to_owned(),
    )
    .with_help(format!(
        "add `\"allow\": [\"{perm}\"]` to `{}` in `jolt.json` if you trust it with {desc}",
        pkg.name
    ))
}

fn check_package_span(
    tree: &Tree,
    names: &Names,
    start: u32,
    end: u32,
    pkg: &PackageInfo,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let in_file = |span: Span| span.start >= start && span.start < end;

    // 1. Check imports and `@extern("C")` declarations in this package file.
    for &stmt_id in tree.root() {
        let span = tree.stmt_span(stmt_id);
        if !in_file(span) {
            continue;
        }
        match tree.stmt(stmt_id) {
            Stmt::Import(import) => {
                let source = tree
                    .text(import.source)
                    .trim_matches(|q| q == '"' || q == '\'');
                if let Some(required) = required_for_std(source)
                    && !grants(&pkg.allow, required)
                {
                    diagnostics.push(deny(
                        pkg,
                        required,
                        &format!("imports `{source}`"),
                        span,
                        &format!("requires the `{}` permission", required.name()),
                    ));
                }
            }
            Stmt::ExportList {
                source: Some(source_sym),
                ..
            } => {
                let source = tree
                    .text(*source_sym)
                    .trim_matches(|q| q == '"' || q == '\'');
                if let Some(required) = required_for_std(source)
                    && !grants(&pkg.allow, required)
                {
                    diagnostics.push(deny(
                        pkg,
                        required,
                        &format!("re-exports from `{source}`"),
                        span,
                        &format!("requires the `{}` permission", required.name()),
                    ));
                }
            }
            Stmt::Item(item) => {
                if let ItemKind::Function { declared: true, .. } = item.kind
                    && !grants(&pkg.allow, Permission::Unsafe)
                {
                    diagnostics.push(deny(
                        pkg,
                        Permission::Unsafe,
                        "declares an external C function",
                        span,
                        "requires the `unsafe` permission",
                    ));
                }
            }
            _ => {}
        }
    }

    // 2. Check `unsafe` blocks across all statements in this file.
    if !grants(&pkg.allow, Permission::Unsafe) {
        for stmt_id in tree.all_stmts() {
            let span = tree.stmt_span(stmt_id);
            if !in_file(span) {
                continue;
            }
            if matches!(tree.stmt(stmt_id), Stmt::Unsafe(_)) {
                diagnostics.push(deny(
                    pkg,
                    Permission::Unsafe,
                    "uses an `unsafe` block",
                    span,
                    "requires the `unsafe` permission",
                ));
            }
        }
    }

    // 3. Check `unsafe` expressions and `console` uses across all expressions in this file.
    let need_unsafe_check = !grants(&pkg.allow, Permission::Unsafe);
    let need_io_check = !grants(&pkg.allow, Permission::Io);
    if need_unsafe_check || need_io_check {
        for expr_id in tree.all_exprs() {
            let span = tree.expr_span(expr_id);
            if !in_file(span) {
                continue;
            }
            if need_unsafe_check
                && matches!(
                    tree.expr(expr_id),
                    Expr::Unary {
                        op: UnaryOp::Unsafe,
                        ..
                    }
                )
            {
                diagnostics.push(deny(
                    pkg,
                    Permission::Unsafe,
                    "uses an `unsafe` expression",
                    span,
                    "requires the `unsafe` permission",
                ));
            }
            if need_io_check
                && matches!(
                    names.definition(expr_id),
                    Some(crate::names::Definition::Global(Global::Console))
                )
            {
                diagnostics.push(deny(
                    pkg,
                    Permission::Io,
                    "uses `console`",
                    span,
                    "requires the `io` permission",
                ));
            }
        }
    }
}
