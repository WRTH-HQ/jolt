//! LLVM code for fixed-size inline arrays (`Array<T, N>` and `Array.fill(v)`).
// low-level #fixed-size-arrays

use inkwell::IntPredicate;
use inkwell::types::{ArrayType, BasicType};
use inkwell::values::{BasicValueEnum, IntValue, PointerValue};

use jolt_sema::types::{FixedArray, Type};
use jolt_syntax::syntax::{Argument, ExprId, Name};

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn fixed_array_type(&self, fixed: FixedArray) -> ArrayType<'ctx> {
        let elem = self.llvm_type(self.types.fixed_element(fixed));
        let len = self.types.fixed_length(fixed) as u32;
        elem.array_type(len)
    }

    pub(super) fn fixed_array_literal(
        &mut self,
        fixed: FixedArray,
        elements: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let ty = Type::FixedArray(fixed);
        let elem_ty = self.types.fixed_element(fixed);
        let elem_llvm = self.llvm_type(elem_ty);
        let place = self.room(ty)?;
        let so_far = self.held_so_far();
        for (index, argument) in elements.iter().enumerate() {
            let value = self.value(argument.value)?;
            self.hold(value, elem_ty);
            let idx = self.size_type.const_int(index as u64, false);
            // SAFETY: `index < elements.len() == fixed_length(fixed)`.
            let slot = unsafe { self.builder.build_gep(elem_llvm, place, &[idx], "slot")? };
            self.builder.build_store(slot, value)?;
        }
        self.used(so_far);
        self.builder.build_load(self.llvm_type(ty), place, "fixed")
    }

    pub(super) fn fixed_array_fill(
        &mut self,
        id: ExprId,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.of(id);
        let Type::FixedArray(fixed) = ty else {
            unreachable!("the checker gives `Array.fill` a fixed-size array type");
        };
        let elem_ty = self.types.fixed_element(fixed);
        let elem_llvm = self.llvm_type(elem_ty);
        let len = self.types.fixed_length(fixed);
        let place = self.room(ty)?;
        let initial = self.value(args[0].value)?;
        if len == 0 {
            self.release(initial, elem_ty)?;
            return self.builder.build_load(self.llvm_type(ty), place, "filled");
        }
        let function = self.function();
        let header = self.context.append_basic_block(function, "fill.head");
        let body = self.context.append_basic_block(function, "fill.body");
        let done = self.context.append_basic_block(function, "fill.done");
        let counter = self.room_of(self.size_type)?;
        let zero = self.size_type.const_zero();
        let count = self.size_type.const_int(len as u64, false);
        self.builder.build_store(counter, zero)?;
        self.builder.build_unconditional_branch(header)?;

        self.builder.position_at_end(header);
        let index = self
            .builder
            .build_load(self.size_type, counter, "index")?
            .into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, index, count, "more")?;
        self.builder.build_conditional_branch(more, body, done)?;

        self.builder.position_at_end(body);
        self.retain(initial, elem_ty)?;
        let copied = self.copied(initial, elem_ty)?;
        // SAFETY: `index < len`, which is the exact length of `place`.
        let slot = unsafe { self.builder.build_gep(elem_llvm, place, &[index], "slot")? };
        self.builder.build_store(slot, copied)?;
        let next = self
            .builder
            .build_int_add(index, self.size_type.const_int(1, false), "next")?;
        self.builder.build_store(counter, next)?;
        self.builder.build_unconditional_branch(header)?;

        self.builder.position_at_end(done);
        self.release(initial, elem_ty)?;
        self.builder.build_load(self.llvm_type(ty), place, "filled")
    }

    pub(super) fn fixed_array_method(
        &mut self,
        id: ExprId,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let Type::FixedArray(fixed) = self.types.of(object) else {
            unreachable!("the checker allows fixed-array methods only on `Array<T, N>`");
        };
        let elem_ty = self.types.fixed_element(fixed);
        let (elements, length) = self.elements_of(object)?;
        let result = match self.tree.text(name.symbol) {
            "pointer" => elements.into(),
            "view" => self.viewed_of(id, (elements, length), elem_ty, args)?,
            "slice" => self.sliced_of((elements, length), elem_ty, args)?,
            other => {
                unreachable!("the checker handles only known fixed-array methods, not {other}")
            }
        };
        Ok(Some(result))
    }

    pub(super) fn fixed_arrays_equal(
        &mut self,
        fixed: FixedArray,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let ty = Type::FixedArray(fixed);
        let elem_ty = self.types.fixed_element(fixed);
        let elem_llvm = self.llvm_type(elem_ty);
        let len = self.types.fixed_length(fixed);
        if len == 0 {
            return Ok(self.context.bool_type().const_all_ones());
        }
        let left_place = self.room(ty)?;
        let right_place = self.room(ty)?;
        self.builder.build_store(left_place, left)?;
        self.builder.build_store(right_place, right)?;

        let function = self.function();
        let header = self.context.append_basic_block(function, "feq.head");
        let body = self.context.append_basic_block(function, "feq.body");
        let next_bb = self.context.append_basic_block(function, "feq.next");
        let done = self.context.append_basic_block(function, "feq.done");

        let counter = self.room_of(self.size_type)?;
        let result = self.room_of(self.context.bool_type())?;
        let count = self.size_type.const_int(len as u64, false);
        self.builder
            .build_store(counter, self.size_type.const_zero())?;
        self.builder
            .build_store(result, self.context.bool_type().const_all_ones())?;
        self.builder.build_unconditional_branch(header)?;

        self.builder.position_at_end(header);
        let index = self
            .builder
            .build_load(self.size_type, counter, "index")?
            .into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, index, count, "more")?;
        self.builder.build_conditional_branch(more, body, done)?;

        self.builder.position_at_end(body);
        // SAFETY: `index < len`.
        let l_slot = unsafe {
            self.builder
                .build_gep(elem_llvm, left_place, &[index], "l_slot")?
        };
        // SAFETY: `index < len`.
        let r_slot = unsafe {
            self.builder
                .build_gep(elem_llvm, right_place, &[index], "r_slot")?
        };
        let l_val = self.builder.build_load(elem_llvm, l_slot, "l_val")?;
        let r_val = self.builder.build_load(elem_llvm, r_slot, "r_val")?;
        let same = self.equal(elem_ty, l_val, r_val, true)?;
        let diff = self.context.append_basic_block(function, "feq.diff");
        self.builder.build_conditional_branch(same, next_bb, diff)?;

        self.builder.position_at_end(diff);
        self.builder
            .build_store(result, self.context.bool_type().const_zero())?;
        self.builder.build_unconditional_branch(done)?;

        self.builder.position_at_end(next_bb);
        let next = self
            .builder
            .build_int_add(index, self.size_type.const_int(1, false), "next")?;
        self.builder.build_store(counter, next)?;
        self.builder.build_unconditional_branch(header)?;

        self.builder.position_at_end(done);
        Ok(self
            .builder
            .build_load(self.context.bool_type(), result, "same")?
            .into_int_value())
    }

    pub(super) fn show_fixed_elements(
        &mut self,
        value: BasicValueEnum<'ctx>,
        fixed: FixedArray,
        mut each: impl FnMut(&mut Self, BasicValueEnum<'ctx>, Type) -> Built<()>,
    ) -> Built<()> {
        let ty = Type::FixedArray(fixed);
        let elem_ty = self.types.fixed_element(fixed);
        let elem_llvm = self.llvm_type(elem_ty);
        let len = self.types.fixed_length(fixed);
        if len == 0 {
            return Ok(());
        }
        let place = self.room(ty)?;
        self.builder.build_store(place, value)?;
        let counter = self.room_of(self.size_type)?;
        let count = self.size_type.const_int(len as u64, false);
        self.builder
            .build_store(counter, self.size_type.const_zero())?;

        let function = self.function();
        let header = self.context.append_basic_block(function, "feach.head");
        let body = self.context.append_basic_block(function, "feach.body");
        let done = self.context.append_basic_block(function, "feach.done");
        self.builder.build_unconditional_branch(header)?;

        self.builder.position_at_end(header);
        let index = self
            .builder
            .build_load(self.size_type, counter, "index")?
            .into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, index, count, "more")?;
        self.builder.build_conditional_branch(more, body, done)?;

        self.builder.position_at_end(body);
        // SAFETY: `index < len`.
        let slot = unsafe { self.builder.build_gep(elem_llvm, place, &[index], "slot")? };
        let elem = self.builder.build_load(elem_llvm, slot, "elem")?;
        each(self, elem, elem_ty)?;
        let next = self
            .builder
            .build_int_add(index, self.size_type.const_int(1, false), "next")?;
        self.builder.build_store(counter, next)?;
        self.builder.build_unconditional_branch(header)?;

        self.builder.position_at_end(done);
        Ok(())
    }

    pub(super) fn copy_fixed_array(
        &mut self,
        value: BasicValueEnum<'ctx>,
        fixed: FixedArray,
    ) -> Built<BasicValueEnum<'ctx>> {
        let ty = Type::FixedArray(fixed);
        let elem_ty = self.types.fixed_element(fixed);
        if !self.holds_array(elem_ty) {
            return Ok(value);
        }
        let elem_llvm = self.llvm_type(elem_ty);
        let len = self.types.fixed_length(fixed);
        let src = self.room(ty)?;
        let dst = self.room(ty)?;
        self.builder.build_store(src, value)?;

        let counter = self.room_of(self.size_type)?;
        let count = self.size_type.const_int(len as u64, false);
        self.builder
            .build_store(counter, self.size_type.const_zero())?;

        let function = self.function();
        let header = self.context.append_basic_block(function, "fcpy.head");
        let body = self.context.append_basic_block(function, "fcpy.body");
        let done = self.context.append_basic_block(function, "fcpy.done");
        self.builder.build_unconditional_branch(header)?;

        self.builder.position_at_end(header);
        let index = self
            .builder
            .build_load(self.size_type, counter, "index")?
            .into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, index, count, "more")?;
        self.builder.build_conditional_branch(more, body, done)?;

        self.builder.position_at_end(body);
        // SAFETY: `index < len`.
        let src_slot = unsafe { self.builder.build_gep(elem_llvm, src, &[index], "src")? };
        // SAFETY: `index < len`.
        let dst_slot = unsafe { self.builder.build_gep(elem_llvm, dst, &[index], "dst")? };
        let elem = self.builder.build_load(elem_llvm, src_slot, "elem")?;
        let own = self.copied(elem, elem_ty)?;
        self.builder.build_store(dst_slot, own)?;
        let next = self
            .builder
            .build_int_add(index, self.size_type.const_int(1, false), "next")?;
        self.builder.build_store(counter, next)?;
        self.builder.build_unconditional_branch(header)?;

        self.builder.position_at_end(done);
        self.builder.build_load(self.llvm_type(ty), dst, "copied")
    }

    pub(super) fn fixed_array_place(
        &mut self,
        id: ExprId,
        object: ExprId,
        index: ExprId,
        fixed: FixedArray,
    ) -> Built<(PointerValue<'ctx>, Type, super::object::Temporary<'ctx>)> {
        let elem_ty = self.types.fixed_element(fixed);
        let elem_llvm = self.llvm_type(elem_ty);
        let len = self
            .size_type
            .const_int(self.types.fixed_length(fixed) as u64, false);
        let (place, temporary) = self.object_place(object)?;
        let idx = self.checked_index(index, len, self.tree.expr_span(id))?;
        // SAFETY: `idx` was checked against `len`.
        let elem_ptr = unsafe {
            self.builder
                .build_gep(elem_llvm, place, &[idx], "element")?
        };
        Ok((elem_ptr, elem_ty, temporary))
    }
}
