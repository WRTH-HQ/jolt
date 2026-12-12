//! LLVM code for `std/mem`: `Arena`, `alloc`, `realloc`, `free`, and `asm`.

use inkwell::types::{BasicMetadataTypeEnum, BasicType, StructType};
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, IntValue};
use inkwell::{AddressSpace, InlineAsmDialect, IntPredicate};

use jolt_sema::types::{AsmCall, MemCall, Type};
use jolt_syntax::syntax::{Argument, ExprId, Name};

use super::bug::Bug;
use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn arena_type(&self) -> StructType<'ctx> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let size = self.size_type;
        let flag = self.context.bool_type();
        self.context.struct_type(
            &[pointer.into(), size.into(), size.into(), flag.into()],
            false,
        )
    }

    fn checked_mem_count(&mut self, count: ExprId, what: &str) -> Built<IntValue<'ctx>> {
        let size = self.size_type;
        let ty = self.types.used_as(count);
        let value = self.value(count)?;
        let span = self.tree.expr_span(count);
        match ty {
            Type::Integer(integer) => {
                let value = value.into_int_value();
                if integer.is_signed() {
                    let zero = value.get_type().const_zero();
                    let ok = self.builder.build_int_compare(
                        IntPredicate::SGE,
                        value,
                        zero,
                        "non_neg",
                    )?;
                    self.guard(ok, Bug::InvalidCount, span, what)?;
                    self.builder
                        .build_int_s_extend_or_bit_cast(value, size, "count")
                } else {
                    self.builder
                        .build_int_z_extend_or_bit_cast(value, size, "count")
                }
            }
            _ => {
                let value = value.into_float_value();
                let ok = self.is_count(value)?;
                self.guard(ok, Bug::InvalidCount, span, what)?;
                self.builder
                    .build_float_to_unsigned_int(value, size, "count")
            }
        }
    }

    fn mem_total_bytes(
        &mut self,
        count: IntValue<'ctx>,
        elem_size: u64,
        span: jolt_syntax::source::Span,
    ) -> Built<IntValue<'ctx>> {
        if elem_size == 1 {
            return Ok(count);
        }
        let size_val = self.size_type.const_int(elem_size, false);
        let pair_ty = self.context.struct_type(
            &[self.size_type.into(), self.context.bool_type().into()],
            false,
        );
        let fn_ty = pair_ty.fn_type(&[self.size_type.into(), self.size_type.into()], false);
        let intrinsic = self
            .module
            .get_function("llvm.umul.with.overflow.i64")
            .unwrap_or_else(|| {
                self.module
                    .add_function("llvm.umul.with.overflow.i64", fn_ty, None)
            });
        let call = self
            .builder
            .build_call(intrinsic, &[count.into(), size_val.into()], "mul")?;
        let pair = call
            .try_as_basic_value()
            .expect_basic("umul intrinsic returns struct")
            .into_struct_value();
        let total = self
            .builder
            .build_extract_value(pair, 0, "bytes")?
            .into_int_value();
        let overflowed = self
            .builder
            .build_extract_value(pair, 1, "ovf")?
            .into_int_value();
        let ok = self.builder.build_not(overflowed, "fits")?;
        self.guard(ok, Bug::InvalidCount, span, "allocation size overflowed")?;
        Ok(total)
    }

    pub(super) fn arena_made(&mut self, args: &[Argument]) -> Built<BasicValueEnum<'ctx>> {
        let cap = self.checked_mem_count(
            args[0].value,
            "an arena capacity must be a whole number from 0 up",
        )?;
        let align = self.size_type.const_int(16, false);
        let base = self
            .builder
            .build_call(
                self.runtime.mem_alloc,
                &[cap.into(), align.into()],
                "arena_base",
            )?
            .try_as_basic_value()
            .expect_basic("`jolt_mem_alloc` returns a pointer");
        let zero = self.size_type.const_zero();
        let owned = self.context.bool_type().const_all_ones();
        let mut arena = self.arena_type().get_undef();
        arena = self
            .builder
            .build_insert_value(arena, base, 0, "arena")?
            .into_struct_value();
        arena = self
            .builder
            .build_insert_value(arena, cap, 1, "arena")?
            .into_struct_value();
        arena = self
            .builder
            .build_insert_value(arena, zero, 2, "arena")?
            .into_struct_value();
        arena = self
            .builder
            .build_insert_value(arena, owned, 3, "arena")?
            .into_struct_value();
        Ok(arena.into())
    }

    pub(super) fn arena_release(&mut self, value: BasicValueEnum<'ctx>) -> Built<()> {
        if self.no_runtime {
            return Ok(());
        }
        let arena = value.into_struct_value();
        let base = self
            .builder
            .build_extract_value(arena, 0, "base")?
            .into_pointer_value();
        let owned = self
            .builder
            .build_extract_value(arena, 3, "owned")?
            .into_int_value();
        let not_null = self.builder.build_is_not_null(base, "not_null")?;
        let should_free = self.builder.build_and(owned, not_null, "should_free")?;
        let function = self.function();
        let free_bb = self.context.append_basic_block(function, "arena.free");
        let done_bb = self.context.append_basic_block(function, "arena.done");
        self.builder
            .build_conditional_branch(should_free, free_bb, done_bb)?;
        self.builder.position_at_end(free_bb);
        self.builder
            .build_call(self.runtime.mem_free, &[base.into()], "")?;
        self.builder.build_unconditional_branch(done_bb)?;
        self.builder.position_at_end(done_bb);
        Ok(())
    }

    pub(super) fn arena_member(
        &mut self,
        object: ExprId,
        name: Name,
    ) -> Built<BasicValueEnum<'ctx>> {
        let (place, temp) = self.object_place(object)?;
        let field = match self.tree.text(name.symbol) {
            "used" => 2,
            "capacity" => 1,
            _ => unreachable!("the checker allows only `used` and `capacity` on Arena"),
        };
        let slot = self
            .builder
            .build_struct_gep(self.arena_type(), place, field, "arena_field")?;
        let val = self.builder.build_load(self.size_type, slot, "val")?;
        self.release_temporary(temp)?;
        Ok(val)
    }

    pub(super) fn mem_called(
        &mut self,
        id: ExprId,
        call: MemCall,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let span = self.tree.expr_span(id);
        match call {
            MemCall::Alloc { elem, count } => {
                let n = self.checked_mem_count(
                    count,
                    "an allocation count must be a whole number from 0 up",
                )?;
                let (elem_size, elem_align) = self.types.type_layout(elem);
                let bytes = self.mem_total_bytes(n, elem_size, span)?;
                let align = self.size_type.const_int(elem_align, false);
                let ptr = self
                    .builder
                    .build_call(
                        self.runtime.mem_alloc,
                        &[bytes.into(), align.into()],
                        "alloc",
                    )?
                    .try_as_basic_value()
                    .expect_basic("`jolt_mem_alloc` returns a pointer");
                Ok(Some(ptr))
            }
            MemCall::Realloc { elem, ptr, count } => {
                let raw_ptr = self.value(ptr)?;
                let n = self.checked_mem_count(
                    count,
                    "a reallocation count must be a whole number from 0 up",
                )?;
                let (elem_size, elem_align) = self.types.type_layout(elem);
                let bytes = self.mem_total_bytes(n, elem_size, span)?;
                let align = self.size_type.const_int(elem_align, false);
                let resized = self
                    .builder
                    .build_call(
                        self.runtime.mem_realloc,
                        &[raw_ptr.into(), bytes.into(), align.into()],
                        "realloc",
                    )?
                    .try_as_basic_value()
                    .expect_basic("`jolt_mem_realloc` returns a pointer");
                Ok(Some(resized))
            }
            MemCall::Free { ptr } => {
                let raw = self.value(ptr)?;
                self.builder
                    .build_call(self.runtime.mem_free, &[raw.into()], "")?;
                Ok(None)
            }
            MemCall::ArenaFromBuffer { ptr, capacity } => {
                let base = self.value(ptr)?;
                let cap = self.checked_mem_count(
                    capacity,
                    "an arena capacity must be a whole number from 0 up",
                )?;
                let zero = self.size_type.const_zero();
                let owned = self.context.bool_type().const_zero();
                let mut arena = self.arena_type().get_undef();
                arena = self
                    .builder
                    .build_insert_value(arena, base, 0, "arena")?
                    .into_struct_value();
                arena = self
                    .builder
                    .build_insert_value(arena, cap, 1, "arena")?
                    .into_struct_value();
                arena = self
                    .builder
                    .build_insert_value(arena, zero, 2, "arena")?
                    .into_struct_value();
                arena = self
                    .builder
                    .build_insert_value(arena, owned, 3, "arena")?
                    .into_struct_value();
                Ok(Some(arena.into()))
            }
            MemCall::ArenaReset { arena } => {
                let (place, temp) = self.object_place(arena)?;
                let off_ptr =
                    self.builder
                        .build_struct_gep(self.arena_type(), place, 2, "offset_ptr")?;
                self.builder
                    .build_store(off_ptr, self.size_type.const_zero())?;
                self.release_temporary(temp)?;
                Ok(None)
            }
            MemCall::ArenaAlloc { arena, elem, count } => {
                let (place, temp) = self.object_place(arena)?;
                let n = self.checked_mem_count(
                    count,
                    "an allocation count must be a whole number from 0 up",
                )?;
                let (elem_size, elem_align) = self.types.type_layout(elem);
                let bytes = self.mem_total_bytes(n, elem_size, span)?;
                let arena_ty = self.arena_type();
                let base_ptr = self
                    .builder
                    .build_struct_gep(arena_ty, place, 0, "base_ptr")?;
                let cap_ptr = self
                    .builder
                    .build_struct_gep(arena_ty, place, 1, "cap_ptr")?;
                let off_ptr = self
                    .builder
                    .build_struct_gep(arena_ty, place, 2, "off_ptr")?;
                let pointer = self.context.ptr_type(AddressSpace::default());
                let base = self
                    .builder
                    .build_load(pointer, base_ptr, "base")?
                    .into_pointer_value();
                let cap = self
                    .builder
                    .build_load(self.size_type, cap_ptr, "cap")?
                    .into_int_value();
                let offset = self
                    .builder
                    .build_load(self.size_type, off_ptr, "offset")?
                    .into_int_value();

                let align = elem_align.max(1);
                let mask = self.size_type.const_int(align - 1, false);
                let inv_mask = self.size_type.const_int(!(align - 1), false);
                let pair_ty = self.context.struct_type(
                    &[self.size_type.into(), self.context.bool_type().into()],
                    false,
                );
                let add_fn_ty =
                    pair_ty.fn_type(&[self.size_type.into(), self.size_type.into()], false);
                let uadd = self
                    .module
                    .get_function("llvm.uadd.with.overflow.i64")
                    .unwrap_or_else(|| {
                        self.module
                            .add_function("llvm.uadd.with.overflow.i64", add_fn_ty, None)
                    });
                let align_add = self
                    .builder
                    .build_call(uadd, &[offset.into(), mask.into()], "align_add")?
                    .try_as_basic_value()
                    .expect_basic("uadd returns struct")
                    .into_struct_value();
                let bumped = self
                    .builder
                    .build_extract_value(align_add, 0, "bumped")?
                    .into_int_value();
                let ovf1 = self
                    .builder
                    .build_extract_value(align_add, 1, "ovf1")?
                    .into_int_value();
                let aligned = self.builder.build_and(bumped, inv_mask, "aligned")?;

                let end_add = self
                    .builder
                    .build_call(uadd, &[aligned.into(), bytes.into()], "end_add")?
                    .try_as_basic_value()
                    .expect_basic("uadd returns struct")
                    .into_struct_value();
                let end = self
                    .builder
                    .build_extract_value(end_add, 0, "end")?
                    .into_int_value();
                let ovf2 = self
                    .builder
                    .build_extract_value(end_add, 1, "ovf2")?
                    .into_int_value();
                let any_ovf = self.builder.build_or(ovf1, ovf2, "any_ovf")?;
                let no_ovf = self.builder.build_not(any_ovf, "no_ovf")?;
                let in_cap =
                    self.builder
                        .build_int_compare(IntPredicate::ULE, end, cap, "in_cap")?;
                let fits = self.builder.build_and(no_ovf, in_cap, "fits")?;

                let result_ty = self.types.of(id);
                let res_llvm = self.llvm_type(result_ty);
                let function = self.function();
                let ok_bb = self.context.append_basic_block(function, "arena.ok");
                let oom_bb = self.context.append_basic_block(function, "arena.oom");
                let done_bb = self.context.append_basic_block(function, "arena.done");
                self.builder.build_conditional_branch(fits, ok_bb, oom_bb)?;

                self.builder.position_at_end(ok_bb);
                self.builder.build_store(off_ptr, end)?;
                // SAFETY: `aligned <= end <= cap`, inside the backing buffer.
                let slot = unsafe {
                    self.builder
                        .build_gep(self.context.i8_type(), base, &[aligned], "slot")?
                };
                let some = self.some(slot.into(), result_ty)?;
                self.builder.build_unconditional_branch(done_bb)?;

                self.builder.position_at_end(oom_bb);
                let none = self.null(result_ty);
                self.builder.build_unconditional_branch(done_bb)?;

                self.builder.position_at_end(done_bb);
                let phi = self.builder.build_phi(res_llvm, "arena_ptr")?;
                phi.add_incoming(&[(&some, ok_bb), (&none, oom_bb)]);
                self.release_temporary(temp)?;
                Ok(Some(phi.as_basic_value()))
            }
        }
    }

    pub(super) fn asm_called(&mut self, call: &AsmCall) -> Built<Option<BasicValueEnum<'ctx>>> {
        let mut arg_vals: Vec<BasicMetadataValueEnum> = Vec::with_capacity(call.inputs.len());
        let mut arg_tys: Vec<BasicMetadataTypeEnum> = Vec::with_capacity(call.inputs.len());
        for &input in &call.inputs {
            let val = self.value(input)?;
            arg_tys.push(val.get_type().into());
            arg_vals.push(val.into());
        }
        let fn_ty = match call.output {
            Some(out_ty) => self.llvm_type(out_ty).fn_type(&arg_tys, false),
            None => self.context.void_type().fn_type(&arg_tys, false),
        };
        let asm_ptr = self.context.create_inline_asm(
            fn_ty,
            call.template.clone(),
            call.constraints.clone(),
            true,
            false,
            Some(InlineAsmDialect::ATT),
            false,
        );
        let result = self
            .builder
            .build_indirect_call(fn_ty, asm_ptr, &arg_vals, "")?;
        match call.output {
            Some(_) => Ok(Some(
                result
                    .try_as_basic_value()
                    .expect_basic("inline asm returns its output value"),
            )),
            None => Ok(None),
        }
    }
}
