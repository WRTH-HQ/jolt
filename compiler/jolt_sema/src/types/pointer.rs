//! Raw pointers (`Pointer<T>`), `unsafe`, and `@extern("C")` declarations.
// low-level #unsafe, low-level #calling-c, low-level #raw-pointers

use crate::names::Builtin;
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::literal;
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{
    self, Argument, Attribute, Expr, ExprId, FunctionId, Item, Name, StmtId, TypeId,
};

use super::checker::{Body, Checker, Types};
use super::object::Layout;
use super::ty::{Integer, Pointer, Type};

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
        self.indirection_depth += 1;
        let inner_ty = self.written_type(arg);
        self.indirection_depth -= 1;
        let inner = match inner_ty {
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
                    .with_help(
                        "use numbers, `boolean`, `Pointer<T>`, `Pointer<T>?`, or plain structs"
                            .to_owned(),
                    ),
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
                    "use `void`, numbers, `boolean`, `Pointer<T>`, `Pointer<T>?`, or plain structs"
                        .to_owned(),
                ),
            );
        }
        self.extern_functions.insert(function);
    }

    pub(super) fn exported_extern_function(
        &mut self,
        stmt: StmtId,
        item: &Item,
        function: FunctionId,
    ) {
        let stmt_span = self.tree.stmt_span(stmt);
        let mut is_extern_c = false;
        for attribute in &item.attributes {
            let attr_name = self.tree.text(attribute.name.symbol);
            if attr_name != "extern" {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::InvalidAttribute,
                    format!("`@{attr_name}` cannot be used on a function"),
                    attribute.name.span,
                    "expected `@extern(\"C\")`".to_owned(),
                ));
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
                continue;
            }
            is_extern_c = true;
        }
        if !is_extern_c {
            return;
        }
        let info = self.tree.function(function);
        if info.is_async || !info.type_params.is_empty() {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::InvalidExtern,
                "an `@extern(\"C\")` function cannot be `async` or generic".to_owned(),
                stmt_span,
                "not callable with the C ABI".to_owned(),
            ));
            return;
        }
        let signature = self.signature(function).clone();
        let result = signature.known_result().unwrap_or(Type::Void);
        let params = signature.params.unwrap_or_default();
        let written_params = self.tree.function(function).params.clone();
        let mut valid = true;
        for (param_ty, written) in params.iter().zip(&written_params) {
            if !self.is_c_abi_type(*param_ty, false) {
                valid = false;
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
                    .with_help(
                        "use numbers, `boolean`, `Pointer<T>`, `Pointer<T>?`, or plain structs"
                            .to_owned(),
                    ),
                );
            }
        }
        if !self.is_c_abi_type(result, true) {
            valid = false;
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
                    "use `void`, numbers, `boolean`, `Pointer<T>`, `Pointer<T>?`, or plain structs"
                        .to_owned(),
                ),
            );
        }
        if valid {
            self.exported_extern_functions.insert(function);
        }
    }

    fn is_c_abi_type(&self, ty: Type, allow_void: bool) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.is_c_abi_type_seen(ty, allow_void, &mut seen)
    }

    fn is_c_abi_type_seen(
        &self,
        ty: Type,
        allow_void: bool,
        seen: &mut std::collections::HashSet<super::ty::Object>,
    ) -> bool {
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
            Type::FixedArray(fixed) => {
                self.is_c_abi_type_seen(self.fixed_arrays.element(fixed), false, seen)
            }
            Type::Object(object) => {
                if self.is_interface(Type::Object(object)) || self.classes.cleanup(object).is_some()
                {
                    return false;
                }
                if !seen.insert(object) {
                    return false;
                }
                self.objects
                    .fields(object)
                    .iter()
                    .all(|field| self.is_c_abi_type_seen(field.ty, false, seen))
            }
            _ => false,
        }
    }

    pub(super) fn pointer_namespace_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        name: Name,
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let text = self.tree.text(name.symbol);
        let span = self.tree.expr_span(id);
        match text {
            "of" => {
                if args.len() != 1 || args[0].spread {
                    for argument in args {
                        self.value(body, argument.value);
                    }
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::WrongArgumentCount,
                        format!("`Pointer.of` takes 1 argument, and {} given", args.len()),
                        span,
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
                if self.is_packed_field(target) {
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::InvalidOperand,
                        "cannot take a `Pointer` to a field of a `@packed` type".to_owned(),
                        self.tree.expr_span(target),
                        "a `@packed` field may be unaligned".to_owned(),
                    ));
                    return Type::Error;
                }
                self.pointer_of(ty)
            }
            "null" => {
                self.library_arguments(body, id, name, &[], 0, args);
                let [target] = type_args else {
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::TypeArguments,
                        format!(
                            "`Pointer.null` takes 1 type argument, and {} given",
                            type_args.len()
                        ),
                        span,
                        "write the target type, as in `Pointer.null<u8>()`".to_owned(),
                    ));
                    return Type::Error;
                };
                let inner = match self.written_type(*target) {
                    Type::Void => self.no_value_type(self.tree.type_span(*target)),
                    ty => ty,
                };
                self.pointer_of(inner)
            }
            "fromAddress" => {
                self.require_unsafe(body, span, "creating a `Pointer` from an integer address");
                self.library_arguments(body, id, name, &[Type::Integer(Integer::Usize)], 0, args);
                let [target] = type_args else {
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::TypeArguments,
                        format!(
                            "`Pointer.fromAddress` takes 1 type argument, and {} given",
                            type_args.len()
                        ),
                        span,
                        "write the target type, as in `Pointer.fromAddress<u8>(addr)`".to_owned(),
                    ));
                    return Type::Error;
                };
                let inner = match self.written_type(*target) {
                    Type::Void => self.no_value_type(self.tree.type_span(*target)),
                    ty => ty,
                };
                self.pointer_of(inner)
            }
            "fnOf" => {
                self.require_unsafe(
                    body,
                    span,
                    "taking the address of an `@extern(\"C\")` function",
                );
                if args.len() != 1 || args[0].spread {
                    for argument in args {
                        self.value(body, argument.value);
                    }
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::WrongArgumentCount,
                        format!("`Pointer.fnOf` takes 1 argument, and {} given", args.len()),
                        span,
                        "pass an `@extern(\"C\")` function name".to_owned(),
                    ));
                    return Type::Error;
                }
                let target = args[0].value;
                let ok = matches!(
                    self.names.definition(target),
                    Some(crate::names::Definition::Function(function))
                        if self.extern_functions.contains(&function)
                            || self.exported_extern_functions.contains(&function)
                );
                if !ok {
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::InvalidOperand,
                        "`Pointer.fnOf` requires an `@extern(\"C\")` function".to_owned(),
                        self.tree.expr_span(target),
                        "expected an `@extern(\"C\")` function name".to_owned(),
                    ));
                    return Type::Error;
                }
                self.pointer_of(Type::Integer(Integer::U8))
            }
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("`Pointer` has no `{text}`"),
                    name.span,
                    "use `Pointer.of`, `Pointer.null`, `Pointer.fromAddress`, or `Pointer.fnOf`"
                        .to_owned(),
                ));
                Type::Error
            }
        }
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
            "add" | "offset" | "sub" => {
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
            "address" => {
                self.library_arguments(body, id, name, &[], 0, args);
                if let Some(&first) = type_args.first() {
                    self.takes_no_type_arguments(text, &[first]);
                }
                Some(Type::Integer(Integer::Usize))
            }
            "isNull" => {
                self.library_arguments(body, id, name, &[], 0, args);
                if let Some(&first) = type_args.first() {
                    self.takes_no_type_arguments(text, &[first]);
                }
                Some(Type::Boolean)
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
            "call" => {
                self.require_unsafe(body, span, "calling a function pointer");
                let [target] = type_args else {
                    for argument in args {
                        self.value(body, argument.value);
                    }
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::TypeArguments,
                        format!(
                            "`call` takes 1 return type argument, and {} given",
                            type_args.len()
                        ),
                        span,
                        "write the C return type, as in `fnPtr.call<void>(arg)`".to_owned(),
                    ));
                    return Some(Type::Error);
                };
                let ret_ty = self.written_type(*target);
                if !self.is_c_abi_type(ret_ty, true) {
                    let described = self.described(ret_ty);
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::InvalidExtern,
                        format!("a function pointer cannot return {described}"),
                        self.tree.type_span(*target),
                        "not a C-compatible return type".to_owned(),
                    ));
                }
                for argument in args {
                    if argument.spread {
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::InvalidExtern,
                            "a function pointer call does not support spread arguments".to_owned(),
                            self.tree.expr_span(argument.value),
                            "pass arguments individually".to_owned(),
                        ));
                    }
                    let arg_ty = self.value(body, argument.value);
                    if !self.is_c_abi_type(arg_ty, false) {
                        let described = self.described(arg_ty);
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::InvalidExtern,
                            format!("a function pointer argument cannot be {described}"),
                            self.tree.expr_span(argument.value),
                            "not a C-compatible argument type".to_owned(),
                        ));
                    }
                }
                Some(ret_ty)
            }
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("a `Pointer` has no method `{text}`"),
                    name.span,
                    "a `Pointer` has `read`, `write`, `add`, `sub`, `offset`, `cast`, `address`, `isNull`, and `call`"
                        .to_owned(),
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

    pub(super) fn is_packed_field(&self, id: ExprId) -> bool {
        let Expr::Member { object, .. } = self.tree.expr(id) else {
            return false;
        };
        if let Some(&ty) = self.exprs.get(object)
            && let Type::Object(obj) = self.resolve(ty)
            && self.objects.layout(obj).packed
        {
            return true;
        }
        self.is_packed_field(*object)
    }

    // low-level #controlling-layout
    pub(super) fn read_layout_attributes(&mut self, attributes: &[Attribute]) -> Layout {
        let mut layout = Layout::default();
        for attribute in attributes {
            let attr_name = self.tree.text(attribute.name.symbol);
            match attr_name {
                "layout" => {
                    let valid = matches!(
                        attribute.args.as_slice(),
                        [arg] if matches!(self.tree.expr(arg.value), Expr::String(sym) if self.tree.text(*sym).trim_matches(|c| c == '"' || c == '\'') == "C")
                    );
                    if valid {
                        layout.c_layout = true;
                    } else {
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::InvalidAttribute,
                            "`@layout` requires `\"C\"`".to_owned(),
                            attribute.name.span,
                            "write `@layout(\"C\")`".to_owned(),
                        ));
                    }
                }
                "packed" => {
                    if attribute.args.is_empty() {
                        layout.packed = true;
                    } else {
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::InvalidAttribute,
                            "`@packed` takes no arguments".to_owned(),
                            attribute.name.span,
                            "write `@packed`".to_owned(),
                        ));
                    }
                }
                "align" => {
                    let parsed = match attribute.args.as_slice() {
                        [arg] => match self.tree.expr(arg.value) {
                            Expr::Number(sym) => literal::whole(self.tree.text(*sym))
                                .and_then(|n| u32::try_from(n).ok())
                                .filter(|&n| n.is_power_of_two() && n <= (1 << 29)),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some(align) = parsed {
                        layout.align = Some(layout.align.map_or(align, |a| a.max(align)));
                    } else {
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::InvalidAttribute,
                            "`@align` requires a power-of-two byte alignment".to_owned(),
                            attribute.name.span,
                            "write a power of two, as in `@align(64)`".to_owned(),
                        ));
                    }
                }
                _ => {
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::InvalidAttribute,
                        format!("unknown layout attribute `@{attr_name}`"),
                        attribute.name.span,
                        "expected `@layout(\"C\")`, `@packed`, or `@align(N)`".to_owned(),
                    ));
                }
            }
        }
        layout
    }

    pub(super) fn layout_query_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        builtin: Builtin,
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        let name = builtin.name();
        if !args.is_empty() {
            for argument in args {
                self.value(body, argument.value);
            }
            self.diagnostics.push(Diagnostic::new(
                ErrorName::WrongArgumentCount,
                format!("`{name}` takes no arguments, and {} given", args.len()),
                span,
                format!("pass the type as a type argument, as in `{name}<Header>()`"),
            ));
            return Type::Error;
        }
        let [target] = type_args else {
            self.diagnostics.push(Diagnostic::new(
                ErrorName::TypeArguments,
                format!(
                    "`{name}` takes 1 type argument, and {} given",
                    type_args.len()
                ),
                span,
                format!("write the type to measure, as in `{name}<Header>()`"),
            ));
            return Type::Error;
        };
        let target_ty = match self.written_type(*target) {
            Type::Void => self.no_value_type(self.tree.type_span(*target)),
            ty => ty,
        };
        let is_align = builtin == Builtin::AlignOf;
        self.layout_queries.insert(id, (is_align, target_ty));
        Type::Integer(Integer::Usize)
    }

    // low-level #volatile
    pub(super) fn volatile_namespace_called(
        &mut self,
        body: &mut Body,
        id: ExprId,
        name: Name,
        type_args: &[TypeId],
        args: &[Argument],
    ) -> Type {
        let text = self.tree.text(name.symbol);
        let span = self.tree.expr_span(id);
        if let Some(&first) = type_args.first() {
            self.takes_no_type_arguments(text, &[first]);
        }
        match text {
            "read" => {
                self.require_unsafe(body, span, "volatile read through a `Pointer`");
                if args.len() != 1 || args[0].spread {
                    for argument in args {
                        self.value(body, argument.value);
                    }
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::WrongArgumentCount,
                        format!("`volatile.read` takes 1 argument, and {} given", args.len()),
                        span,
                        "pass a `Pointer<T>`".to_owned(),
                    ));
                    return Type::Error;
                }
                let ptr_expr = args[0].value;
                let found = self.value(body, ptr_expr);
                match self.resolve(found) {
                    Type::Pointer(pointer) => self.pointee(pointer),
                    Type::Error => Type::Error,
                    other => {
                        let described = self.described(other);
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::TypeMismatch,
                            format!("expected a `Pointer`, found {described}"),
                            self.tree.expr_span(ptr_expr),
                            format!("this is {described}"),
                        ));
                        Type::Error
                    }
                }
            }
            "write" => {
                self.require_unsafe(body, span, "volatile write through a `Pointer`");
                if args.len() != 2 || args.iter().any(|arg| arg.spread) {
                    for argument in args {
                        self.value(body, argument.value);
                    }
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::WrongArgumentCount,
                        format!(
                            "`volatile.write` takes 2 arguments, and {} given",
                            args.len()
                        ),
                        span,
                        "pass a `Pointer<T>` and a value".to_owned(),
                    ));
                    return Type::Error;
                }
                let ptr_expr = args[0].value;
                let val_expr = args[1].value;
                let found = self.value(body, ptr_expr);
                let inner = match self.resolve(found) {
                    Type::Pointer(pointer) => self.pointee(pointer),
                    Type::Error => {
                        self.value(body, val_expr);
                        return Type::Error;
                    }
                    other => {
                        self.value(body, val_expr);
                        let described = self.described(other);
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::TypeMismatch,
                            format!("expected a `Pointer`, found {described}"),
                            self.tree.expr_span(ptr_expr),
                            format!("this is {described}"),
                        ));
                        return Type::Error;
                    }
                };
                let val_ty = self.value_for(body, val_expr, Some(inner));
                if val_ty != Type::Error && !self.fit(val_expr, val_ty, inner) {
                    let expected_text = self.described(inner);
                    let found_text = self.described(val_ty);
                    self.diagnostics.push(Diagnostic::new(
                        ErrorName::TypeMismatch,
                        format!("expected {expected_text}, found {found_text}"),
                        self.tree.expr_span(val_expr),
                        format!("this is {found_text}"),
                    ));
                }
                Type::Void
            }
            _ => {
                for argument in args {
                    self.value(body, argument.value);
                }
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("`volatile` has no `{text}`"),
                    name.span,
                    "use `volatile.read(ptr)` or `volatile.write(ptr, value)`".to_owned(),
                ));
                Type::Error
            }
        }
    }
}

