//! LLVM code for the methods of arrays.
// types #arrays-map-and-set

use inkwell::values::{BasicValueEnum, IntValue, PointerValue};
use inkwell::{AddressSpace, FloatPredicate, IntPredicate};

use crate::syntax::{Argument, ExprId, Name};
use crate::types::Type;

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    /// Writes the call `id` of `object.name(args)`, a method of an array.
    pub(super) fn array_method(
        &mut self,
        id: ExprId,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let ty = self.types.of(object);
        let pointer = self.context.ptr_type(AddressSpace::default());
        let (place, temporary) = self.object_place(object)?;
        let text = self.tree.text(name.symbol);
        let result = match text {
            "push" | "unshift" => Some(self.elements_added(place, ty, text == "push", args)?),
            "pop" | "shift" => Some(self.element_taken(id, place, ty, text == "pop")?),
            "reverse" | "sort" => {
                let change = if text == "sort" {
                    self.runtime.array_sort_strings
                } else {
                    self.runtime.array_reverse
                };
                let block = self.builder.build_load(pointer, place, "array")?;
                self.builder.build_call(change, &[block.into()], "")?;
                None
            }
            "reorder" => {
                let order = self.value(args[0].value)?;
                let block = self.builder.build_load(pointer, place, "array")?;
                let reorder = self.runtime.array_reorder;
                self.builder
                    .build_call(reorder, &[block.into(), order.into()], "")?;
                self.release(order, self.types.used_as(args[0].value))?;
                None
            }
            "clone" => {
                let held = self.builder.build_load(pointer, place, "array")?;
                self.retain(held, ty)?;
                Some(self.copied(held, ty)?)
            }
            "join" => Some(self.elements_joined(place, ty, args)?),
            "includes" | "indexOf" | "lastIndexOf" => {
                Some(self.element_searched(id, place, ty, text, args)?)
            }
            "at" => {
                let block = self.builder.build_load(pointer, place, "array")?;
                let index = self.value(args[0].value)?;
                let at = self.array_call(self.runtime.array_at, &[block, index])?;
                Some(self.element_or_null(at.into_pointer_value(), self.types.of(id), true)?)
            }
            "slice" => Some(self.elements_sliced(place, ty, args)?),
            "concat" => {
                let made = self.room_of(pointer)?;
                self.builder.build_store(made, pointer.const_null())?;
                let block = self.builder.build_load(pointer, place, "array")?;
                self.elements_copied(made, block, ty)?;
                for argument in args {
                    let more = self.value(argument.value)?;
                    self.elements_copied(made, more, ty)?;
                    self.release(more, ty)?;
                }
                Some(self.builder.build_load(pointer, made, "joined")?)
            }
            _ => unreachable!("the checker accepts only the methods that are built"),
        };
        self.release_temporary(temporary)?;
        Ok(result)
    }

    /// Adds what `args` give to the array of the type `ty` that the
    /// variable at `place` holds, at its end or at its start, and gives
    /// the new length.
    fn elements_added(
        &mut self,
        place: PointerValue<'ctx>,
        ty: Type,
        at_end: bool,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let (array, element) = self.element(ty);
        let mut values = Vec::new();
        for argument in args {
            values.push(self.value(argument.value)?);
        }
        if at_end {
            for value in values {
                self.push(place, ty, value)?;
            }
        } else {
            let size = self.element_size(element);
            let dropped = self.for_each_element(array, false)?;
            let held = self.for_each_element(array, true)?;
            let grow_front = self.runtime.array_grow_front;
            // The last one goes in first, so the first ends up in front.
            for value in values.into_iter().rev() {
                let args = [place.into(), size.into(), dropped.into(), held.into()];
                let at = self.array_call(grow_front, &args)?;
                self.builder.build_store(at.into_pointer_value(), value)?;
            }
        }
        let pointer = self.context.ptr_type(AddressSpace::default());
        let block = self.builder.build_load(pointer, place, "array")?;
        let length = self.length(block)?;
        let number = self.context.f64_type();
        let length = self
            .builder
            .build_unsigned_int_to_float(length, number, "length")?;
        Ok(length.into())
    }

    /// Takes the last or the first element off the array of the type
    /// `ty` that the variable at `place` holds, for the call `id`, which
    /// gives it, or `null` for an array with none.
    fn element_taken(
        &mut self,
        id: ExprId,
        place: PointerValue<'ctx>,
        ty: Type,
        is_last: bool,
    ) -> Built<BasicValueEnum<'ctx>> {
        let (_, element) = self.element(ty);
        let pointer = self.context.ptr_type(AddressSpace::default());
        let block = self.builder.build_load(pointer, place, "array")?;
        let optional = self.types.of(id);
        if is_last {
            let last = self.array_call(self.runtime.array_shrink, &[block])?;
            return self.element_or_null(last.into_pointer_value(), optional, false);
        }
        let first = self.room(element)?;
        let taken = self.array_call(self.runtime.array_shift, &[block, first.into()])?;
        let zero = self.context.i8_type().const_zero();
        let is_taken = self.builder.build_int_compare(
            IntPredicate::NE,
            taken.into_int_value(),
            zero,
            "is_taken",
        )?;
        // With nothing taken, no place is read.
        let from = self
            .builder
            .build_select(is_taken, first, pointer.const_null(), "from")?;
        self.element_or_null(from.into_pointer_value(), optional, false)
    }

    /// The element kept at `at` as a value of the type `optional`, or
    /// `null` when `at` is null. With `shares`, the element stays where
    /// it is and the value holds it once more.
    fn element_or_null(
        &mut self,
        at: PointerValue<'ctx>,
        optional: Type,
        shares: bool,
    ) -> Built<BasicValueEnum<'ctx>> {
        let Type::Optional(inner) = optional else {
            unreachable!("the checker gives these methods a type that may be `null`");
        };
        let element = self.types.inner(inner);
        let result = self.room(optional)?;
        self.builder.build_store(result, self.null(optional))?;
        let function = self.function();
        let some = self.context.append_basic_block(function, "some");
        let after = self.context.append_basic_block(function, "after");
        let is_none = self.builder.build_is_null(at, "is_none")?;
        self.builder
            .build_conditional_branch(is_none, after, some)?;
        self.builder.position_at_end(some);
        let value = self
            .builder
            .build_load(self.llvm_type(element), at, "element")?;
        if shares {
            self.retain(value, element)?;
        }
        let value = self.some(value, optional)?;
        self.builder.build_store(result, value)?;
        self.builder.build_unconditional_branch(after)?;
        self.builder.position_at_end(after);
        self.builder
            .build_load(self.llvm_type(optional), result, "found")
    }

    /// Writes `join`: the elements of the array that the variable at
    /// `place` holds as one string, with what `args` give, or a comma,
    /// between them.
    fn elements_joined(
        &mut self,
        place: PointerValue<'ctx>,
        ty: Type,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let between = match args {
            [between] => self.value(between.value)?,
            _ => self.string_constant(",")?,
        };
        let [between_start, between_length] = self.string_parts(between)?;
        let text = self.new_text()?;
        let size = self.size_type;
        // Nothing goes in front of the first element: the text between
        // two is added with no bytes there.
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
        self.finish(text)
    }

    /// Writes `includes`, `indexOf` or `lastIndexOf`, the method named
    /// `method` of the call `id`, on the array that the variable at
    /// `place` holds.
    fn element_searched(
        &mut self,
        id: ExprId,
        place: PointerValue<'ctx>,
        ty: Type,
        method: &str,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let (_, element) = self.element(ty);
        let pointer = self.context.ptr_type(AddressSpace::default());
        let wanted = self.value(args[0].value)?;
        let block = self.builder.build_load(pointer, place, "array")?;
        let search = Search {
            element,
            wanted,
            from_end: method == "lastIndexOf",
            // `includes` finds `NaN`, which `===` does not.
            finds_nan: method == "includes",
        };
        let found = self.position_of(block, &search)?;
        self.release(wanted, element)?;
        let none = self.size_type.const_all_ones();
        let is_found = self
            .builder
            .build_int_compare(IntPredicate::NE, found, none, "is_found")?;
        if method == "includes" {
            return Ok(is_found.into());
        }
        let optional = self.types.of(id);
        let some = self.some(found.into(), optional)?;
        self.builder
            .build_select(is_found, some, self.null(optional), "found")
    }

    /// The number of the first element of the array `block` that equals
    /// what `search` looks for, or of the last one when it looks from the
    /// end. The highest number there is when no element does.
    fn position_of(
        &mut self,
        block: BasicValueEnum<'ctx>,
        search: &Search<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let Search {
            element,
            wanted,
            from_end,
            finds_nan,
        } = *search;
        let size = self.size_type;
        let one = size.const_int(1, false);
        let length = self.length(block)?;
        let elements = self.array_call(self.runtime.array_elements, &[block])?;
        let elements = elements.into_pointer_value();
        // Looking from the start, `at` is the element to look at next.
        // Looking from the end, it is the one after it.
        let at = self.room_of(size)?;
        let start = if from_end { length } else { size.const_zero() };
        self.builder.build_store(at, start)?;
        let found = self.room_of(size)?;
        self.builder.build_store(found, size.const_all_ones())?;
        let function = self.function();
        let test = self.context.append_basic_block(function, "test");
        let look = self.context.append_basic_block(function, "look");
        let hit = self.context.append_basic_block(function, "hit");
        let miss = self.context.append_basic_block(function, "miss");
        let end = self.context.append_basic_block(function, "end");
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(test);
        let index = self.builder.build_load(size, at, "index")?.into_int_value();
        let more = if from_end {
            self.builder
                .build_int_compare(IntPredicate::UGT, index, size.const_zero(), "more")?
        } else {
            self.builder
                .build_int_compare(IntPredicate::ULT, index, length, "more")?
        };
        self.builder.build_conditional_branch(more, look, end)?;

        self.builder.position_at_end(look);
        let index = if from_end {
            let before = self.builder.build_int_sub(index, one, "before")?;
            self.builder.build_store(at, before)?;
            before
        } else {
            index
        };
        let llvm = self.llvm_type(element);
        // SAFETY: the index is below the length of the array.
        let kept = unsafe { self.builder.build_gep(llvm, elements, &[index], "kept")? };
        let held = self.builder.build_load(llvm, kept, "held")?;
        let mut same = self.equal(element, held, wanted, true)?;
        if finds_nan && matches!(element, Type::Number | Type::F32) {
            let (held, wanted) = (held.into_float_value(), wanted.into_float_value());
            let held_is_nan =
                self.builder
                    .build_float_compare(FloatPredicate::UNO, held, held, "held_is_nan")?;
            let wanted_is_nan = self.builder.build_float_compare(
                FloatPredicate::UNO,
                wanted,
                wanted,
                "wanted_is_nan",
            )?;
            let both = self.builder.build_and(held_is_nan, wanted_is_nan, "both")?;
            same = self.builder.build_or(same, both, "same")?;
        }
        self.builder.build_conditional_branch(same, hit, miss)?;

        self.builder.position_at_end(hit);
        self.builder.build_store(found, index)?;
        self.builder.build_unconditional_branch(end)?;

        self.builder.position_at_end(miss);
        if !from_end {
            let next = self.builder.build_int_add(index, one, "next")?;
            self.builder.build_store(at, next)?;
        }
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(end);
        Ok(self
            .builder
            .build_load(size, found, "found")?
            .into_int_value())
    }

    /// Writes `slice`: a new array with copies of the elements that
    /// `args` pick from the array that the variable at `place` holds.
    fn elements_sliced(
        &mut self,
        place: PointerValue<'ctx>,
        ty: Type,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let (_, element) = self.element(ty);
        let pointer = self.context.ptr_type(AddressSpace::default());
        let number = self.context.f64_type();
        let mut bounds = Vec::new();
        for argument in args {
            bounds.push(self.value(argument.value)?);
        }
        let start = bounds.first().copied();
        let start = start.unwrap_or_else(|| number.const_zero().into());
        let end = bounds.get(1).copied();
        let has_end = self
            .context
            .i8_type()
            .const_int(u64::from(end.is_some()), false);
        let end = end.unwrap_or_else(|| number.const_zero().into());
        let block = self.builder.build_load(pointer, place, "array")?;
        let first = self.room_of(self.size_type)?;
        let range = self.runtime.array_range;
        let args = [block, start, end, has_end.into(), first.into()];
        let count = self.array_call(range, &args)?.into_int_value();
        let first = self.builder.build_load(self.size_type, first, "first")?;
        let elements = self.array_call(self.runtime.array_elements, &[block])?;
        let llvm = self.llvm_type(element);
        // SAFETY: the runtime keeps the part inside the array, and gives
        // a count of zero for an array with no block.
        let from = unsafe {
            self.builder.build_gep(
                llvm,
                elements.into_pointer_value(),
                &[first.into_int_value()],
                "from",
            )?
        };
        let made = self.room_of(pointer)?;
        self.builder.build_store(made, pointer.const_null())?;
        self.over_elements(from, count, element, |generator, kept| {
            let held = generator.builder.build_load(llvm, kept, "held")?;
            generator.retain(held, element)?;
            generator.push(made, ty, held)
        })?;
        self.builder.build_load(pointer, made, "part")
    }

    /// Adds a copy of each element of the array `block`, of the type
    /// `ty`, to the array that the variable at `made` holds.
    fn elements_copied(
        &mut self,
        made: PointerValue<'ctx>,
        block: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        self.show_elements(block, ty, |generator, held, element| {
            generator.retain(held, element)?;
            generator.push(made, ty, held)
        })
    }
}

/// What `includes`, `indexOf` and `lastIndexOf` look for in an array.
#[derive(Clone, Copy)]
struct Search<'ctx> {
    /// The type of the elements.
    element: Type,
    wanted: BasicValueEnum<'ctx>,
    from_end: bool,
    /// Whether `NaN` counts as equal to `NaN`.
    finds_nan: bool,
}
