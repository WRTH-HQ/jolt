//! Low-level memory management (`Arena`, `alloc`, `realloc`, `free`) and
//! inline assembly (`asm`) exported by `std/mem`.

use std::collections::HashMap;

use crate::flow::Effect;
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::literal;
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{Argument, Expr, ExprId, Name, Property, PropertyName, TypeId};

use super::checker::{Body, Checker};
use super::ty::{Integer, Type};

/// A compiler-handled memory allocation or `Arena` call from `std/mem`.
#[derive(Debug, Clone, Copy)]
pub enum MemCall {
    Alloc {
        elem: Type,
        count: ExprId,
    },
    Realloc {
        elem: Type,
        ptr: ExprId,
        count: ExprId,
    },
    Free {
        ptr: ExprId,
    },
    ArenaFromBuffer {
        ptr: ExprId,
        capacity: ExprId,
    },
    ArenaAlloc {
        arena: ExprId,
        elem: Type,
        count: ExprId,
    },
    ArenaReset {
        arena: ExprId,
    },
}

/// A validated inline assembly invocation ready for LLVM codegen.
#[derive(Debug, Clone)]
pub struct AsmCall {
    pub template: String,
    pub constraints: String,
    pub inputs: Vec<ExprId>,
    pub output: Option<Type>,
}