fn align_up(offset: u64, align: u64) -> u64 {
    if align <= 1 {
        return offset;
    }
    let rem = offset % align;
    if rem == 0 {
        offset
    } else {
        offset + (align - rem)
    }
}

impl Types {
    /// Returns `(size, alignment)` in bytes for `ty` on 64-bit targets.
    // low-level #controlling-layout
    pub fn type_layout(&self, ty: Type) -> (u64, u64) {
        match ty {
            Type::Boolean | Type::Null => (1, 1),
            Type::F32 | Type::StringSet(_) => (4, 4),
            Type::Number
            | Type::StringPos
            | Type::Array(_)
            | Type::Promise(_)
            | Type::Channel(_)
            | Type::Shared(_)
            | Type::Weak(_)
            | Type::TaskGroup
            | Type::Pointer(_) => (8, 8),
            Type::Atomic(atomic) => self.type_layout(self.atomic_inner(atomic)),
            Type::Arena => (32, 8),
            Type::Integer(integer) => {
                let bytes = u64::from(integer.bits()) / 8;
                (bytes, bytes)
            }
            Type::String => (24, 8),
            Type::View(..) | Type::Function(_) => (16, 8),
            Type::Enum(of) => self.type_layout(self.kept_as(of)),
            Type::Optional(optional) => match self.inner(optional) {
                Type::String => (24, 8),
                Type::Pointer(_) => (8, 8),
                Type::Object(obj) if self.is_recursive(obj) => (8, 8),
                inner => {
                    let (size, align) = self.type_layout(inner);
                    let align = align.max(1);
                    let offset = align_up(1, align);
                    (align_up(offset + size, align), align)
                }
            },
            Type::Union(union) => {
                let mut max_size = 0u64;
                for &member in self.members(union) {
                    let (size, _) = self.type_layout(member);
                    max_size = max_size.max(size);
                }
                let words = max_size.div_ceil(8).max(1);
                (8 + words * 8, 8)
            }
            Type::Object(object) if self.is_interface(object) => (16, 8),
            Type::Object(object) => {
                let layout = self.layout(object);
                let mut offset = 0u64;
                let mut natural_align = 1u64;
                for field in self.fields(object) {
                    let (f_size, f_align) = self.type_layout(field.ty);
                    if layout.packed {
                        offset += f_size;
                    } else {
                        offset = align_up(offset, f_align);
                        offset += f_size;
                        natural_align = natural_align.max(f_align);
                    }
                }
                let align = layout
                    .align
                    .map_or(natural_align, |a| natural_align.max(u64::from(a)));
                (align_up(offset, align), align)
            }
            Type::FixedArray(fixed) => {
                let (size, align) = self.type_layout(self.fixed_element(fixed));
                (size * self.fixed_length(fixed) as u64, align)
            }
            Type::Void | Type::Error | Type::Undecided(_) => (0, 1),
        }
    }

    pub fn size_of(&self, ty: Type) -> u64 {
        self.type_layout(ty).0
    }

    pub fn align_of(&self, ty: Type) -> u64 {
        self.type_layout(ty).1
    }
}
