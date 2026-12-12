//! Arrays: a pointer to a block that the runtime keeps, with the elements
//! one after another in it. The runtime counts who holds the block; the
//! code here says how large an element is and what letting go of one
//! means.
// types #arrays-map-and-set

use inkwell::IntPredicate;
use inkwell::module::Linkage;
use inkwell::types::{BasicType, StructType};
use inkwell::values::{
    BasicMetadataValueEnum, BasicValue, BasicValueEnum, FunctionValue, IntValue, PointerValue,
};

use jolt_sema::names::VariableId;
use jolt_sema::types::{Array, ArrayMake, Integer, Object, Type};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{Argument, ExprId, FunctionId, Pattern, PatternId, StmtId};

use super::bug::Bug;
use super::generator::{Breakable, Built, Generator};
use super::object::Kept;

/// Byte offset from an array block header to element 0; matches `ELEMENTS` in `runtime/src/array.rs`.
const ARRAY_ELEMENTS_OFFSET: u64 = 48;

impl<'ctx> Generator<'ctx, '_> {
    fn array_header_type(&self) -> StructType<'ctx> {
        let size = self.size_type.into();
        self.context.struct_type(&[size, size, size], false)
    }

    pub(super) fn array_elements_non_null(
        &self,
        block: BasicValueEnum<'ctx>,
    ) -> Built<PointerValue<'ctx>> {
        // SAFETY: caller verified `length > 0`, so `block` points to a live array header.
        unsafe {
            self.builder.build_in_bounds_gep(
                self.context.i8_type(),
                block.into_pointer_value(),
                &[self.size_type.const_int(ARRAY_ELEMENTS_OFFSET, false)],
                "elements",
            )
        }
    }

    pub(super) fn array_elements(&self, block: BasicValueEnum<'ctx>) -> Built<PointerValue<'ctx>> {
        let block_ptr = block.into_pointer_value();
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let is_null = self.builder.build_is_null(block_ptr, "empty")?;
        // SAFETY: non-inbounds GEP is only dereferenced when `!is_null`.
        let offset_ptr = unsafe {
            self.builder.build_gep(
                self.context.i8_type(),
                block_ptr,
                &[self.size_type.const_int(ARRAY_ELEMENTS_OFFSET, false)],
                "elements_ptr",
            )?
        };
        let chosen =
            self.builder
                .build_select(is_null, pointer.const_null(), offset_ptr, "elements")?;
        Ok(chosen.into_pointer_value())
    }

    pub(super) fn element(&self, ty: Type) -> (Array, Type) {
        let (Type::Array(array) | Type::View(array, _)) = ty else {
            unreachable!("the checker accepts only an array or a view here");
        };
        (array, self.types.element(array))
    }

    pub(super) fn element_size(&self, element: Type) -> IntValue<'ctx> {
        let size = self.llvm_type(element).size_of();
        size.expect("an element has a size")
    }

    /// The code the runtime runs on the elements of an array of the type
    /// `array`: with `retains`, each is held by one more place, and
    /// without, by one fewer. Null where an element holds nothing that is
    /// counted.
    pub(super) fn for_each_element(
        &mut self,
        array: Array,
        retains: bool,
    ) -> Built<PointerValue<'ctx>> {
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let element = self.types.element(array);
        let needed = if retains {
            self.holds_counted(element)
        } else {
            self.is_held(element)
        };
        if !needed {
            return Ok(pointer.const_null());
        }
        if let Some(code) = self.element_code.get(&(array, retains)) {
            return Ok(code.as_global_value().as_pointer_value());
        }
        let size = self.size_type;
        let ty = self
            .context
            .void_type()
            .fn_type(&[pointer.into(), size.into()], false);
        let name = if retains {
            "jolt.elements.held"
        } else {
            "jolt.elements.dropped"
        };
        let code = self.module.add_function(name, ty, Some(Linkage::Internal));
        self.element_code.insert((array, retains), code);
        let outside = self.enter_internal_function();
        let entry = self.context.append_basic_block(code, "entry");
        self.builder.position_at_end(entry);
        let elements = code.get_nth_param(0).expect("declared with this parameter");
        let length = code.get_nth_param(1).expect("declared with this parameter");
        self.over_elements(
            elements.into_pointer_value(),
            length.into_int_value(),
            element,
            |generator, place| {
                let llvm = generator.llvm_type(element);
                let held = generator.builder.build_load(llvm, place, "held")?;
                if retains {
                    generator.retain(held, element)
                } else {
                    generator.end(held, element)
                }
            },
        )?;
        self.builder.build_return(None)?;
        self.leave_internal_function(outside);
        Ok(code.as_global_value().as_pointer_value())
    }

    pub(super) fn run_of(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<(PointerValue<'ctx>, IntValue<'ctx>)> {
        if let Type::View(..) = ty {
            return self.view_parts(value);
        }
        let length = self.length(value)?;
        let first = self.array_elements(value)?;
        Ok((first, length))
    }

    // objects #equality
    pub(super) fn arrays_equal(
        &mut self,
        ty: Type,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let (array, _) = self.element(ty);
        let (left, left_length) = self.run_of(left, ty)?;
        let (right, right_length) = self.run_of(right, ty)?;
        let code = self.equal_code_of(array)?;
        let args = [
            left.into(),
            left_length.into(),
            right.into(),
            right_length.into(),
        ];
        let same = self.builder.build_call(code, &args, "same")?;
        let same = same
            .try_as_basic_value()
            .expect_basic("the code that compares elements says whether they are equal");
        Ok(same.into_int_value())
    }

    fn equal_code_of(&mut self, array: Array) -> Built<FunctionValue<'ctx>> {
        if let Some(&code) = self.equal_code.get(&array) {
            return Ok(code);
        }
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let size = self.size_type;
        let answer = self.context.bool_type();
        let params = [pointer.into(), size.into(), pointer.into(), size.into()];
        let ty = answer.fn_type(&params, false);
        let code = self
            .module
            .add_function("jolt.elements.equal", ty, Some(Linkage::Internal));
        self.equal_code.insert(array, code);
        let outside = self.enter_internal_function();
        let entry = self.context.append_basic_block(code, "entry");
        let compare = self.context.append_basic_block(code, "compare");
        let differ = self.context.append_basic_block(code, "differ");
        self.builder.position_at_end(entry);
        let param = |index| {
            code.get_nth_param(index)
                .expect("declared with this parameter")
        };
        let (left, right) = (param(0).into_pointer_value(), param(2).into_pointer_value());
        let (length, other) = (param(1).into_int_value(), param(3).into_int_value());
        let as_many = self
            .builder
            .build_int_compare(IntPredicate::EQ, length, other, "as_many")?;
        self.builder
            .build_conditional_branch(as_many, compare, differ)?;

        self.builder.position_at_end(differ);
        self.builder.build_return(Some(&answer.const_zero()))?;

        self.builder.position_at_end(compare);
        let element = self.types.element(array);
        let llvm = self.llvm_type(element);
        let at = self.room_of(size)?;
        self.builder.build_store(at, size.const_zero())?;
        self.over_elements(left, length, element, |generator, place| {
            let index = generator.builder.build_load(size, at, "index")?;
            let index = index.into_int_value();
            // SAFETY: both runs have `length` elements, and the index is
            // below it.
            let beside = unsafe {
                generator
                    .builder
                    .build_gep(llvm, right, &[index], "beside")?
            };
            let next = generator
                .builder
                .build_int_add(index, size.const_int(1, false), "next")?;
            generator.builder.build_store(at, next)?;
            let held = generator.builder.build_load(llvm, place, "held")?;
            let other = generator.builder.build_load(llvm, beside, "other")?;
            let same = generator.equal(element, held, other, true)?;
            let on = generator.context.append_basic_block(code, "on");
            generator
                .builder
                .build_conditional_branch(same, on, differ)?;
            generator.builder.position_at_end(on);
            Ok(())
        })?;
        self.builder.build_return(Some(&answer.const_all_ones()))?;
        self.leave_internal_function(outside);
        Ok(code)
    }

    pub(super) fn over_elements(
        &mut self,
        elements: PointerValue<'ctx>,
        length: IntValue<'ctx>,
        element: Type,
        mut each: impl FnMut(&mut Self, PointerValue<'ctx>) -> Built<()>,
    ) -> Built<()> {
        let function = self.function();
        let size = self.size_type;
        let at = self.room_of(size)?;
        self.builder.build_store(at, size.const_zero())?;
        let test = self.context.append_basic_block(function, "test");
        let body = self.context.append_basic_block(function, "element");
        let end = self.context.append_basic_block(function, "end");
        self.builder.build_unconditional_branch(test)?;
        self.builder.position_at_end(test);
        let index = self.builder.build_load(size, at, "index")?.into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, index, length, "more")?;
        self.builder.build_conditional_branch(more, body, end)?;
        self.builder.position_at_end(body);
        let llvm = self.llvm_type(element);
        // SAFETY: the index is below the number of elements the block
        // holds.
        let place = unsafe { self.builder.build_gep(llvm, elements, &[index], "place")? };
        each(self, place)?;
        let next = self
            .builder
            .build_int_add(index, size.const_int(1, false), "next")?;
        self.builder.build_store(at, next)?;
        self.builder.build_unconditional_branch(test)?;
        self.builder.position_at_end(end);
        Ok(())
    }

    pub(super) fn array_call(
        &mut self,
        function: FunctionValue<'ctx>,
        args: &[BasicValueEnum<'ctx>],
    ) -> Built<BasicValueEnum<'ctx>> {
        let args: Vec<_> = args.iter().map(|&arg| arg.into()).collect();
        let call = self.builder.build_call(function, &args, "")?;
        Ok(call
            .try_as_basic_value()
            .expect_basic("the runtime returns a value here"))
    }

    pub(super) fn push(
        &mut self,
        place: PointerValue<'ctx>,
        ty: Type,
        value: BasicValueEnum<'ctx>,
    ) -> Built<()> {
        let (array, element) = self.element(ty);
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let header_ty = self.array_header_type();
        let function = self.function();
        let block = self
            .builder
            .build_load(pointer, place, "array")?
            .into_pointer_value();
        let non_null = self.builder.build_is_not_null(block, "has_block")?;
        let non_null = self.expect_bool(non_null, true)?;
        let check = self.context.append_basic_block(function, "push.check");
        let fast = self.context.append_basic_block(function, "push.fast");
        let slow = self.context.append_basic_block(function, "push.slow");
        let done = self.context.append_basic_block(function, "push.done");
        self.builder
            .build_conditional_branch(non_null, check, slow)?;

        self.builder.position_at_end(check);
        let count_ptr = self
            .builder
            .build_struct_gep(header_ty, block, 0, "count_ptr")?;
        let count_val = self
            .builder
            .build_load(self.size_type, count_ptr, "count")?;
        if let Some(instr) = count_val.as_instruction_value() {
            self.tag_array_header(instr);
        }
        let count = count_val.into_int_value();
        let unique = self.builder.build_int_compare(
            IntPredicate::EQ,
            count,
            self.size_type.const_int(1, false),
            "unique",
        )?;
        let len_ptr = self
            .builder
            .build_struct_gep(header_ty, block, 1, "len_ptr")?;
        let len_val = self.builder.build_load(self.size_type, len_ptr, "len")?;
        if let Some(instr) = len_val.as_instruction_value() {
            self.tag_array_header(instr);
        }
        let len = len_val.into_int_value();
        let cap_ptr = self
            .builder
            .build_struct_gep(header_ty, block, 2, "cap_ptr")?;
        let cap_val = self.builder.build_load(self.size_type, cap_ptr, "cap")?;
        if let Some(instr) = cap_val.as_instruction_value() {
            self.tag_array_header(instr);
        }
        let cap = cap_val.into_int_value();
        let has_room = self
            .builder
            .build_int_compare(IntPredicate::ULT, len, cap, "has_room")?;
        let fast_ok = self.builder.build_and(unique, has_room, "fast_ok")?;
        let fast_ok = self.expect_bool(fast_ok, true)?;
        self.builder.build_conditional_branch(fast_ok, fast, slow)?;

        self.builder.position_at_end(fast);
        let next_len =
            self.builder
                .build_int_add(len, self.size_type.const_int(1, false), "next_len")?;
        let len_store = self.builder.build_store(len_ptr, next_len)?;
        self.tag_array_header(len_store);
        let elems = self.array_elements_non_null(block.into())?;
        let llvm_elem = self.llvm_type(element);
        // SAFETY: `len < cap`, so `elems + len` lies inside the allocated block.
        let fast_slot = unsafe {
            self.builder
                .build_in_bounds_gep(llvm_elem, elems, &[len], "slot")?
        };
        self.builder.build_unconditional_branch(done)?;

        self.builder.position_at_end(slow);
        let size = self.element_size(element);
        let dropped = self.for_each_element(array, false)?;
        let held = self.for_each_element(array, true)?;
        let grow = self.runtime.array_grow;
        let slow_slot = self
            .array_call(
                grow,
                &[place.into(), size.into(), dropped.into(), held.into()],
            )?
            .into_pointer_value();
        self.builder.build_unconditional_branch(done)?;

        self.builder.position_at_end(done);
        let at = self.builder.build_phi(pointer, "at")?;
        at.add_incoming(&[(&fast_slot, fast), (&slow_slot, slow)]);
        let store = self
            .builder
            .build_store(at.as_basic_value().into_pointer_value(), value)?;
        self.tag_data(store);
        Ok(())
    }

    pub(super) fn spread_into(
        &mut self,
        place: PointerValue<'ctx>,
        ty: Type,
        spread: ExprId,
    ) -> Built<()> {
        let (_, dst_elem) = self.element(ty);
        let src_ty = self.types.of(spread);
        if let Type::Object(tuple) = src_ty {
            let tuple_val = self.value(spread)?.into_struct_value();
            let fields = self.types.fields(tuple).to_vec();
            for (index, field) in fields.into_iter().enumerate() {
                let extracted =
                    self.builder
                        .build_extract_value(tuple_val, index as u32, "spread")?;
                let wide = self.widen(extracted, field.ty, dst_elem)?;
                self.push(place, ty, wide)?;
            }
            return Ok(());
        }
        let (_, src_elem) = self.element(src_ty);
        let src_llvm = self.llvm_type(src_elem);
        let value = self.value(spread)?;
        let (first, count) = self.run_of(value, src_ty)?;
        self.over_elements(first, count, src_elem, |generator, kept| {
            let held = generator.builder.build_load(src_llvm, kept, "held")?;
            generator.retain(held, src_elem)?;
            let wide = generator.widen(held, src_elem, dst_elem)?;
            generator.push(place, ty, wide)
        })?;
        if matches!(src_ty, Type::Array(_)) {
            self.release(value, src_ty)?;
        }
        Ok(())
    }

    pub(super) fn array_written(
        &mut self,
        id: ExprId,
        elements: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.of(id);
        if let Type::FixedArray(fixed) = ty {
            return self.fixed_array_literal(fixed, elements);
        }
        if let Type::Object(tuple) = ty {
            let fields = self.types.fields(tuple).to_vec();
            let mut made = self.object_type(tuple).get_undef();
            let so_far = self.held_so_far();
            for (index, (element, field)) in elements.iter().zip(&fields).enumerate() {
                let value = self.value(element.value)?;
                self.hold(value, field.ty);
                let with_field =
                    self.builder
                        .build_insert_value(made, value, index as u32, "tuple")?;
                made = with_field.into_struct_value();
            }
            self.used(so_far);
            return Ok(made.into());
        }
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let place = self.room_of(pointer)?;
        self.builder.build_store(place, pointer.const_null())?;
        let (_, holds) = self.element(ty);
        let llvm = self.llvm_type(holds);
        // The array is no variable's until all of it is written.
        let so_far = self.held_so_far();
        self.hold_kept(place, ty);
        for element in elements {
            if !element.spread {
                let value = self.value(element.value)?;
                self.push(place, ty, value)?;
                continue;
            }
            // types #strings
            if self.types.of(element.value) == Type::String {
                let string = self.value(element.value)?;
                let every_character = self.string_constant("")?;
                self.pieces_into(place, ty, string, every_character)?;
                self.release(string, Type::String)?;
                continue;
            }
            let (first, count) = self.elements_of(element.value)?;
            self.over_elements(first, count, holds, |generator, kept| {
                let held = generator.builder.build_load(llvm, kept, "held")?;
                generator.retain(held, holds)?;
                generator.push(place, ty, held)
            })?;
        }
        self.used(so_far);
        self.builder.build_load(pointer, place, "array")
    }

    pub(super) fn length(&mut self, block: BasicValueEnum<'ctx>) -> Built<IntValue<'ctx>> {
        let block_ptr = block.into_pointer_value();
        let function = self.function();
        let is_null = self.builder.build_is_null(block_ptr, "empty")?;
        let entry = self.builder.get_insert_block().expect("inside a function");
        let read = self.context.append_basic_block(function, "array.len");
        let done = self.context.append_basic_block(function, "array.len.done");
        self.builder.build_conditional_branch(is_null, done, read)?;

        self.builder.position_at_end(read);
        let header_ty = self.array_header_type();
        let len_ptr = self
            .builder
            .build_struct_gep(header_ty, block_ptr, 1, "len_ptr")?;
        let len_val = self.builder.build_load(self.size_type, len_ptr, "len")?;
        if let Some(instr) = len_val.as_instruction_value() {
            self.tag_array_header(instr);
        }
        let len = len_val.into_int_value();
        self.builder.build_unconditional_branch(done)?;

        self.builder.position_at_end(done);
        let phi = self.builder.build_phi(self.size_type, "length")?;
        let zero = self.size_type.const_zero();
        phi.add_incoming(&[(&zero, entry), (&len, read)]);
        Ok(phi.as_basic_value().into_int_value())
    }

    pub(super) fn array_length(&mut self, object: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let (place, temporary) = self.object_place(object)?;
        let block = self.builder.build_load(pointer, place, "array")?;
        let length = self.length(block)?;
        let number = self.context.f64_type();
        let length = self
            .builder
            .build_unsigned_int_to_float(length, number, "length")?;
        self.release_temporary(temporary)?;
        Ok(length.into())
    }

    pub(super) fn checked_index(
        &mut self,
        index: ExprId,
        length: IntValue<'ctx>,
        span: Span,
    ) -> Built<IntValue<'ctx>> {
        let size = self.size_type;
        let ty = self.types.used_as(index);
        let value = self.value(index)?;
        let what = "the array has no element with this number";
        match ty {
            Type::Integer(integer) => {
                let value = value.into_int_value();
                let wide = if integer.is_signed() {
                    self.builder
                        .build_int_s_extend_or_bit_cast(value, size, "index")?
                } else {
                    self.builder
                        .build_int_z_extend_or_bit_cast(value, size, "index")?
                };
                // A number below zero is far above any length when it is
                // read as one that has no sign.
                let fine =
                    self.builder
                        .build_int_compare(IntPredicate::ULT, wide, length, "in_array")?;
                self.guard(fine, Bug::IndexOutOfRange, span, what)?;
                Ok(wide)
            }
            _ => {
                let value = value.into_float_value();
                let number = self.context.f64_type();
                let limit = self
                    .builder
                    .build_unsigned_int_to_float(length, number, "limit")?;
                let not_below = self.builder.build_float_compare(
                    inkwell::FloatPredicate::OGE,
                    value,
                    number.const_zero(),
                    "not_below",
                )?;
                let below_length = self.builder.build_float_compare(
                    inkwell::FloatPredicate::OLT,
                    value,
                    limit,
                    "below_length",
                )?;
                let in_array = self
                    .builder
                    .build_and(not_below, below_length, "in_array")?;
                self.guard(in_array, Bug::IndexOutOfRange, span, what)?;
                let whole = self
                    .builder
                    .build_float_to_unsigned_int(value, size, "index")?;
                let back = self
                    .builder
                    .build_unsigned_int_to_float(whole, number, "back")?;
                let is_whole = self.builder.build_float_compare(
                    inkwell::FloatPredicate::OEQ,
                    value,
                    back,
                    "is_whole",
                )?;
                self.guard(is_whole, Bug::IndexOutOfRange, span, what)?;
                Ok(whole)
            }
        }
    }

    pub(super) fn element_place(
        &mut self,
        id: ExprId,
        object: ExprId,
        index: ExprId,
    ) -> Built<Kept<'ctx>> {
        if let Type::FixedArray(fixed) = self.types.of(object) {
            return self.fixed_array_place(id, object, index, fixed);
        }
        if let Type::Object(tuple) = self.types.of(object) {
            let jolt_syntax::syntax::Expr::Number(symbol) = self.tree.expr(index) else {
                unreachable!("the checker accepts only a literal index on a tuple");
            };
            let slot = jolt_syntax::literal::whole(self.tree.text(*symbol))
                .expect("the checker accepts only a whole-number index on a tuple")
                as u32;
            let field_ty = self.types.fields(tuple)[slot as usize].ty;
            let (place, temporary) = self.object_place(object)?;
            let struct_type = self.object_type(tuple);
            let field = self
                .builder
                .build_struct_gep(struct_type, place, slot, "slot")?;
            return Ok((field, field_ty, temporary));
        }
        let (_, element) = self.element(self.types.of(object));
        // types #a-part-of-an-array-is-a-view
        if let Type::View(..) = self.types.of(object) {
            let (first, count) = self.elements_of(object)?;
            let index = self.checked_index(index, count, self.tree.expr_span(id))?;
            let llvm = self.llvm_type(element);
            // SAFETY: the index was checked against the count of the view.
            let place = unsafe { self.builder.build_gep(llvm, first, &[index], "element")? };
            return Ok((place, element, None));
        }
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let (place, temporary) = self.object_place(object)?;
        let block = self.builder.build_load(pointer, place, "array")?;
        let length = self.length(block)?;
        let index = self.checked_index(index, length, self.tree.expr_span(id))?;
        let elements = self.array_elements_non_null(block)?;
        let llvm = self.llvm_type(element);
        // SAFETY: the index was checked against the length of the array.
        let place = unsafe {
            self.builder
                .build_in_bounds_gep(llvm, elements, &[index], "element")?
        };
        Ok((place, element, temporary))
    }

    pub(super) fn holds_array(&self, ty: Type) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.holds_array_seen(ty, &mut seen)
    }

    fn holds_array_seen(&self, ty: Type, seen: &mut std::collections::HashSet<Object>) -> bool {
        if self.is_boxed_optional(ty) {
            return true;
        }
        match ty {
            Type::Array(_) => true,
            Type::FixedArray(fixed) => self.holds_array_seen(self.types.fixed_element(fixed), seen),
            Type::Object(object) if self.types.is_interface(object) => true,
            Type::Object(object) => {
                if !seen.insert(object) {
                    return false;
                }
                let mut fields = self.types.fields(object).iter();
                fields.any(|field| self.holds_array_seen(field.ty, seen))
            }
            Type::Optional(optional) => self.holds_array_seen(self.types.inner(optional), seen),
            _ => false,
        }
    }

    // ownership #1
    pub(super) fn copied(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        if self.is_boxed_optional(ty) {
            let Type::Object(object) = self.inner(ty) else {
                unreachable!("boxed optional always holds a recursive object");
            };
            return self.clone_boxed_optional(value, object);
        }
        match ty {
            Type::Array(_) => {
                let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
                let copy = self.room_of(pointer)?;
                self.builder.build_store(copy, pointer.const_null())?;
                self.show_elements(value, ty, |generator, held, element| {
                    generator.retain(held, element)?;
                    let own = generator.copied(held, element)?;
                    generator.push(copy, ty, own)
                })?;
                self.release(value, ty)?;
                self.builder.build_load(pointer, copy, "copy")
            }
            Type::FixedArray(fixed) => self.copy_fixed_array(value, fixed),
            Type::Object(object) if self.types.is_interface(object) => {
                self.clone_interface_value(value)
            }
            Type::Object(object) if self.types.is_recursive(object) && self.holds_array(ty) => {
                let place = self.room(ty)?;
                self.builder.build_store(place, value)?;
                let call = self.builder.build_call(
                    self.recursive_clones[&object],
                    &[place.into()],
                    "copied",
                )?;
                Ok(call
                    .try_as_basic_value()
                    .expect_basic("recursive clone returns object"))
            }
            Type::Object(object) if self.holds_array(ty) => {
                self.copied_object_fields(object, value)
            }
            _ => Ok(value),
        }
    }

    pub(super) fn copied_object_fields(
        &mut self,
        object: Object,
        value: BasicValueEnum<'ctx>,
    ) -> Built<BasicValueEnum<'ctx>> {
        let mut made = value.into_struct_value();
        for (index, field) in self.types.fields(object).to_vec().iter().enumerate() {
            if !self.holds_array(field.ty) {
                continue;
            }
            let inside = self
                .builder
                .build_extract_value(made, index as u32, "inside")?;
            let own = self.copied(inside, field.ty)?;
            let with_field = self
                .builder
                .build_insert_value(made, own, index as u32, "copied")?;
            made = with_field.into_struct_value();
        }
        Ok(made.into())
    }

    pub(super) fn for_of(
        &mut self,
        pattern: PatternId,
        iterable: ExprId,
        body: StmtId,
    ) -> Built<()> {
        if self.types.used_as(iterable) == Type::String {
            return self.for_of_string(pattern, iterable, body);
        }
        if matches!(
            self.types.of(iterable),
            Type::View(..) | Type::FixedArray(_)
        ) {
            return self.for_of_view(pattern, iterable, body);
        }
        if let Type::Object(collection) = self.types.of(iterable) {
            return self.for_of_collection(pattern, (iterable, collection), body);
        }
        let (_, element) = self.element(self.types.of(iterable));
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let size = self.size_type;
        let (place, temporary) = self.object_place(iterable)?;
        // The loop holds an array that has no other place, and a `return`
        // in the body lets go of it as the end of the loop does.
        self.enter();
        if let Some((place, ty)) = temporary {
            self.own(place, ty);
        }
        let at = self.room_of(size)?;
        self.builder.build_store(at, size.const_zero())?;
        let function = self.function();
        let test = self.context.append_basic_block(function, "test");
        let round = self.context.append_basic_block(function, "round");
        let step = self.context.append_basic_block(function, "step");
        let end = self.context.append_basic_block(function, "end");
        self.builder.build_unconditional_branch(test)?;

        // The array is read again each round: the body may have added to
        // an array of values, which the loop then goes on through.
        self.builder.position_at_end(test);
        let block = self.builder.build_load(pointer, place, "array")?;
        let length = self.length(block)?;
        let index = self.builder.build_load(size, at, "index")?.into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, index, length, "more")?;
        self.builder.build_conditional_branch(more, round, end)?;

        self.builder.position_at_end(round);
        self.breakables.push(Breakable {
            next: Some(step),
            end,
            depth: self.scopes.len(),
        });
        self.enter();
        let elements = self.array_elements_non_null(block)?;
        let llvm = self.llvm_type(element);
        // SAFETY: the index is below the length of the array.
        let current = unsafe {
            self.builder
                .build_in_bounds_gep(llvm, elements, &[index], "element")?
        };
        self.bind_pattern_from_place(pattern, current, element)?;
        self.stmt(body)?;
        self.leave()?;
        self.breakables.pop();
        if !self.ended() {
            self.builder.build_unconditional_branch(step)?;
        }

        self.builder.position_at_end(step);
        let index = self.builder.build_load(size, at, "index")?.into_int_value();
        let next = self
            .builder
            .build_int_add(index, size.const_int(1, false), "next")?;
        self.builder.build_store(at, next)?;
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(end);
        self.leave()
    }

    fn element_named(
        &mut self,
        variable: VariableId,
        current: PointerValue<'ctx>,
        element: Type,
    ) -> Built<()> {
        if self.ownership.borrows(variable) {
            self.variables.insert(variable, current);
            return Ok(());
        }
        let llvm = self.llvm_type(element);
        let value = self.builder.build_load(llvm, current, "value")?;
        self.retain(value, element)?;
        let own = self.room(element)?;
        self.builder.build_store(own, value)?;
        self.variables.insert(variable, own);
        self.own(own, element);
        Ok(())
    }

    fn for_of_collection(
        &mut self,
        pattern: PatternId,
        (iterable, collection): (ExprId, Object),
        body: StmtId,
    ) -> Built<()> {
        let names = match self.tree.pattern(pattern) {
            Pattern::Array { elements, .. } => {
                let named = elements.iter().flatten();
                named.map(|element| element.pattern).collect()
            }
            _ => vec![pattern],
        };
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let size = self.size_type;
        let (place, temporary) = self.object_place(iterable)?;
        self.enter();
        if let Some((place, ty)) = temporary {
            self.own(place, ty);
        }
        let layout = self.object_type(collection);
        let fields = self.types.fields(collection).to_vec();
        let at = self.room_of(size)?;
        self.builder.build_store(at, size.const_zero())?;
        let function = self.function();
        let test = self.context.append_basic_block(function, "test");
        let round = self.context.append_basic_block(function, "round");
        let step = self.context.append_basic_block(function, "step");
        let end = self.context.append_basic_block(function, "end");
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(test);
        let first = self.builder.build_struct_gep(layout, place, 0, "kept_in")?;
        let block = self.builder.build_load(pointer, first, "array")?;
        let length = self.length(block)?;
        let index = self.builder.build_load(size, at, "index")?.into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, index, length, "more")?;
        self.builder.build_conditional_branch(more, round, end)?;

        self.builder.position_at_end(round);
        self.breakables.push(Breakable {
            next: Some(step),
            end,
            depth: self.scopes.len(),
        });
        self.enter();
        for (number, name) in names.into_iter().enumerate() {
            let variable = self.names.binding(name);
            let variable = variable.expect("the checker accepts only named loop variables");
            let (_, element) = self.element(fields[number].ty);
            let kept_in = self
                .builder
                .build_struct_gep(layout, place, number as u32, "kept_in")?;
            let block = self.builder.build_load(pointer, kept_in, "array")?;
            let elements = self.array_elements_non_null(block)?;
            let llvm = self.llvm_type(element);
            // SAFETY: the arrays of a collection have one element for
            // each entry, and the index is below the number of entries.
            let current = unsafe {
                self.builder
                    .build_in_bounds_gep(llvm, elements, &[index], "element")?
            };
            self.element_named(variable, current, element)?;
        }
        self.stmt(body)?;
        self.leave()?;
        self.breakables.pop();
        if !self.ended() {
            self.builder.build_unconditional_branch(step)?;
        }

        self.builder.position_at_end(step);
        let index = self.builder.build_load(size, at, "index")?.into_int_value();
        let next = self
            .builder
            .build_int_add(index, size.const_int(1, false), "next")?;
        self.builder.build_store(at, next)?;
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(end);
        self.leave()
    }

    pub(super) fn show_elements(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
        mut each: impl FnMut(&mut Self, BasicValueEnum<'ctx>, Type) -> Built<()>,
    ) -> Built<()> {
        let (_, element) = self.element(ty);
        let length = self.length(value)?;
        let elements = self.array_elements(value)?;
        self.over_elements(elements, length, element, |generator, place| {
            let llvm = generator.llvm_type(element);
            let held = generator.builder.build_load(llvm, place, "held")?;
            each(generator, held, element)
        })
    }

    fn checked_array_count(&mut self, count: ExprId, what: &str) -> Built<IntValue<'ctx>> {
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

    fn array_alloc_with_capacity(
        &mut self,
        array: Array,
        count: IntValue<'ctx>,
    ) -> Built<BasicValueEnum<'ctx>> {
        let elem_ty = self.types.element(array);
        let elem_size = self.element_size(elem_ty);
        let drop = self.for_each_element(array, false)?;
        let call = self.builder.build_call(
            self.runtime.array_with_capacity,
            &[count.into(), elem_size.into(), drop.into()],
            "array",
        )?;
        Ok(call
            .try_as_basic_value()
            .expect_basic("`jolt_array_with_capacity` returns a pointer"))
    }

    fn array_index_arg(&self, index: IntValue<'ctx>, ty: Type) -> Built<BasicValueEnum<'ctx>> {
        match ty {
            Type::Integer(integer) => {
                let target = self.integer_type(integer);
                let converted = if target.get_bit_width() <= self.size_type.get_bit_width() {
                    self.builder
                        .build_int_truncate_or_bit_cast(index, target, "index")?
                } else {
                    self.builder
                        .build_int_z_extend_or_bit_cast(index, target, "index")?
                };
                Ok(converted.into())
            }
            _ => Ok(self
                .builder
                .build_unsigned_int_to_float(index, self.context.f64_type(), "index")?
                .into()),
        }
    }

    pub(super) fn array_made(
        &mut self,
        id: ExprId,
        make: ArrayMake,
    ) -> Built<BasicValueEnum<'ctx>> {
        let array_ty = self.types.of(id);
        let (array, elem_ty) = self.element(array_ty);
        match make {
            ArrayMake::Fill { count, value } => self.array_filled(array, elem_ty, count, value),
            ArrayMake::FromLength { count, function } => {
                self.array_from_length(array_ty, array, elem_ty, count, function)
            }
            ArrayMake::FromIterable { source, function } => {
                self.array_from_iterable(array_ty, array, elem_ty, source, function)
            }
        }
    }

    fn array_filled(
        &mut self,
        array: Array,
        elem_ty: Type,
        count_expr: ExprId,
        value_expr: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let count = self.checked_array_count(
            count_expr,
            "an array length must be a whole number from 0 up",
        )?;
        let raw_val = self.value(value_expr)?;
        let initial = self.widen(raw_val, self.types.used_as(value_expr), elem_ty)?;
        let block = self.array_alloc_with_capacity(array, count)?;
        let function = self.function();
        let fill_block = self.context.append_basic_block(function, "array.fill");
        let done = self.context.append_basic_block(function, "array.fill.done");
        let zero = self.size_type.const_zero();
        let is_empty = self
            .builder
            .build_int_compare(IntPredicate::EQ, count, zero, "empty")?;
        self.builder
            .build_conditional_branch(is_empty, done, fill_block)?;

        self.builder.position_at_end(fill_block);
        let elems = self.array_elements_non_null(block)?;
        let elem_llvm = self.llvm_type(elem_ty);
        if matches!(
            elem_ty,
            Type::Integer(Integer::U8 | Integer::I8) | Type::Boolean
        ) {
            let byte = self.builder.build_int_z_extend_or_bit_cast(
                initial.into_int_value(),
                self.context.i8_type(),
                "fill_byte",
            )?;
            let _ = self.builder.build_memset(elems, 1, byte, count)?;
        } else if !self.is_held(elem_ty) && is_const_zero(initial) {
            let elem_size = self.element_size(elem_ty);
            let total_bytes = self
                .builder
                .build_int_mul(count, elem_size, "total_bytes")?;
            let align = self.target.get_abi_alignment(&elem_llvm);
            let _ = self.builder.build_memset(
                elems,
                align,
                self.context.i8_type().const_zero(),
                total_bytes,
            )?;
        } else {
            let head = self.context.append_basic_block(function, "array.fill.head");
            let body = self.context.append_basic_block(function, "array.fill.body");
            let finish = self
                .context
                .append_basic_block(function, "array.fill.finish");
            let counter = self.room_of(self.size_type)?;
            self.builder.build_store(counter, zero)?;
            self.builder.build_unconditional_branch(head)?;

            self.builder.position_at_end(head);
            let idx = self
                .builder
                .build_load(self.size_type, counter, "idx")?
                .into_int_value();
            let more = self
                .builder
                .build_int_compare(IntPredicate::ULT, idx, count, "more")?;
            self.builder.build_conditional_branch(more, body, finish)?;

            self.builder.position_at_end(body);
            let stored = if self.is_held(elem_ty) {
                self.retain(initial, elem_ty)?;
                self.copied(initial, elem_ty)?
            } else {
                initial
            };
            // SAFETY: `idx < count`, which is the allocated capacity of `elems`.
            let slot = unsafe {
                self.builder
                    .build_in_bounds_gep(elem_llvm, elems, &[idx], "slot")?
            };
            let store = self.builder.build_store(slot, stored)?;
            self.tag_data(store);
            let next =
                self.builder
                    .build_int_add(idx, self.size_type.const_int(1, false), "next")?;
            self.builder.build_store(counter, next)?;
            self.builder.build_unconditional_branch(head)?;

            self.builder.position_at_end(finish);
        }
        let header_ty = self.array_header_type();
        let len_ptr =
            self.builder
                .build_struct_gep(header_ty, block.into_pointer_value(), 1, "len_ptr")?;
        let store_len = self.builder.build_store(len_ptr, count)?;
        self.tag_array_header(store_len);
        self.builder.build_unconditional_branch(done)?;

        self.builder.position_at_end(done);
        self.release(initial, elem_ty)?;
        Ok(block)
    }

    fn array_from_length(
        &mut self,
        array_ty: Type,
        array: Array,
        elem_ty: Type,
        count_expr: ExprId,
        callback: FunctionId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let count = self.checked_array_count(
            count_expr,
            "an array length must be a whole number from 0 up",
        )?;
        let block = self.array_alloc_with_capacity(array, count)?;
        let so_far = self.held_so_far();
        self.hold(block, array_ty);
        let function = self.function();
        let setup = self
            .context
            .append_basic_block(function, "array.from.setup");
        let head = self.context.append_basic_block(function, "array.from.head");
        let body = self.context.append_basic_block(function, "array.from.body");
        let done = self.context.append_basic_block(function, "array.from.done");
        let zero = self.size_type.const_zero();
        let is_empty = self
            .builder
            .build_int_compare(IntPredicate::EQ, count, zero, "empty")?;
        self.builder
            .build_conditional_branch(is_empty, done, setup)?;

        self.builder.position_at_end(setup);
        let elems = self.array_elements_non_null(block)?;
        let len_ptr = self.builder.build_struct_gep(
            self.array_header_type(),
            block.into_pointer_value(),
            1,
            "len_ptr",
        )?;
        let counter = self.room_of(self.size_type)?;
        self.builder.build_store(counter, zero)?;
        self.builder.build_unconditional_branch(head)?;

        self.builder.position_at_end(head);
        let idx = self
            .builder
            .build_load(self.size_type, counter, "idx")?
            .into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, idx, count, "more")?;
        self.builder.build_conditional_branch(more, body, done)?;

        self.builder.position_at_end(body);
        let param_types: Vec<Type> = self.types.params(callback).to_vec();
        let mut call_args: Vec<BasicMetadataValueEnum> = Vec::new();
        if let Some(&first_ty) = param_types.first() {
            call_args.push(self.null(first_ty).into());
        }
        if let Some(&second_ty) = param_types.get(1) {
            call_args.push(self.array_index_arg(idx, second_ty)?.into());
        }
        for &variable in self.names.captures(callback) {
            call_args.push(self.variables[&variable].into());
        }
        let call = self
            .builder
            .build_call(self.functions[&callback], &call_args, "elem")?;
        let given = call
            .try_as_basic_value()
            .expect_basic("`Array.from` callback returns an element");
        let elem = self.widen(given, self.types.result(callback), elem_ty)?;
        let elem_llvm = self.llvm_type(elem_ty);
        // SAFETY: `idx < count`, which is the allocated capacity of `elems`.
        let slot = unsafe {
            self.builder
                .build_in_bounds_gep(elem_llvm, elems, &[idx], "slot")?
        };
        let store = self.builder.build_store(slot, elem)?;
        self.tag_data(store);
        let next = self
            .builder
            .build_int_add(idx, self.size_type.const_int(1, false), "next")?;
        let store_len = self.builder.build_store(len_ptr, next)?;
        self.tag_array_header(store_len);
        self.builder.build_store(counter, next)?;
        self.builder.build_unconditional_branch(head)?;

        self.builder.position_at_end(done);
        self.used(so_far);
        Ok(block)
    }

    fn array_from_iterable(
        &mut self,
        array_ty: Type,
        array: Array,
        elem_ty: Type,
        source: ExprId,
        callback: FunctionId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let src_ty = self.types.used_as(source);
        let so_far = self.held_so_far();
        let mut release_temp = None;
        let mut release_val = None;
        let (src_elems, count, src_elem_ty): (PointerValue<'ctx>, IntValue<'ctx>, Type) =
            match src_ty {
                Type::FixedArray(fixed) => {
                    let (place, temp) = self.object_place(source)?;
                    let len = self
                        .size_type
                        .const_int(self.types.fixed_length(fixed) as u64, false);
                    let elem = self.types.fixed_element(fixed);
                    release_temp = temp;
                    (place, len, elem)
                }
                _ => {
                    let (_, elem) = self.element(src_ty);
                    let val = self.value(source)?;
                    self.hold(val, src_ty);
                    let (elems, len) = self.run_of(val, src_ty)?;
                    release_val = Some((val, src_ty));
                    (elems, len, elem)
                }
            };
        let block = self.array_alloc_with_capacity(array, count)?;
        self.hold(block, array_ty);
        let function = self.function();
        let setup = self
            .context
            .append_basic_block(function, "array.from.setup");
        let head = self.context.append_basic_block(function, "array.from.head");
        let body = self.context.append_basic_block(function, "array.from.body");
        let done = self.context.append_basic_block(function, "array.from.done");
        let zero = self.size_type.const_zero();
        let is_empty = self
            .builder
            .build_int_compare(IntPredicate::EQ, count, zero, "empty")?;
        self.builder
            .build_conditional_branch(is_empty, done, setup)?;

        self.builder.position_at_end(setup);
        let dst_elems = self.array_elements_non_null(block)?;
        let len_ptr = self.builder.build_struct_gep(
            self.array_header_type(),
            block.into_pointer_value(),
            1,
            "len_ptr",
        )?;
        let counter = self.room_of(self.size_type)?;
        self.builder.build_store(counter, zero)?;
        self.builder.build_unconditional_branch(head)?;

        self.builder.position_at_end(head);
        let idx = self
            .builder
            .build_load(self.size_type, counter, "idx")?
            .into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, idx, count, "more")?;
        self.builder.build_conditional_branch(more, body, done)?;

        self.builder.position_at_end(body);
        let param_types: Vec<Type> = self.types.params(callback).to_vec();
        let mut call_args: Vec<BasicMetadataValueEnum> = Vec::new();
        let mut temp_lent: Option<(BasicValueEnum<'ctx>, Type)> = None;
        if let Some(&first_ty) = param_types.first() {
            let src_elem_llvm = self.llvm_type(src_elem_ty);
            // SAFETY: `idx < count`, which is the length of `src_elems`.
            let src_slot = unsafe {
                self.builder
                    .build_in_bounds_gep(src_elem_llvm, src_elems, &[idx], "src_slot")?
            };
            if self.is_lent(first_ty) {
                if src_elem_ty == first_ty {
                    call_args.push(src_slot.into());
                } else {
                    let loaded = self.builder.build_load(src_elem_llvm, src_slot, "item")?;
                    self.retain(loaded, src_elem_ty)?;
                    let widened = self.widen(loaded, src_elem_ty, first_ty)?;
                    let room = self.room(first_ty)?;
                    self.builder.build_store(room, widened)?;
                    call_args.push(room.into());
                    temp_lent = Some((widened, first_ty));
                }
            } else {
                let loaded = self.builder.build_load(src_elem_llvm, src_slot, "item")?;
                self.retain(loaded, src_elem_ty)?;
                let widened = self.widen(loaded, src_elem_ty, first_ty)?;
                call_args.push(widened.into());
            }
        }
        if let Some(&second_ty) = param_types.get(1) {
            call_args.push(self.array_index_arg(idx, second_ty)?.into());
        }
        for &variable in self.names.captures(callback) {
            call_args.push(self.variables[&variable].into());
        }
        let call = self
            .builder
            .build_call(self.functions[&callback], &call_args, "elem")?;
        if let Some((widened, ty)) = temp_lent {
            self.release(widened, ty)?;
        }
        let given = call
            .try_as_basic_value()
            .expect_basic("`Array.from` callback returns an element");
        let elem = self.widen(given, self.types.result(callback), elem_ty)?;
        let elem_llvm = self.llvm_type(elem_ty);
        // SAFETY: `idx < count`, which is the allocated capacity of `dst_elems`.
        let slot = unsafe {
            self.builder
                .build_in_bounds_gep(elem_llvm, dst_elems, &[idx], "slot")?
        };
        let store = self.builder.build_store(slot, elem)?;
        self.tag_data(store);
        let next = self
            .builder
            .build_int_add(idx, self.size_type.const_int(1, false), "next")?;
        let store_len = self.builder.build_store(len_ptr, next)?;
        self.tag_array_header(store_len);
        self.builder.build_store(counter, next)?;
        self.builder.build_unconditional_branch(head)?;

        self.builder.position_at_end(done);
        self.used(so_far);
        self.release_temporary(release_temp)?;
        if let Some((val, ty)) = release_val {
            self.release(val, ty)?;
        }
        Ok(block)
    }
}

fn is_const_zero(value: BasicValueEnum<'_>) -> bool {
    match value {
        BasicValueEnum::IntValue(v) => v.is_const() && v.get_zero_extended_constant() == Some(0),
        BasicValueEnum::FloatValue(v) => {
            v.is_const()
                && v.get_constant()
                    .is_some_and(|(num, _)| num == 0.0 && num.is_sign_positive())
        }
        _ => false,
    }
}