impl Checker<'_> {
    fn check_byte_count(&mut self, body: &mut Body, expr: ExprId, label: &str) {
        let raw = self.value(body, expr);
        let found = self.resolve(raw);
        let ok = matches!(
            found,
            Type::Number | Type::Integer(_) | Type::Undecided(_) | Type::Error
        );
        if !ok {
            let described = self.described(found);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("{label} must be a number, and this is {described}"),
                self.tree.expr_span(expr),
                format!("this is {described}"),
            ));
        }
    }

    pub(super) fn arena_made(
        &mut self,
        body: &mut Body,
        id: ExprId,
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        if let Some(&first) = type_args.first() {
            for arg in args {
                self.value(body, arg.value);
            }
            return self.unbuilt(self.tree.type_span(first), "type arguments on `Arena`");
        }
        if args.len() != 1 || args[0].spread {
            for arg in args {
                self.value(body, arg.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`new Arena` takes 1 argument, and {} given", args.len()),
                span,
                "pass the capacity in bytes, as in `new Arena(65536)`".to_owned(),
            ));
            return Type::Error;
        }
        self.check_byte_count(body, args[0].value, "an arena capacity");
        Type::Arena
    }

    pub(super) fn arena_namespace_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Type {
        let text = self.tree.text(name.symbol);
        let span = self.tree.expr_span(id);
        if text != "fromBuffer" {
            for arg in args {
                self.value(body, arg.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::UnknownMember,
                format!("`Arena` has no `{text}`"),
                name.span,
                "use `new Arena(bytes)` or `Arena.fromBuffer(ptr, bytes)`".to_owned(),
            ));
            return Type::Error;
        }
        if args.len() != 2 || args[0].spread || args[1].spread {
            for arg in args {
                self.value(body, arg.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!(
                    "`Arena.fromBuffer` takes 2 arguments, and {} given",
                    args.len()
                ),
                span,
                "pass a `Pointer<u8>` and a byte capacity".to_owned(),
            ));
            return Type::Error;
        }
        let raw_ptr = self.value(body, args[0].value);
        let ptr_ty = self.resolve(raw_ptr);
        let is_u8_ptr = matches!(
            ptr_ty,
            Type::Pointer(p) if self.resolve(self.pointee(p)) == Type::Integer(Integer::U8)
        ) || ptr_ty == Type::Error;
        if !is_u8_ptr {
            let described = self.described(ptr_ty);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("`Arena.fromBuffer` takes a `Pointer<u8>`, and this is {described}"),
                self.tree.expr_span(args[0].value),
                format!("this is {described}"),
            ));
        }
        self.check_byte_count(body, args[1].value, "an arena capacity");
        self.mem_calls.insert(
            id,
            MemCall::ArenaFromBuffer {
                ptr: args[0].value,
                capacity: args[1].value,
            },
        );
        Type::Arena
    }

    pub(super) fn arena_member(&mut self, name: Name) -> Type {
        match self.tree.text(name.symbol) {
            "used" | "capacity" => Type::Integer(Integer::Usize),
            other => {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("`Arena` has no field `{other}`"),
                    name.span,
                    "an `Arena` has `used`, `capacity`, `alloc`, and `reset`".to_owned(),
                ));
                Type::Error
            }
        }
    }

    pub(super) fn arena_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        callee: ExprId,
        (object, name): (ExprId, Name),
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        let text = self.tree.text(name.symbol);
        match text {
            "alloc" => {
                let [elem_id] = type_args[..] else {
                    for arg in args {
                        self.value(body, arg.value);
                    }
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::TypeArguments,
                        format!(
                            "`Arena.alloc` takes 1 type argument, and {} given",
                            type_args.len()
                        ),
                        span,
                        "write the element type, as in `arena.alloc<u8>(64)`".to_owned(),
                    ));
                    return Type::Error;
                };
                let elem_span = self.tree.type_span(elem_id);
                let elem = match self.written_type(elem_id) {
                    Type::Void => self.no_value_type(elem_span),
                    ty => ty,
                };
                if args.len() != 1 || args[0].spread {
                    for arg in args {
                        self.value(body, arg.value);
                    }
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::WrongArgumentCount,
                        format!("`Arena.alloc` takes 1 argument, and {} given", args.len()),
                        span,
                        "pass the number of elements to allocate".to_owned(),
                    ));
                    return Type::Error;
                }
                self.check_byte_count(body, args[0].value, "an allocation count");
                self.effects.insert(
                    callee,
                    Effect {
                        changes: true,
                        ..Effect::default()
                    },
                );
                self.mem_calls.insert(
                    id,
                    MemCall::ArenaAlloc {
                        arena: object,
                        elem,
                        count: args[0].value,
                    },
                );
                let ptr = self.pointer_of(elem);
                self.optional(ptr)
            }
            "reset" => {
                if let Some(&first) = type_args.first() {
                    return self.unbuilt(self.tree.type_span(first), "type arguments on `reset`");
                }
                if !args.is_empty() {
                    for arg in args {
                        self.value(body, arg.value);
                    }
                    self.wrong_argument_count(span, ("reset", None), args, 0..=0);
                }
                self.effects.insert(
                    callee,
                    Effect {
                        changes: true,
                        ..Effect::default()
                    },
                );
                self.mem_calls
                    .insert(id, MemCall::ArenaReset { arena: object });
                Type::Void
            }
            _ => {
                for arg in args {
                    self.value(body, arg.value);
                }
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("`Arena` has no method `{text}`"),
                    name.span,
                    "an `Arena` has `alloc` and `reset`".to_owned(),
                ));
                Type::Error
            }
        }
    }

    pub(super) fn mem_alloc_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        self.require_unsafe(body, span, "raw memory allocation");
        let [elem_id] = type_args[..] else {
            for arg in args {
                self.value(body, arg.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeArguments,
                format!(
                    "`alloc` takes 1 type argument, and {} given",
                    type_args.len()
                ),
                span,
                "write the element type, as in `unsafe alloc<u8>(256)`".to_owned(),
            ));
            return Type::Error;
        };
        let elem_span = self.tree.type_span(elem_id);
        let elem = match self.written_type(elem_id) {
            Type::Void => self.no_value_type(elem_span),
            ty => ty,
        };
        if args.len() != 1 || args[0].spread {
            for arg in args {
                self.value(body, arg.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`alloc` takes 1 argument, and {} given", args.len()),
                span,
                "pass the number of elements to allocate".to_owned(),
            ));
            return Type::Error;
        }
        self.check_byte_count(body, args[0].value, "an allocation count");
        self.mem_calls.insert(
            id,
            MemCall::Alloc {
                elem,
                count: args[0].value,
            },
        );
        self.pointer_of(elem)
    }

    pub(super) fn mem_realloc_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        self.require_unsafe(body, span, "raw memory reallocation");
        if type_args.len() > 1 {
            for arg in args {
                self.value(body, arg.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeArguments,
                format!(
                    "`realloc` takes at most 1 type argument, and {} given",
                    type_args.len()
                ),
                span,
                "write `unsafe realloc(ptr, count)` or `unsafe realloc<T>(ptr, count)`".to_owned(),
            ));
            return Type::Error;
        }
        if args.len() != 2 || args[0].spread || args[1].spread {
            for arg in args {
                self.value(body, arg.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`realloc` takes 2 arguments, and {} given", args.len()),
                span,
                "pass a pointer and the new element count".to_owned(),
            ));
            return Type::Error;
        }
        let raw_ptr = self.value(body, args[0].value);
        let ptr_ty = self.resolve(raw_ptr);
        let ptr_elem = match ptr_ty {
            Type::Pointer(p) => self.resolve(self.pointee(p)),
            Type::Error => Type::Error,
            other => {
                let described = self.described(other);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!("`realloc` takes a `Pointer<T>`, and this is {described}"),
                    self.tree.expr_span(args[0].value),
                    format!("this is {described}"),
                ));
                Type::Error
            }
        };
        let elem = if let [elem_id] = type_args[..] {
            let explicit = match self.written_type(elem_id) {
                Type::Void => self.no_value_type(self.tree.type_span(elem_id)),
                ty => self.resolve(ty),
            };
            if ptr_elem != Type::Error && explicit != Type::Error && explicit != ptr_elem {
                let got = self.described(ptr_elem);
                let want = self.described(explicit);
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::TypeMismatch,
                    format!(
                        "`realloc` pointer points to {got}, and type argument asked for {want}"
                    ),
                    self.tree.expr_span(args[0].value),
                    format!("points to {got}"),
                ));
            }
            explicit
        } else {
            ptr_elem
        };
        self.check_byte_count(body, args[1].value, "a reallocation count");
        self.mem_calls.insert(
            id,
            MemCall::Realloc {
                elem,
                ptr: args[0].value,
                count: args[1].value,
            },
        );
        self.pointer_of(elem)
    }

    pub(super) fn mem_free_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        self.require_unsafe(body, span, "freeing raw memory");
        if let Some(&first) = type_args.first() {
            for arg in args {
                self.value(body, arg.value);
            }
            return self.unbuilt(self.tree.type_span(first), "type arguments on `free`");
        }
        if args.len() != 1 || args[0].spread {
            for arg in args {
                self.value(body, arg.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`free` takes 1 argument, and {} given", args.len()),
                span,
                "pass a pointer to free".to_owned(),
            ));
            return Type::Error;
        }
        let raw_ptr = self.value(body, args[0].value);
        let ptr_ty = self.resolve(raw_ptr);
        let ok = matches!(ptr_ty, Type::Pointer(_) | Type::Error)
            || matches!(
                ptr_ty,
                Type::Optional(opt) if matches!(self.resolve(self.optionals.inner(opt)), Type::Pointer(_))
            );
        if !ok {
            let described = self.described(ptr_ty);
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeMismatch,
                format!("`free` takes a `Pointer<T>`, and this is {described}"),
                self.tree.expr_span(args[0].value),
                format!("this is {described}"),
            ));
        }
        self.mem_calls
            .insert(id, MemCall::Free { ptr: args[0].value });
        Type::Void
    }

    fn is_asm_register_type(&self, ty: Type) -> bool {
        matches!(
            self.resolve(ty),
            Type::Integer(_)
                | Type::Number
                | Type::F32
                | Type::Boolean
                | Type::Pointer(_)
                | Type::Error
        )
    }

    fn register_constraint(&self, ty: Type) -> &'static str {
        match self.resolve(ty) {
            Type::Number | Type::F32 => "x",
            _ => "r",
        }
    }

    fn decode_string_literal(&self, expr: ExprId) -> Option<String> {
        let Expr::String(sym) = self.tree.expr(expr) else {
            return None;
        };
        literal::string(self.tree.text(*sym)).ok()
    }

    pub(super) fn asm_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        self.require_unsafe(body, span, "inline assembly");
        if type_args.len() > 1 {
            for arg in args {
                self.value(body, arg.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeArguments,
                format!(
                    "`asm` takes at most 1 type argument, and {} given",
                    type_args.len()
                ),
                span,
                "write the return type, as in `unsafe asm<u64>(...)`".to_owned(),
            ));
            return Type::Error;
        }
        let output = if let [out_id] = type_args[..] {
            let out_ty = self.written_type(out_id);
            if out_ty == Type::Void {
                None
            } else {
                if !self.is_asm_register_type(out_ty) {
                    let described = self.described(out_ty);
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::TypeMismatch,
                        format!("`asm` cannot return {described}"),
                        self.tree.type_span(out_id),
                        "expected an integer, float, boolean, or pointer".to_owned(),
                    ));
                }
                Some(out_ty)
            }
        } else {
            None
        };
        if args.is_empty() || args.len() > 2 || args.iter().any(|a| a.spread) {
            for arg in args {
                self.value(body, arg.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`asm` takes 1 or 2 arguments, and {} given", args.len()),
                span,
                "write `unsafe asm(\"nop\")` or `unsafe asm<T>(\"...\", { in: ..., out: ... })`"
                    .to_owned(),
            ));
            return Type::Error;
        }
        let Some(raw_template) = self.decode_string_literal(args[0].value) else {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::InvalidOperand,
                "`asm` template must be a string literal".to_owned(),
                self.tree.expr_span(args[0].value),
                "expected a string literal".to_owned(),
            ));
            return Type::Error;
        };

        let mut named_inputs: Vec<(String, ExprId, Type)> = Vec::new();
        let mut out_spec: Option<(String, Span)> = None;
        let mut clobbers: Vec<String> = Vec::new();

        if let Some(opts) = args.get(1) {
            let opts_span = self.tree.expr_span(opts.value);
            let Expr::Object(props) = self.tree.expr(opts.value) else {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidOperand,
                    "`asm` options must be an object literal".to_owned(),
                    opts_span,
                    "write `{ in: { ... }, out: \"...\", clobbers: [...] }`".to_owned(),
                ));
                return Type::Error;
            };
            let props = props.clone();
            for prop in &props {
                let (field_name, field_span, field_val) = match &prop.node {
                    Property::Field {
                        name: PropertyName::Name(n),
                        value,
                    } => (self.tree.text(n.symbol).to_owned(), n.span, *value),
                    Property::Shorthand { name, value } => {
                        (self.tree.text(name.symbol).to_owned(), name.span, *value)
                    }
                    _ => {
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::InvalidOperand,
                            "unsupported property in `asm` options".to_owned(),
                            opts_span,
                            "use `in`, `out`, or `clobbers`".to_owned(),
                        ));
                        return Type::Error;
                    }
                };
                match field_name.as_str() {
                    "in" => {
                        let Expr::Object(in_props) = self.tree.expr(field_val) else {
                            self.diagnostics.push(Diagnostic::new(
                                ErrorName::InvalidOperand,
                                "`asm` `in` must be an object literal of named inputs".to_owned(),
                                self.tree.expr_span(field_val),
                                "write `in: { a, b }`".to_owned(),
                            ));
                            return Type::Error;
                        };
                        let in_props = in_props.clone();
                        for in_prop in &in_props {
                            let (name_text, expr_id) = match &in_prop.node {
                                Property::Field {
                                    name: PropertyName::Name(n),
                                    value,
                                } => (self.tree.text(n.symbol).to_owned(), *value),
                                Property::Shorthand { name, value } => {
                                    (self.tree.text(name.symbol).to_owned(), *value)
                                }
                                _ => {
                                    self.diagnostics.push(Diagnostic::new(
                                        ErrorName::InvalidOperand,
                                        "each `asm` input must be a named value".to_owned(),
                                        self.tree.expr_span(field_val),
                                        "write `{ a, b }` or `{ a: expr }`".to_owned(),
                                    ));
                                    return Type::Error;
                                }
                            };
                            let raw_val = self.value(body, expr_id);
                            let val_ty = self.resolve(raw_val);
                            if !self.is_asm_register_type(val_ty) {
                                let described = self.described(val_ty);
                                self.diagnostics.push(Diagnostic::new(
                                    ErrorName::TypeMismatch,
                                    format!("`asm` input `{name_text}` cannot be {described}"),
                                    self.tree.expr_span(expr_id),
                                    "expected an integer, float, boolean, or pointer".to_owned(),
                                ));
                            }
                            named_inputs.push((name_text, expr_id, val_ty));
                        }
                    }
                    "out" => {
                        let Some(spec) = self.decode_string_literal(field_val) else {
                            self.diagnostics.push(Diagnostic::new(
                                ErrorName::InvalidOperand,
                                "`asm` `out` must be a string literal".to_owned(),
                                self.tree.expr_span(field_val),
                                "write a name or register, as in `out: \"a\"` or `out: \"rax\"`"
                                    .to_owned(),
                            ));
                            return Type::Error;
                        };
                        out_spec = Some((spec, self.tree.expr_span(field_val)));
                    }
                    "clobbers" => {
                        let Expr::Array(items) = self.tree.expr(field_val) else {
                            self.diagnostics.push(Diagnostic::new(
                                ErrorName::InvalidOperand,
                                "`asm` `clobbers` must be an array of string literals".to_owned(),
                                self.tree.expr_span(field_val),
                                "write `clobbers: [\"memory\", \"cc\"]`".to_owned(),
                            ));
                            return Type::Error;
                        };
                        let items = items.clone();
                        for item in &items {
                            let Some(clob) = self.decode_string_literal(item.value) else {
                                self.diagnostics.push(Diagnostic::new(
                                    ErrorName::InvalidOperand,
                                    "each `asm` clobber must be a string literal".to_owned(),
                                    self.tree.expr_span(item.value),
                                    "expected a register or `\"memory\"` / `\"cc\"`".to_owned(),
                                ));
                                return Type::Error;
                            };
                            clobbers.push(clob);
                        }
                    }
                    _ => {
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::UnknownMember,
                            format!("`asm` options has no field `{field_name}`"),
                            field_span,
                            "supported options are `in`, `out`, and `clobbers`".to_owned(),
                        ));
                        return Type::Error;
                    }
                }
            }
        }

        if output.is_some() && out_spec.is_none() {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::InvalidOperand,
                "`asm<T>` with a return type requires an `out` option".to_owned(),
                span,
                "add `{ out: \"name\" }` or `{ out: \"rax\" }`".to_owned(),
            ));
            return Type::Error;
        }
        if output.is_none()
            && let Some((_, out_span)) = &out_spec
        {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::InvalidOperand,
                "`asm` with `out` needs a return type argument".to_owned(),
                *out_span,
                "write `unsafe asm<u64>(...)`".to_owned(),
            ));
            return Type::Error;
        }

        let mut constraints: Vec<String> = Vec::new();
        let mut placeholders: HashMap<String, usize> = HashMap::new();
        let mut tied_input: Option<usize> = None;

        if let (Some(out_ty), Some((out_name, _))) = (output, &out_spec) {
            if let Some(pos) = named_inputs.iter().position(|(n, _, _)| n == out_name) {
                let reg = self.register_constraint(out_ty);
                constraints.push(format!("={reg}"));
                placeholders.insert(out_name.clone(), 0);
                tied_input = Some(pos);
            } else {
                let placeholder_token = format!("{{{out_name}}}");
                if raw_template.contains(&placeholder_token) {
                    let reg = self.register_constraint(out_ty);
                    constraints.push(format!("={reg}"));
                    placeholders.insert(out_name.clone(), 0);
                } else if out_name.starts_with('=') {
                    constraints.push(out_name.clone());
                } else {
                    constraints.push(format!("={{{out_name}}}"));
                }
            }
        }

        let input_base = usize::from(output.is_some());
        let mut input_exprs = Vec::with_capacity(named_inputs.len());
        for (i, (name, expr, ty)) in named_inputs.iter().enumerate() {
            input_exprs.push(*expr);
            if tied_input == Some(i) {
                constraints.push("0".to_owned());
            } else {
                let reg = self.register_constraint(*ty);
                constraints.push(reg.to_owned());
                placeholders.insert(name.clone(), input_base + i);
            }
        }

        for clob in clobbers {
            if clob.starts_with('~') {
                constraints.push(clob);
            } else {
                constraints.push(format!("~{{{clob}}}"));
            }
        }

        let rewritten = match rewrite_asm_template(&raw_template, &placeholders) {
            Ok(s) => s,
            Err(missing) => {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidOperand,
                    format!("unknown placeholder `{{{missing}}}` in `asm` template"),
                    self.tree.expr_span(args[0].value),
                    format!("`{missing}` is not listed in `in` or `out`"),
                ));
                return Type::Error;
            }
        };

        self.asm_calls.insert(
            id,
            AsmCall {
                template: rewritten,
                constraints: constraints.join(","),
                inputs: input_exprs,
                output,
            },
        );
        output.unwrap_or(Type::Void)
    }
}

fn rewrite_asm_template(
    raw: &str,
    placeholders: &HashMap<String, usize>,
) -> Result<String, String> {
    let mut out = String::with_capacity(raw.len() + 8);
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '$' => {
                if i + 1 < chars.len() && chars[i + 1] == '$' {
                    out.push_str("$$");
                    i += 2;
                } else {
                    out.push_str("$$");
                    i += 1;
                }
            }
            '{' => {
                if i + 1 < chars.len() && chars[i + 1] == '{' {
                    out.push('{');
                    i += 2;
                } else {
                    let start = i + 1;
                    let mut end = start;
                    while end < chars.len() && chars[end] != '}' {
                        end += 1;
                    }
                    if end < chars.len() {
                        let name: String = chars[start..end].iter().collect();
                        let Some(&idx) = placeholders.get(&name) else {
                            return Err(name);
                        };
                        out.push('$');
                        out.push_str(&idx.to_string());
                        i = end + 1;
                    } else {
                        out.push('{');
                        i += 1;
                    }
                }
            }
            '}' => {
                if i + 1 < chars.len() && chars[i + 1] == '}' {
                    out.push('}');
                    i += 2;
                } else {
                    out.push('}');
                    i += 1;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    Ok(out)
}
