//! Raw pointers (`Pointer<T>`), `unsafe`, and `@extern("C")` declarations.
// low-level #unsafe, low-level #calling-c, low-level #raw-pointers

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::source::Span;
use crate::syntax::{self, Argument, Expr, ExprId, FunctionId, Item, Name, StmtId, TypeId};

use super::checker::{Body, Checker};
use super::ty::{Pointer, Type};

impl Checker<'_> {
    pub(super) fn pointer_of(&mut self, inner: Type) -> Type {
        let inner = self.resolve(inner);
        if inner == Type::Error {
            return Type::Error;
        }
        if let Some(index) = self.pointers.iter().position(|&ty| ty == inner) {
            return Type::Pointer(Pointer::new(index));
        }
        let pointer = Pointer::new(self.pointers.len());
        self.pointers.push(inner);
        Type::Pointer(pointer)
    }

    pub(super) fn pointee(&self, pointer: Pointer) -> Type {
        self.pointers[pointer.index()]
    }

    pub(super) fn pointer_type(&mut self, id: TypeId) -> Type {
        let span = self.tree.type_span(id);
        let syntax::Type::Name { args, .. } = self.tree.ty(id) else {
            unreachable!("a pointer type is written as a name");
        };
        let [arg] = args[..] else {
            let count = args.len();
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeArguments,
                format!("`Pointer` takes 1 type argument, and {count} given"),
                span,
                "write the target type, as in `Pointer<u8>`".to_owned(),
            ));
            return Type::Error;
        };
        let inner = match self.written_type(arg) {
            Type::Void => self.no_value_type(self.tree.type_span(arg)),
            ty => ty,
        };
        self.pointer_of(inner)
    }

    pub(super) fn require_unsafe(&mut self, body: &Body, span: Span, what: &str) {
        if body.in_unsafe {
            return;
        }
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::UnsafeRequired,
                format!("{what} requires `unsafe`"),
                span,
                "unsafe operation outside `unsafe`".to_owned(),
            )
            .with_help("wrap this in `unsafe` or an `unsafe { ... }` block".to_owned()),
        );
    }

    pub(super) fn extern_function(&mut self, stmt: StmtId, item: &Item, function: FunctionId) {
        let stmt_span = self.tree.stmt_span(stmt);
        let mut is_extern_c = false;
        let mut reported_attr = false;
        for attribute in &item.attributes {
            let attr_name = self.tree.text(attribute.name.symbol);
            if attr_name != "extern" {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidAttribute,
                    format!("`@{attr_name}` cannot be used on a `declare function`"),
                    attribute.name.span,
                    "expected `@extern(\"C\")`".to_owned(),
                ));
                reported_attr = true;
                continue;
            }
            let valid_abi = matches!(
                attribute.args.as_slice(),
                [arg] if matches!(self.tree.expr(arg.value), Expr::String(sym) if self.tree.text(*sym).trim_matches(|c| c == '"' || c == '\'') == "C")
            );
            if !valid_abi {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidAttribute,
                    "`@extern` requires `\"C\"`".to_owned(),
                    attribute.name.span,
                    "write `@extern(\"C\")`".to_owned(),
                ));
                reported_attr = true;
                continue;
            }
            is_extern_c = true;
        }
        if !is_extern_c {
            if !reported_attr {
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::InvalidExtern,
                        "a `declare function` needs `@extern(\"C\")`".to_owned(),
                        stmt_span,
                        "missing `@extern(\"C\")`".to_owned(),
                    )
                    .with_help("add `@extern(\"C\")` above the declaration".to_owned()),
                );
            }
            return;
        }
        let signature = self.signature(function).clone();
        let result = signature.known_result().unwrap_or(Type::Void);
        let params = signature.params.unwrap_or_default();
        let written_params = self.tree.function(function).params.clone();
        for (param_ty, written) in params.iter().zip(&written_params) {
            if !self.is_c_abi_type(*param_ty, false) {
                let described = self.described(*param_ty);
                let span = written
                    .ty
                    .map(|ty| self.tree.type_span(ty))
                    .unwrap_or_else(|| self.tree.pattern_span(written.pattern));
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::InvalidExtern,
                        format!("an `@extern(\"C\")` parameter cannot be {described}"),
                        span,
                        "not a C-compatible type".to_owned(),
                    )
                    .with_help("use numbers, `boolean`, `Pointer<T>`, or `Pointer<T>?`".to_owned()),
                );
            }
        }
        if !self.is_c_abi_type(result, true) {
            let described = self.described(result);
            let span = self
                .tree
                .function(function)
                .result
                .as_ref()
                .map(|r| self.tree.type_span(r.ty))
                .unwrap_or(stmt_span);
            self.diagnostics.push(
                Diagnostic::new(
                    ErrorName::InvalidExtern,
                    format!("an `@extern(\"C\")` function cannot return {described}"),
                    span,
                    "not a C-compatible return type".to_owned(),
                )
                .with_help(
                    "use `void`, numbers, `boolean`, `Pointer<T>`, or `Pointer<T>?`".to_owned(),
                ),
            );
        }
        self.extern_functions.insert(function);
    }

    fn is_c_abi_type(&self, ty: Type, allow_void: bool) -> bool {
        match self.resolve(ty) {
            Type::Number
            | Type::F32
            | Type::Integer(_)
            | Type::Boolean
            | Type::Pointer(_)
            | Type::Error => true,
            Type::Void => allow_void,
            Type::Optional(optional) => {
                matches!(
                    self.resolve(self.optionals.inner(optional)),
                    Type::Pointer(_)
                )
            }
            _ => false,
        }
    }

    pub(super) fn pointer_namespace_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Type {
        let text = self.tree.text(name.symbol);
        if text != "of" {
            for argument in args {
                self.value(body, argument.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::UnknownMember,
                format!("`Pointer` has no `{text}`"),
                name.span,
                "use `Pointer.of(value)` to take a pointer to a variable or field".to_owned(),
            ));
            return Type::Error;
        }
        if args.len() != 1 || args[0].spread {
            for argument in args {
                self.value(body, argument.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`Pointer.of` takes 1 argument, and {} given", args.len()),
                self.tree.expr_span(id),
                "pass a variable, field, or element".to_owned(),
            ));
            return Type::Error;
        }
        let target = args[0].value;
        let ty = self.value(body, target);
        if ty == Type::Error {
            return Type::Error;
        }
        if !self.is_place(target) && self.borrowed_call_in(target).is_none() {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::InvalidOperand,
                "`Pointer.of` needs a variable, field, or element in memory".to_owned(),
                self.tree.expr_span(target),
                "this value has no address of its own".to_owned(),
            ));
            return Type::Error;
        }
        self.pointer_of(ty)
    }

    pub(super) fn pointer_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (object, name): (ExprId, Name),
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Option<Type> {
        let found = self.exprs.get(&object).copied()?;
        let Type::Pointer(pointer) = self.resolve(found) else {
            return None;
        };
        let inner = self.pointee(pointer);
        let text = self.tree.text(name.symbol);
        let span = self.tree.expr_span(id);
        match text {
            "read" => {
                self.require_unsafe(body, span, "reading through a `Pointer`");
                self.library_arguments(body, id, name, &[], 0, args);
                if let Some(&first) = type_args.first() {
                    self.takes_no_type_arguments(text, &[first]);
                }
                Some(inner)
            }
            "write" => {
                self.require_unsafe(body, span, "writing through a `Pointer`");
                self.library_arguments(body, id, name, &[inner], 0, args);
                if let Some(&first) = type_args.first() {
                    self.takes_no_type_arguments(text, &[first]);
                }
                Some(Type::Void)
            }
            "add" | "offset" => {
                self.require_unsafe(body, span, "offsetting a `Pointer`");
                if args.len() != 1 || args[0].spread {
                    for argument in args {
                        self.value(body, argument.value);
                    }
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::WrongArgumentCount,
                        format!("`{text}` takes 1 argument, and {} given", args.len()),
                        span,
                        "expected an element offset".to_owned(),
                    ));
                    return Some(Type::Error);
                }
                self.array_index(body, args[0].value);
                if let Some(&first) = type_args.first() {
                    self.takes_no_type_arguments(text, &[first]);
                }
                Some(Type::Pointer(pointer))
            }
            "cast" => {
                self.require_unsafe(body, span, "casting a `Pointer`");
                self.library_arguments(body, id, name, &[], 0, args);
                let [target] = type_args else {
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::TypeArguments,
                        format!(
                            "`cast` takes 1 type argument, and {} given",
                            type_args.len()
                        ),
                        span,
                        "write the target type, as in `p.cast<u32>()`".to_owned(),
                    ));
                    return Some(Type::Error);
                };
                let target_ty = match self.written_type(*target) {
                    Type::Void => self.no_value_type(self.tree.type_span(*target)),
                    ty => ty,
                };
                Some(self.pointer_of(target_ty))
            }
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("a `Pointer` has no method `{text}`"),
                    name.span,
                    "a `Pointer` has `read`, `write`, `add`, `offset`, and `cast`".to_owned(),
                ));
                Some(Type::Error)
            }
        }
    }

    pub(super) fn pointer_index(
        &mut self,
        body: &mut Body,
        span: Span,
        pointer: Pointer,
        index: ExprId,
    ) -> Type {
        self.require_unsafe(body, span, "reading through a `Pointer`");
        self.array_index(body, index);
        self.pointee(pointer)
    }

    pub(super) fn pointer_index_target(
        &mut self,
        body: &mut Body,
        span: Span,
        pointer: Pointer,
        index: ExprId,
    ) -> Type {
        self.require_unsafe(body, span, "writing through a `Pointer`");
        self.array_index(body, index);
        self.pointee(pointer)
    }
}
