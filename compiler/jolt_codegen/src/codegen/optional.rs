//! LLVM code for optional values. A `T?` is a bit that says whether the
//! value is there, and then the `T`. A `string?` has no bit: the address
//! of a string is never zero, so zero stands for `null`.

use inkwell::AddressSpace;
use inkwell::module::Linkage;
use inkwell::types::BasicTypeEnum;
use inkwell::values::{BasicValueEnum, IntValue, PointerValue};

use jolt_sema::types::{Optional, Type};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{Argument, BinaryOp, Expr, ExprId, Name};

use super::bug::Bug;
use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn optional_type(&self, optional: Optional) -> BasicTypeEnum<'ctx> {
        match self.types.inner(optional) {
            Type::String => self.string_type.into(),
            Type::Pointer(_) => self.context.ptr_type(AddressSpace::default()).into(),
            Type::Object(obj) if self.types.is_recursive(obj) => {
                self.context.ptr_type(AddressSpace::default()).into()
            }
            inner => {
                let fields = [self.context.bool_type().into(), self.llvm_type(inner)];
                self.context.struct_type(&fields, false).into()
            }
        }
    }

    pub(super) fn inner(&self, ty: Type) -> Type {
        let Type::Optional(optional) = ty else {
            unreachable!("the checker accepts only an optional value here");
        };
        self.types.inner(optional)
    }

    pub(super) fn null(&self, ty: Type) -> BasicValueEnum<'ctx> {
        self.llvm_type(ty).const_zero()
    }

    /// A place that holds `null` as a `ty` for as long as the program
    /// runs: what a borrow of no object points at. It is not constant,
    /// for an object lent as a wider type is stored back where it came
    /// from, and so is `null`. Nothing stores anything else: a place that
    /// holds `null` has no field to change.
    // ownership #3
    pub(super) fn null_place(&self, ty: Type) -> PointerValue<'ctx> {
        let null = self.module.add_global(self.llvm_type(ty), None, "null");
        null.set_initializer(&self.null(ty));
        null.set_linkage(Linkage::Private);
        null.as_pointer_value()
    }

    pub(super) fn some(
        &self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        if matches!(self.inner(ty), Type::String | Type::Pointer(_)) {
            return Ok(value);
        }
        if let Type::Object(obj) = self.inner(ty)
            && self.types.is_recursive(obj)
        {
            return Ok(self.box_value(value, obj)?.into());
        }
        let there = self.context.bool_type().const_all_ones();
        let empty = self.llvm_type(ty).into_struct_type().get_undef();
        let marked = self.builder.build_insert_value(empty, there, 0, "marked")?;
        let filled = self.builder.build_insert_value(marked, value, 1, "some")?;
        Ok(filled.into_struct_value().into())
    }

    pub(super) fn is_present(
        &self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<IntValue<'ctx>> {
        if matches!(self.inner(ty), Type::Pointer(_)) || self.is_boxed_optional(ty) {
            return self
                .builder
                .build_is_not_null(value.into_pointer_value(), "present");
        }
        let value = value.into_struct_value();
        if self.inner(ty) == Type::String {
            let buffer = self.builder.build_extract_value(value, 2, "buffer")?;
            return self
                .builder
                .build_is_not_null(buffer.into_pointer_value(), "present");
        }
        let first = self.builder.build_extract_value(value, 0, "first")?;
        Ok(first.into_int_value())
    }

    pub(super) fn unwrapped(
        &self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        if matches!(self.inner(ty), Type::String | Type::Pointer(_)) {
            return Ok(value);
        }
        if self.is_boxed_optional(ty) {
            let inner = self.inner(ty);
            return self.builder.build_load(
                self.llvm_type(inner),
                value.into_pointer_value(),
                "unboxed",
            );
        }
        self.builder
            .build_extract_value(value.into_struct_value(), 1, "inside")
    }

    pub(super) fn narrowed(
        &self,
        value: BasicValueEnum<'ctx>,
        declared: Type,
        ty: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        if declared == ty {
            return Ok(value);
        }
        // types #optional
        if let (Type::Optional(_), Type::Optional(_)) = (declared, ty) {
            let inside = self.unwrapped(value, declared)?;
            let left = self.narrowed(inside, self.inner(declared), self.inner(ty))?;
            let present = self.is_present(value, declared)?;
            let (some, null) = (self.some(left, ty)?, self.null(ty));
            return self.builder.build_select(present, some, null, "left");
        }
        let (value, inside) = match declared {
            Type::Optional(_) => (self.unwrapped(value, declared)?, self.inner(declared)),
            _ => (value, declared),
        };
        // types #union-types
        match (inside, ty) {
            _ if inside == ty => Ok(value),
            (Type::StringSet(_), Type::StringSet(_)) => Ok(value),
            _ => self.out_of_union(value, inside, ty),
        }
    }

    pub(super) fn narrowed_place(
        &self,
        place: PointerValue<'ctx>,
        declared: Type,
        ty: Type,
    ) -> Built<PointerValue<'ctx>> {
        if declared == ty {
            return Ok(place);
        }
        let (place, inside) = match declared {
            Type::Optional(_)
                if matches!(self.inner(declared), Type::String | Type::Pointer(_)) =>
            {
                (place, self.inner(declared))
            }
            Type::Optional(_) if self.is_boxed_optional(declared) => {
                let ptr_ty = self.context.ptr_type(AddressSpace::default());
                let boxed = self
                    .builder
                    .build_load(ptr_ty, place, "boxed")?
                    .into_pointer_value();
                (boxed, self.inner(declared))
            }
            Type::Optional(_) => {
                let optional = self.llvm_type(declared).into_struct_type();
                let inside = self
                    .builder
                    .build_struct_gep(optional, place, 1, "inside")?;
                (inside, self.inner(declared))
            }
            _ => (place, declared),
        };
        match (inside, ty) {
            _ if inside == ty => Ok(place),
            (Type::StringSet(_), Type::StringSet(_)) => Ok(place),
            _ => self.place_in_union(place, inside, ty),
        }
    }

    pub(super) fn present(&mut self, id: ExprId) -> Built<IntValue<'ctx>> {
        if self.is_lent_or_null(id) && matches!(self.types.of(id), Type::Optional(_)) {
            let address = self.lent_address(id)?;
            return self.has_object(address);
        }
        // What the checks have left of a value is not kept as that type.
        let (place, ty, temporary) = match self.declared_place(id)? {
            Some(kept) => kept,
            None => {
                let (place, temporary) = self.object_place(id)?;
                (place, self.types.of(id), temporary)
            }
        };
        let value = self
            .builder
            .build_load(self.llvm_type(ty), place, "value")?;
        let present = self.is_present(value, ty)?;
        self.release_temporary(temporary)?;
        Ok(present)
    }

    pub(super) fn compared_with_null(&self, left: ExprId, right: ExprId) -> Option<ExprId> {
        let is_optional = |id| matches!(self.types.of(id), Type::Optional(_));
        match (self.tree.expr(left), self.tree.expr(right)) {
            (_, Expr::Null) if is_optional(left) => Some(left),
            (Expr::Null, _) if is_optional(right) => Some(right),
            _ => None,
        }
    }

    pub(super) fn is_null(&mut self, op: BinaryOp, value: ExprId) -> Built<IntValue<'ctx>> {
        let present = self.present(value)?;
        if op == BinaryOp::NotEqual {
            Ok(present)
        } else {
            self.builder.build_not(present, "absent")
        }
    }

    pub(super) fn guard_present(&mut self, present: IntValue<'ctx>, span: Span) -> Built<()> {
        let mark = Span::new(span.end.saturating_sub(1), span.end);
        self.guard(present, Bug::NullValue, mark, "`!` was given `null`")
    }

    /// Writes `operand!`: the value inside, held by the caller.
    pub(super) fn non_null(&mut self, id: ExprId, operand: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.used_as(operand);
        let value = self.value(operand)?;
        let present = self.is_present(value, ty)?;
        self.guard_present(present, self.tree.expr_span(id))?;
        let inner = self.unwrapped(value, ty)?;
        if self.is_boxed_optional(ty) {
            self.retain(inner, self.inner(ty))?;
            self.release(value, ty)?;
        }
        Ok(inner)
    }

    pub(super) fn non_null_place(
        &mut self,
        id: ExprId,
        operand: ExprId,
        place: PointerValue<'ctx>,
    ) -> Built<PointerValue<'ctx>> {
        let ty = self.types.of(operand);
        let value = self
            .builder
            .build_load(self.llvm_type(ty), place, "value")?;
        let present = self.is_present(value, ty)?;
        self.guard_present(present, self.tree.expr_span(id))?;
        self.narrowed_place(place, ty, self.types.of(id))
    }

    /// Writes `left ?? right`. The right side runs only when the left one
    /// is `null`.
    pub(super) fn nullish_or(
        &mut self,
        id: ExprId,
        left: ExprId,
        right: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let (ty, left_ty) = (self.types.of(id), self.types.of(left));
        let function = self.function();
        let there = self.context.append_basic_block(function, "there");
        let absent = self.context.append_basic_block(function, "absent");
        let after = self.context.append_basic_block(function, "after");

        let value = self.value(left)?;
        let present = self.is_present(value, left_ty)?;
        self.builder
            .build_conditional_branch(present, there, absent)?;

        self.builder.position_at_end(there);
        let kept = self.narrowed(value, left_ty, ty)?;
        if self.is_boxed_optional(left_ty) && left_ty != ty {
            self.retain(kept, ty)?;
            self.release(value, left_ty)?;
        }
        let there_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(absent);
        let other = self.value(right)?;
        let absent_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.llvm_type(ty), "result")?;
        result.add_incoming(&[(&kept, there_end), (&other, absent_end)]);
        Ok(result.as_basic_value())
    }

    /// Writes `target ??= value`, and gives what the target holds after
    /// it. The value is worked out, and stored, only when the target holds
    /// `null`.
    pub(super) fn assign_if_null(
        &mut self,
        id: ExprId,
        target: ExprId,
        value: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.of(id);
        let function = self.function();
        let there = self.context.append_basic_block(function, "there");
        let absent = self.context.append_basic_block(function, "absent");
        let after = self.context.append_basic_block(function, "after");

        let (place, declared) = self.place(target)?;
        let held = self
            .builder
            .build_load(self.llvm_type(declared), place, "held")?;
        let present = self.is_present(held, declared)?;
        self.builder
            .build_conditional_branch(present, there, absent)?;

        self.builder.position_at_end(there);
        let kept = self.narrowed(held, declared, ty)?;
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(absent);
        let new = self.value(value)?;
        let stored = self.widen(new, ty, declared)?;
        self.builder.build_store(place, stored)?;
        let absent_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.llvm_type(ty), "result")?;
        result.add_incoming(&[(&kept, there), (&new, absent_end)]);
        Ok(result.as_basic_value())
    }

    pub(super) fn cloned_where_present(
        &mut self,
        id: ExprId,
        object: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let (ty, object_ty) = (self.types.of(id), self.types.used_as(object));
        let value = self.value(object)?;
        let Type::Optional(_) = object_ty else {
            let own = self.copied(value, object_ty)?;
            return self.some(own, ty);
        };
        let inner = self.inner(object_ty);
        let function = self.function();
        let there = self.context.append_basic_block(function, "there");
        let after = self.context.append_basic_block(function, "after");
        let present = self.is_present(value, object_ty)?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(present, there, after)?;

        self.builder.position_at_end(there);
        let held = self.unwrapped(value, object_ty)?;
        let own = self.copied(held, inner)?;
        let some = self.some(own, ty)?;
        let there_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let copy = self.builder.build_phi(self.llvm_type(ty), "copy")?;
        copy.add_incoming(&[(&some, there_end), (&self.null(ty), start)]);
        Ok(copy.as_basic_value())
    }

    pub(super) fn optional_member(
        &mut self,
        id: ExprId,
        object: ExprId,
        name: Name,
    ) -> Built<BasicValueEnum<'ctx>> {
        let (ty, object_ty) = (self.types.of(id), self.types.of(object));
        let inner = self.inner(object_ty);
        let function = self.function();
        let there = self.context.append_basic_block(function, "there");
        let after = self.context.append_basic_block(function, "after");

        let (place, temporary) = self.object_place(object)?;
        let hold_so_far = self.held_so_far();
        if let Some((temp_place, temp_ty)) = temporary {
            self.hold_kept(temp_place, temp_ty);
        }
        let held = self
            .builder
            .build_load(self.llvm_type(object_ty), place, "object")?;
        let present = self.is_present(held, object_ty)?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(present, there, after)?;

        self.builder.position_at_end(there);
        let inside = self.narrowed_place(place, object_ty, inner)?;
        let (value, field_ty) = if let Some(&getter) = self.types.methods_called().get(&id) {
            let value = self
                .value_called_on_place(getter, &[], inside)?
                .expect("a getter returns a value");
            (value, self.types.result(getter))
        } else if matches!(inner, Type::Array(_)) {
            let pointer = self.context.ptr_type(AddressSpace::default());
            let block = self.builder.build_load(pointer, inside, "array")?;
            let length = self.length(block)?;
            let number = self.context.f64_type();
            let length = self
                .builder
                .build_unsigned_int_to_float(length, number, "length")?;
            (length.into(), Type::Number)
        } else if matches!(inner, Type::View(..)) {
            let view = self
                .builder
                .build_load(self.llvm_type(inner), inside, "view")?;
            let (_, count) = self.view_parts(view)?;
            let number = self.context.f64_type();
            let length = self
                .builder
                .build_unsigned_int_to_float(count, number, "length")?;
            (length.into(), Type::Number)
        } else if let Type::Object(tuple) = inner
            && self.types.is_tuple(tuple)
        {
            let len = self.types.fields(tuple).len() as f64;
            (
                self.context.f64_type().const_float(len).into(),
                Type::Number,
            )
        } else if inner == Type::String {
            let string = self
                .builder
                .build_load(self.llvm_type(Type::String), inside, "string")?;
            let value = self.string_member_of(string, name)?;
            let member_ty = match self.tree.text(name.symbol) {
                "start" | "end" => Type::StringPos,
                _ => Type::Number,
            };
            (value, member_ty)
        } else {
            let (field, field_ty) = self.field_place(inside, inner, name)?;
            let value = self
                .builder
                .build_load(self.llvm_type(field_ty), field, "value")?;
            self.retain(value, field_ty)?;
            (value, field_ty)
        };
        let value = self.widen(value, field_ty, ty)?;
        let there_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.llvm_type(ty), "result")?;
        result.add_incoming(&[(&self.null(ty), start), (&value, there_end)]);
        self.used(hold_so_far);
        self.release_temporary(temporary)?;
        Ok(result.as_basic_value())
    }

    pub(super) fn optional_index(
        &mut self,
        id: ExprId,
        object: ExprId,
        index: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let (ty, object_ty) = (self.types.of(id), self.types.of(object));
        let inner = self.inner(object_ty);
        let function = self.function();
        let there = self.context.append_basic_block(function, "there");
        let after = self.context.append_basic_block(function, "after");

        let (place, temporary) = self.object_place(object)?;
        let hold_so_far = self.held_so_far();
        if let Some((temp_place, temp_ty)) = temporary {
            self.hold_kept(temp_place, temp_ty);
        }
        let held = self
            .builder
            .build_load(self.llvm_type(object_ty), place, "object")?;
        let present = self.is_present(held, object_ty)?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(present, there, after)?;

        self.builder.position_at_end(there);
        let inside = self.narrowed_place(place, object_ty, inner)?;
        let span = self.tree.expr_span(id);
        let (elem_place, elem_ty) = if let Type::Object(tuple) = inner {
            let Expr::Number(symbol) = self.tree.expr(index) else {
                unreachable!("the checker accepts only a literal index on a tuple");
            };
            let slot = jolt_syntax::literal::whole(self.tree.text(*symbol))
                .expect("the checker accepts only a whole-number index on a tuple")
                as u32;
            let field_ty = self.types.fields(tuple)[slot as usize].ty;
            let struct_type = self.object_type(tuple);
            let field = self
                .builder
                .build_struct_gep(struct_type, inside, slot, "slot")?;
            (field, field_ty)
        } else if let Type::View(..) = inner {
            let (_, element) = self.element(inner);
            let view = self
                .builder
                .build_load(self.llvm_type(inner), inside, "view")?;
            let (first, count) = self.view_parts(view)?;
            let idx = self.checked_index(index, count, span)?;
            let llvm = self.llvm_type(element);
            // SAFETY: the index was checked against the count of the view.
            let elem = unsafe { self.builder.build_gep(llvm, first, &[idx], "element")? };
            (elem, element)
        } else {
            let (_, element) = self.element(inner);
            let pointer = self.context.ptr_type(AddressSpace::default());
            let block = self.builder.build_load(pointer, inside, "array")?;
            let length = self.length(block)?;
            let idx = self.checked_index(index, length, span)?;
            let elements = self.array_call(self.runtime.array_elements, &[block])?;
            let llvm = self.llvm_type(element);
            // SAFETY: the index was checked against the length of the array.
            let elem = unsafe {
                self.builder
                    .build_gep(llvm, elements.into_pointer_value(), &[idx], "element")?
            };
            (elem, element)
        };
        let value = self
            .builder
            .build_load(self.llvm_type(elem_ty), elem_place, "element")?;
        self.retain(value, elem_ty)?;
        let value = self.widen(value, elem_ty, ty)?;
        let there_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.llvm_type(ty), "result")?;
        result.add_incoming(&[(&self.null(ty), start), (&value, there_end)]);
        self.used(hold_so_far);
        self.release_temporary(temporary)?;
        Ok(result.as_basic_value())
    }

    pub(super) fn optional_call(
        &mut self,
        id: ExprId,
        callee: ExprId,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let ty = self.types.of(id);
        let callee_ty = self.types.of(callee);
        let inner = self.inner(callee_ty);
        let Type::Function(callable) = inner else {
            unreachable!("the checker accepts only an optional function in `?.(`");
        };
        let inner_result = self.types.callable(callable).result;
        let function = self.function();
        let there = self.context.append_basic_block(function, "there");
        let after = self.context.append_basic_block(function, "after");

        let (place, temporary) = self.object_place(callee)?;
        let hold_so_far = self.held_so_far();
        if let Some((temp_place, temp_ty)) = temporary {
            self.hold_kept(temp_place, temp_ty);
        }
        let value = self
            .builder
            .build_load(self.llvm_type(callee_ty), place, "callee")?;
        let present = self.is_present(value, callee_ty)?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(present, there, after)?;

        self.builder.position_at_end(there);
        let held = self.unwrapped(value, callee_ty)?;
        let called = self.call_held(held.into_struct_value(), callable, args)?;
        let wrapped = if ty == Type::Void {
            None
        } else {
            let called = called.expect("a non-void function returns a value");
            Some(self.widen(called, inner_result, ty)?)
        };
        let there_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = match wrapped {
            Some(wrapped) => {
                let phi = self.builder.build_phi(self.llvm_type(ty), "result")?;
                phi.add_incoming(&[(&self.null(ty), start), (&wrapped, there_end)]);
                Some(phi.as_basic_value())
            }
            None => None,
        };
        self.used(hold_so_far);
        self.release_temporary(temporary)?;
        Ok(result)
    }

    pub(super) fn optional_method(
        &mut self,
        id: ExprId,
        callee: ExprId,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let (ty, object_ty) = (self.types.of(id), self.types.of(object));
        let inner = self.inner(object_ty);
        let function = self.function();
        let there = self.context.append_basic_block(function, "there");
        let after = self.context.append_basic_block(function, "after");

        let (place, temporary) = self.object_place(object)?;
        let hold_so_far = self.held_so_far();
        if let Some((temp_place, temp_ty)) = temporary {
            self.hold_kept(temp_place, temp_ty);
        }
        let held = self
            .builder
            .build_load(self.llvm_type(object_ty), place, "object")?;
        let present = self.is_present(held, object_ty)?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(present, there, after)?;

        self.builder.position_at_end(there);
        let inside = self.narrowed_place(place, object_ty, inner)?;
        let (called, result_ty) = if let Some(&method) = self.types.methods_called().get(&callee) {
            let called = self.value_called_on_place(method, args, inside)?;
            (called, self.types.result(method))
        } else if let Type::Object(interface) = inner
            && self.types.is_interface(interface)
        {
            let so_far = self.held_so_far();
            let called =
                self.interface_method_call_on_place(interface, name, args, inside, so_far)?;
            let asked = self
                .types
                .interface_methods(interface)
                .iter()
                .find(|(m, _)| m.symbol == name.symbol)
                .expect("the checker accepts only a declared interface method")
                .1;
            (called, self.types.result(asked))
        } else if matches!(inner, Type::Array(_)) {
            let called = self.array_method_on(id, inside, inner, name, args)?;
            let result_ty = match self.tree.text(name.symbol) {
                "pop" | "shift" | "indexOf" | "lastIndexOf" => ty,
                _ if ty == Type::Void => Type::Void,
                _ => self.inner(ty),
            };
            (called, result_ty)
        } else if matches!(inner, Type::View(..)) {
            let view = self
                .builder
                .build_load(self.llvm_type(inner), inside, "view")?;
            let called = self.view_method_on(id, view, inner, name, args)?;
            let result_ty = match self.tree.text(name.symbol) {
                "indexOf" | "lastIndexOf" => ty,
                _ if ty == Type::Void => Type::Void,
                _ => self.inner(ty),
            };
            (called, result_ty)
        } else if inner == Type::String {
            let string = self
                .builder
                .build_load(self.llvm_type(Type::String), inside, "string")?;
            self.retain(string, Type::String)?;
            let called = self.string_method_on(id, string, name, args)?;
            let result_ty = match self.tree.text(name.symbol) {
                "indexOf" | "lastIndexOf" => ty,
                _ => self.inner(ty),
            };
            (Some(called), result_ty)
        } else {
            let val = self
                .builder
                .build_load(self.llvm_type(inner), inside, "value")?;
            let called = self.text_method_on(id, val, inner, name, args)?;
            (Some(called), Type::String)
        };
        let wrapped = if ty == Type::Void {
            None
        } else {
            let called = called.expect("a non-void method returns a value");
            Some(self.widen(called, result_ty, ty)?)
        };
        let there_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = match wrapped {
            Some(wrapped) => {
                let phi = self.builder.build_phi(self.llvm_type(ty), "result")?;
                phi.add_incoming(&[(&self.null(ty), start), (&wrapped, there_end)]);
                Some(phi.as_basic_value())
            }
            None => None,
        };
        self.used(hold_so_far);
        self.release_temporary(temporary)?;
        Ok(result)
    }

    pub(super) fn optionals_equal(
        &mut self,
        ty: Type,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let function = self.function();
        let compare = self.context.append_basic_block(function, "compare");
        let after = self.context.append_basic_block(function, "after");

        let left_present = self.is_present(left, ty)?;
        let right_present = self.is_present(right, ty)?;
        let both = self
            .builder
            .build_and(left_present, right_present, "both")?;
        let neither = self
            .builder
            .build_or(left_present, right_present, "either")?;
        let neither = self.builder.build_not(neither, "neither")?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(both, compare, after)?;

        self.builder.position_at_end(compare);
        let inner = self.inner(ty);
        let left = self.unwrapped(left, ty)?;
        let right = self.unwrapped(right, ty)?;
        let same = self.equal(inner, left, right, true)?;
        let compare_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.context.bool_type(), "equal")?;
        result.add_incoming(&[(&neither, start), (&same, compare_end)]);
        Ok(result.as_basic_value().into_int_value())
    }

    pub(super) fn widen_optional(
        &self,
        value: BasicValueEnum<'ctx>,
        from: Type,
        to: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        let function = self.function();
        let there = self.context.append_basic_block(function, "there");
        let after = self.context.append_basic_block(function, "after");
        let present = self.is_present(value, from)?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(present, there, after)?;

        self.builder.position_at_end(there);
        let inside = self.unwrapped(value, from)?;
        let inside = self.widen(inside, self.inner(from), self.inner(to))?;
        let wider = self.some(inside, to)?;
        let there_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.llvm_type(to), "wider")?;
        result.add_incoming(&[(&self.null(to), start), (&wider, there_end)]);
        Ok(result.as_basic_value())
    }

    pub(super) fn when_present(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
        then: impl FnOnce(&mut Self, BasicValueEnum<'ctx>, Type) -> Built<()>,
    ) -> Built<()> {
        self.by_presence(value, ty, then, |_| Ok(()))
    }

    /// Runs `then` on the value inside `value`, of the optional type `ty`,
    /// when it is not `null`, and `otherwise` when it is.
    pub(super) fn by_presence(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
        then: impl FnOnce(&mut Self, BasicValueEnum<'ctx>, Type) -> Built<()>,
        otherwise: impl FnOnce(&mut Self) -> Built<()>,
    ) -> Built<()> {
        let function = self.function();
        let there = self.context.append_basic_block(function, "there");
        let absent = self.context.append_basic_block(function, "absent");
        let after = self.context.append_basic_block(function, "after");
        let present = self.is_present(value, ty)?;
        self.builder
            .build_conditional_branch(present, there, absent)?;

        self.builder.position_at_end(there);
        let inside = self.unwrapped(value, ty)?;
        then(self, inside, self.inner(ty))?;
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(absent);
        otherwise(self)?;
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        Ok(())
    }

    // ownership #2
    pub(super) fn optional_taken(&mut self, object: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let (place, declared) = self.place(object)?;
        let held = self
            .builder
            .build_load(self.llvm_type(declared), place, "taken")?;
        self.builder.build_store(place, self.null(declared))?;
        Ok(held)
    }
}
