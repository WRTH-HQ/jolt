//! LLVM code for the methods of arrays.
// types #arrays-map-and-set

use inkwell::values::{BasicValueEnum, IntValue, PointerValue};
use inkwell::{AddressSpace, FloatPredicate, IntPredicate};

use jolt_sema::types::Type;
use jolt_syntax::syntax::{Argument, ExprId, Name};

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn array_method(
        &mut self,
        id: ExprId,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let ty = self.types.of(object);
        let text = self.tree.text(name.symbol);
        // types #a-part-of-an-array-is-a-view
        if text == "slice" {
            return Ok(Some(self.sliced(object, args)?));
        }
        if text == "view" {
            return Ok(Some(self.viewed(id, object, args)?));
        }
        if text == "pointer" {
            let (elements, _) = self.elements_of(object)?;
            return Ok(Some(elements.into()));
        }
        // A lazy view is the view it picks from, and the function that
        // picks is passed where it is gone through.
        if text == "filter" {
            return Ok(Some(self.view_of_all(object)?));
        }
        let (place, temporary) = self.object_place(object)?;
        let result = self.array_method_on(id, place, ty, name, args)?;
        self.release_temporary(temporary)?;
        Ok(result)
    }

    pub(super) fn array_method_on(
        &mut self,
        id: ExprId,
        place: PointerValue<'ctx>,
        ty: Type,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let text = self.tree.text(name.symbol);
        let result = match text {
            "slice" | "view" => {
                let (_, element) = self.element(ty);
                let block = self.builder.build_load(pointer, place, "array")?;
                let elements = self.run_of(block, ty)?;
                let view = if text == "view" {
                    self.viewed_of(id, elements, element, args)?
                } else {
                    self.sliced_of(elements, element, args)?
                };
                Some(view)
            }
            "pointer" => {
                let block = self.builder.build_load(pointer, place, "array")?;
                let (elements, _) = self.run_of(block, ty)?;
                Some(elements.into())
            }
            "push" | "unshift" => Some(self.elements_added(place, ty, text == "push", args)?),
            "pop" | "shift" => Some(self.element_taken(id, place, ty, text == "pop")?),
            "drain" => {
                let held = self.builder.build_load(pointer, place, "drained")?;
                self.builder.build_store(place, pointer.const_null())?;
                Some(held)
            }
            "reverse" | "sort" | "reorder" => {
                let block = self.builder.build_load(pointer, place, "array")?;
                let count = self.length(block)?;
                let first = self.array_call(self.runtime.array_elements, &[block])?;
                let elements = (first.into_pointer_value(), count);
                self.elements_moved(elements, ty, text, args)?;
                // An array with no name is given on, changed.
                match self.types.of(id) {
                    Type::Array(_) => {
                        self.retain(block, ty)?;
                        Some(block)
                    }
                    _ => None,
                }
            }
            "clone" => {
                let held = self.builder.build_load(pointer, place, "array")?;
                self.retain(held, ty)?;
                Some(self.copied(held, ty)?)
            }
            "join" | "includes" | "indexOf" | "lastIndexOf" => {
                let block = self.builder.build_load(pointer, place, "array")?;
                let count = self.length(block)?;
                let first = self.array_call(self.runtime.array_elements, &[block])?;
                let elements = (first.into_pointer_value(), count);
                Some(self.elements_read(id, elements, ty, text, args)?)
            }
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
        Ok(result)
    }

    fn elements_added(
        &mut self,
        place: PointerValue<'ctx>,
        ty: Type,
        at_end: bool,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        if args.iter().any(|argument| argument.spread) {
            let pointer = self.context.ptr_type(AddressSpace::default());
            let staged = self.room_of(pointer)?;
            self.builder.build_store(staged, pointer.const_null())?;
            let so_far = self.held_so_far();
            self.hold_kept(staged, ty);
            for argument in args {
                if argument.spread {
                    self.spread_into(staged, ty, argument.value)?;
                } else {
                    let value = self.value(argument.value)?;
                    self.push(staged, ty, value)?;
                }
            }
            self.used(so_far);
            if at_end {
                let block = self.builder.build_load(pointer, staged, "staged")?;
                self.elements_copied(place, block, ty)?;
                self.release(block, ty)?;
            } else {
                let old = self.builder.build_load(pointer, place, "array")?;
                self.elements_copied(staged, old, ty)?;
                self.release(old, ty)?;
                let joined = self.builder.build_load(pointer, staged, "joined")?;
                self.builder.build_store(place, joined)?;
            }
            let block = self.builder.build_load(pointer, place, "array")?;
            let length = self.length(block)?;
            let number = self.context.f64_type();
            let length = self
                .builder
                .build_unsigned_int_to_float(length, number, "length")?;
            return Ok(length.into());
        }
        let (array, element) = self.element(ty);
        let mut values = Vec::new();
        let so_far = self.held_so_far();
        for argument in args {
            let value = self.value(argument.value)?;
            self.hold(value, element);
            values.push(value);
        }
        self.used(so_far);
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

    /// Writes `reverse`, `sort` with no function, or the library's
    /// `reorder`, the method named `method`, on `elements`: where the
    /// first element of an array or a `mut` view of the type `ty` is,
    /// and how many it has. The elements change places where they are.
    pub(super) fn elements_moved(
        &mut self,
        (first, count): (PointerValue<'ctx>, IntValue<'ctx>),
        ty: Type,
        method: &str,
        args: &[Argument],
    ) -> Built<()> {
        let (_, element) = self.element(ty);
        let size = self.element_size(element);
        match method {
            "reverse" => {
                let reverse = self.runtime.array_reverse;
                let args = [first.into(), count.into(), size.into()];
                self.builder.build_call(reverse, &args, "")?;
            }
            "sort" => {
                let sort = self.runtime.array_sort_strings;
                self.builder
                    .build_call(sort, &[first.into(), count.into()], "")?;
            }
            _ => {
                let order = self.value(args[0].value)?;
                let reorder = self.runtime.array_reorder;
                let moved = [first.into(), count.into(), size.into(), order.into()];
                self.builder.build_call(reorder, &moved, "")?;
                self.release(order, self.types.used_as(args[0].value))?;
            }
        }
        Ok(())
    }

    /// Writes the call `id` of `join`, `includes`, `indexOf`,
    /// `lastIndexOf` or `at`, the method named `method`, on `elements`:
    /// where the first element of an array or a view of the type `ty`
    /// is, and how many it has.
    pub(super) fn elements_read(
        &mut self,
        id: ExprId,
        elements: (PointerValue<'ctx>, IntValue<'ctx>),
        ty: Type,
        method: &str,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        match method {
            "join" => self.elements_joined(elements, ty, args),
            _ => self.element_searched(id, elements, ty, method, args),
        }
    }

    fn elements_joined(
        &mut self,
        (first, count): (PointerValue<'ctx>, IntValue<'ctx>),
        ty: Type,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let (_, element) = self.element(ty);
        let llvm = self.llvm_type(element);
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
        let text_add = self.runtime.text_add;
        self.over_elements(first, count, element, |generator, place| {
            let held = generator.builder.build_load(llvm, place, "held")?;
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

    fn element_searched(
        &mut self,
        id: ExprId,
        elements: (PointerValue<'ctx>, IntValue<'ctx>),
        ty: Type,
        method: &str,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let (_, element) = self.element(ty);
        let wanted = self.value(args[0].value)?;
        let search = Search {
            element,
            wanted,
            from_end: method == "lastIndexOf",
            // `includes` finds `NaN`, which `===` does not.
            finds_nan: method == "includes",
        };
        let found = self.position_of(elements, &search)?;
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

    fn position_of(
        &mut self,
        (elements, length): (PointerValue<'ctx>, IntValue<'ctx>),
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

#[derive(Clone, Copy)]
struct Search<'ctx> {
    element: Type,
    wanted: BasicValueEnum<'ctx>,
    from_end: bool,
    finds_nan: bool,
}
