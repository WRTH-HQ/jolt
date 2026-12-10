//! Arrays: a pointer to a block that the runtime keeps, with the elements
//! one after another in it. The runtime counts who holds the block; the
//! code here says how large an element is and what letting go of one
//! means.
// types #arrays-map-and-set

use inkwell::IntPredicate;
use inkwell::module::Linkage;
use inkwell::types::BasicType;
use inkwell::values::{BasicValueEnum, FunctionValue, IntValue, PointerValue};

use crate::source::Span;
use crate::syntax::{Argument, ExprId, Name, PatternId, StmtId};
use crate::types::{Array, Type};

use super::bug::Bug;
use super::generator::{Breakable, Built, Generator};
use super::object::Kept;

impl<'ctx> Generator<'ctx, '_> {
    /// The type of the elements of the array type `ty`.
    fn element(&self, ty: Type) -> (Array, Type) {
        let Type::Array(array) = ty else {
            unreachable!("the checker accepts only an array here");
        };
        (array, self.types.element(array))
    }

    fn element_size(&self, element: Type) -> IntValue<'ctx> {
        let size = self.llvm_type(element).size_of();
        size.expect("an element has a size")
    }

    /// The code the runtime runs on the elements of an array of the type
    /// `array`: with `retains`, each is held by one more place, and
    /// without, by one fewer. Null where an element holds nothing that is
    /// counted.
    fn for_each_element(&mut self, array: Array, retains: bool) -> Built<PointerValue<'ctx>> {
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let element = self.types.element(array);
        if !self.holds_counted(element) {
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
        let outside = self.builder.get_insert_block();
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
                    generator.release(held, element)
                }
            },
        )?;
        self.builder.build_return(None)?;
        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        Ok(code.as_global_value().as_pointer_value())
    }

    /// Runs `each` on the place of each of the `length` elements of the
    /// type `element` that start at `elements`.
    fn over_elements(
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

    fn array_call(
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

    /// Adds `value` as the last element of the array of the type `ty`
    /// that the variable at `place` holds.
    pub(super) fn push(
        &mut self,
        place: PointerValue<'ctx>,
        ty: Type,
        value: BasicValueEnum<'ctx>,
    ) -> Built<()> {
        let (array, element) = self.element(ty);
        let size = self.element_size(element);
        let dropped = self.for_each_element(array, false)?;
        let held = self.for_each_element(array, true)?;
        let grow = self.runtime.array_grow;
        let at = self.array_call(
            grow,
            &[place.into(), size.into(), dropped.into(), held.into()],
        )?;
        self.builder.build_store(at.into_pointer_value(), value)?;
        Ok(())
    }

    /// Writes `[a, b, c]`, the expression `id`.
    pub(super) fn array_written(
        &mut self,
        id: ExprId,
        elements: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.of(id);
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let place = self.room_of(pointer)?;
        self.builder.build_store(place, pointer.const_null())?;
        for element in elements {
            let value = self.value(element.value)?;
            self.push(place, ty, value)?;
        }
        self.builder.build_load(pointer, place, "array")
    }

    /// How many elements the array that `block` is has, as a `number`.
    fn length(&mut self, block: BasicValueEnum<'ctx>) -> Built<IntValue<'ctx>> {
        let length = self.array_call(self.runtime.array_length, &[block])?;
        Ok(length.into_int_value())
    }

    /// Writes `object.length` for an array.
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

    /// The number of an element that `index` gives, checked against the
    /// `length` of its array: the program stops on one the array does
    /// not have.
    fn checked_index(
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

    /// Where the element `object[index]` is kept, its type, and the array
    /// itself when it had no place of its own.
    pub(super) fn element_place(
        &mut self,
        id: ExprId,
        object: ExprId,
        index: ExprId,
    ) -> Built<Kept<'ctx>> {
        let (_, element) = self.element(self.types.of(object));
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let (place, temporary) = self.object_place(object)?;
        let block = self.builder.build_load(pointer, place, "array")?;
        let length = self.length(block)?;
        let index = self.checked_index(index, length, self.tree.expr_span(id))?;
        let elements = self.array_call(self.runtime.array_elements, &[block])?;
        let llvm = self.llvm_type(element);
        // SAFETY: the index was checked against the length of the array.
        let place = unsafe {
            self.builder
                .build_gep(llvm, elements.into_pointer_value(), &[index], "element")?
        };
        Ok((place, element, temporary))
    }

    /// Writes the call `object.name(args)` of a method of an array.
    pub(super) fn array_method(
        &mut self,
        id: ExprId,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let ty = self.types.of(object);
        let (_, element) = self.element(ty);
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let (place, temporary) = self.object_place(object)?;
        let result = match self.tree.text(name.symbol) {
            "push" => {
                for argument in args {
                    let value = self.value(argument.value)?;
                    self.push(place, ty, value)?;
                }
                let block = self.builder.build_load(pointer, place, "array")?;
                let length = self.length(block)?;
                let number = self.context.f64_type();
                let length = self
                    .builder
                    .build_unsigned_int_to_float(length, number, "length")?;
                length.into()
            }
            "pop" => {
                let block = self.builder.build_load(pointer, place, "array")?;
                let last = self.array_call(self.runtime.array_shrink, &[block])?;
                let last = last.into_pointer_value();
                let optional = self.types.of(id);
                let result = self.room(optional)?;
                self.builder.build_store(result, self.null(optional))?;
                let function = self.function();
                let some = self.context.append_basic_block(function, "some");
                let after = self.context.append_basic_block(function, "after");
                let is_none = self.builder.build_is_null(last, "is_none")?;
                self.builder
                    .build_conditional_branch(is_none, after, some)?;
                self.builder.position_at_end(some);
                let value = self
                    .builder
                    .build_load(self.llvm_type(element), last, "last")?;
                let value = self.some(value, optional)?;
                self.builder.build_store(result, value)?;
                self.builder.build_unconditional_branch(after)?;
                self.builder.position_at_end(after);
                self.builder
                    .build_load(self.llvm_type(optional), result, "popped")?
            }
            "clone" => {
                let held = self.builder.build_load(pointer, place, "array")?;
                self.retain(held, ty)?;
                self.copied(held, ty)?
            }
            "join" => {
                let between = match args {
                    [between] => self.value(between.value)?,
                    _ => self.string_constant(",")?,
                };
                let [between_start, between_length] = self.string_parts(between)?;
                let text = self.new_text()?;
                let size = self.size_type;
                // Nothing goes in front of the first element: the text
                // between two is added with no bytes there.
                let length_added = self.room_of(size)?;
                self.builder.build_store(length_added, size.const_zero())?;
                let block = self.builder.build_load(pointer, place, "array")?;
                let text_add = self.runtime.text_add;
                self.show_elements(block, ty, |generator, held, element| {
                    let added = generator.builder.build_load(size, length_added, "added")?;
                    let add_string = text_add.string;
                    let args = [text.into(), between_start, added.into()];
                    generator.builder.build_call(add_string, &args, "")?;
                    generator
                        .builder
                        .build_store(length_added, between_length.into_int_value())?;
                    generator.write(text_add, &[text.into()], held, element)
                })?;
                self.release(between, Type::String)?;
                self.finish(text)?
            }
            _ => unreachable!("the checker accepts only the methods that are built"),
        };
        self.release_temporary(temporary)?;
        Ok(Some(result))
    }

    /// Whether a value of the type has an array in it.
    pub(super) fn holds_array(&self, ty: Type) -> bool {
        match ty {
            Type::Array(_) => true,
            Type::Object(object) => {
                let mut fields = self.types.fields(object).iter();
                fields.any(|field| self.holds_array(field.ty))
            }
            _ => false,
        }
    }

    /// A copy of `value`, a `ty` that this code holds, that shares no
    /// array with it: each array in it is made again, element by
    /// element. `value` is let go of.
    // ownership #1
    pub(super) fn copied(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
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
            Type::Object(object) if self.holds_array(ty) => {
                let mut made = value.into_struct_value();
                for (index, field) in self.types.fields(object).to_vec().iter().enumerate() {
                    if !self.holds_array(field.ty) {
                        continue;
                    }
                    let inside = self
                        .builder
                        .build_extract_value(made, index as u32, "inside")?;
                    let own = self.copied(inside, field.ty)?;
                    let with_field =
                        self.builder
                            .build_insert_value(made, own, index as u32, "copied")?;
                    made = with_field.into_struct_value();
                }
                Ok(made.into())
            }
            _ => Ok(value),
        }
    }

    /// Writes `for (const name of iterable) body`.
    pub(super) fn for_of(
        &mut self,
        pattern: PatternId,
        iterable: ExprId,
        body: StmtId,
    ) -> Built<()> {
        // types #strings
        if self.types.used_as(iterable) == Type::String {
            return self.for_of_string(pattern, iterable, body);
        }
        let (_, element) = self.element(self.types.of(iterable));
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let size = self.size_type;
        let variable = self.names.binding(pattern);
        let variable = variable.expect("the checker accepts only a named loop variable");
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
        let elements = self.array_call(self.runtime.array_elements, &[block])?;
        let llvm = self.llvm_type(element);
        // SAFETY: the index is below the length of the array.
        let current = unsafe {
            self.builder
                .build_gep(llvm, elements.into_pointer_value(), &[index], "element")?
        };
        if self.ownership.borrows(variable) {
            self.variables.insert(variable, current);
        } else {
            let value = self.builder.build_load(llvm, current, "value")?;
            self.retain(value, element)?;
            let own = self.room(element)?;
            self.builder.build_store(own, value)?;
            self.variables.insert(variable, own);
            self.own(own, element);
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

    /// Adds the elements of `value`, an array of the type `ty`, to
    /// `shown`, with `each` to add one.
    pub(super) fn show_elements(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
        mut each: impl FnMut(&mut Self, BasicValueEnum<'ctx>, Type) -> Built<()>,
    ) -> Built<()> {
        let (_, element) = self.element(ty);
        let length = self.length(value)?;
        let elements = self.array_call(self.runtime.array_elements, &[value])?;
        self.over_elements(
            elements.into_pointer_value(),
            length,
            element,
            |generator, place| {
                let llvm = generator.llvm_type(element);
                let held = generator.builder.build_load(llvm, place, "held")?;
                each(generator, held, element)
            },
        )
    }
}
