//! Views: a part of an array where it is, held as where its first
//! element is and how many elements it has. A view holds no count of the
//! array: the ownership rules keep the array as it is while one is in
//! use.
// types #a-part-of-an-array-is-a-view

use inkwell::IntPredicate;
use inkwell::values::{
    BasicMetadataValueEnum, BasicValueEnum, IntValue, PointerValue, StructValue,
};

use crate::syntax::{Argument, ExprId, Name, PatternId, StmtId};
use crate::types::{Callable, Type};

use super::generator::{Breakable, Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    fn view_made(
        &self,
        first: PointerValue<'ctx>,
        count: IntValue<'ctx>,
    ) -> Built<BasicValueEnum<'ctx>> {
        let view = self.view_type.get_undef();
        let view = self.builder.build_insert_value(view, first, 0, "first")?;
        let view = self.builder.build_insert_value(view, count, 1, "view")?;
        Ok(view.into_struct_value().into())
    }

    /// Where the first element of `view` is, and how many it has.
    pub(super) fn view_parts(
        &self,
        view: BasicValueEnum<'ctx>,
    ) -> Built<(PointerValue<'ctx>, IntValue<'ctx>)> {
        let view = view.into_struct_value();
        let first = self.builder.build_extract_value(view, 0, "first")?;
        let count = self.builder.build_extract_value(view, 1, "count")?;
        Ok((first.into_pointer_value(), count.into_int_value()))
    }

    /// Where the first element of the array or the view that `id` gives
    /// is, and how many elements it has. An array that has no place of
    /// its own is held until the scope ends, for a view of it may be in
    /// use until then.
    pub(super) fn elements_of(
        &mut self,
        id: ExprId,
    ) -> Built<(PointerValue<'ctx>, IntValue<'ctx>)> {
        if let Type::View(..) = self.types.of(id) {
            let view = self.value(id)?;
            return self.view_parts(view);
        }
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let place = if self.has_place(id) {
            let (place, temporary) = self.object_place(id)?;
            if let Some((place, ty)) = temporary {
                self.own(place, ty);
            }
            place
        } else {
            // The array itself is asked for, whatever it is used as.
            let ty = self.types.of(id);
            let array = self.own_value(id)?;
            let array = array.expect("an array is a value");
            let place = self.room(ty)?;
            self.builder.build_store(place, array)?;
            self.own(place, ty);
            self.held_arrays.insert(id, place);
            place
        };
        let block = self.builder.build_load(pointer, place, "array")?;
        let count = self.length(block)?;
        let first = self.array_call(self.runtime.array_elements, &[block])?;
        Ok((first.into_pointer_value(), count))
    }

    /// Writes `id`, an array, where a view is asked for: a view of all
    /// of it.
    pub(super) fn view_of_all(&mut self, id: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let (first, count) = self.elements_of(id)?;
        self.view_made(first, count)
    }

    /// Writes `object.slice(args)`, where `object` is an array or a
    /// view: a view of the elements the two numbers pick.
    pub(super) fn sliced(
        &mut self,
        object: ExprId,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let (_, element) = self.element(self.types.of(object));
        let number = self.context.f64_type();
        let (elements, length) = self.elements_of(object)?;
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
        let first = self.room_of(self.size_type)?;
        let range = self.runtime.array_range;
        let args = [length.into(), start, end, has_end.into(), first.into()];
        let count = self.array_call(range, &args)?.into_int_value();
        let first = self.builder.build_load(self.size_type, first, "first")?;
        let llvm = self.llvm_type(element);
        // SAFETY: the runtime keeps the part inside the elements, and
        // gives a count of zero where there are none.
        let from = unsafe {
            self.builder
                .build_gep(llvm, elements, &[first.into_int_value()], "from")?
        };
        self.view_made(from, count)
    }

    /// Writes the call `id` of `object.name(args)`, a method of a view
    /// that is not written in the library. `None` is the value of one
    /// that gives nothing.
    pub(super) fn view_method(
        &mut self,
        id: ExprId,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let ty = self.types.of(object);
        let value = match self.tree.text(name.symbol) {
            "clone" => self.view_cloned(object)?,
            "slice" => self.sliced(object, args)?,
            "filter" => self.view_of_all(object)?,
            method @ ("reverse" | "sort" | "reorder") => {
                let elements = self.elements_of(object)?;
                self.elements_moved(elements, ty, method, args)?;
                return Ok(None);
            }
            method => {
                let elements = self.elements_of(object)?;
                self.elements_read(id, elements, ty, method, args)?
            }
        };
        Ok(Some(value))
    }

    /// The function that `test` names or is, to call where a lazy view
    /// is gone through, with the type it is called as.
    fn picking(&mut self, test: ExprId) -> Built<(StructValue<'ctx>, Callable)> {
        let callable = self.types.picks_as(test);
        let callable = callable.expect("the checker gives the function of a lazy view its type");
        let held = match self.names.function_passed(self.tree, test) {
            Some(function) => self.lent_function(function, callable)?,
            None => self.value(test)?,
        };
        Ok((held.into_struct_value(), callable))
    }

    /// Whether the function `held`, a `callable`, picks the element of
    /// the type `ty` kept at `place`, which has the number `index`.
    fn picked(
        &mut self,
        held: StructValue<'ctx>,
        callable: Callable,
        (place, ty): (PointerValue<'ctx>, Type),
        index: IntValue<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let number = self.context.f64_type();
        let index = self
            .builder
            .build_unsigned_int_to_float(index, number, "number")?;
        // An object is lent where it is, and any other value is passed
        // as a copy that the function lets go of.
        let item: BasicMetadataValueEnum = if self.is_lent(ty) {
            place.into()
        } else {
            let value = self.builder.build_load(self.llvm_type(ty), place, "item")?;
            self.retain(value, ty)?;
            value.into()
        };
        let picked = self.call_held_with(held, callable, &[item, index.into()])?;
        let picked = picked.expect("the function of a lazy view gives a `boolean`");
        Ok(picked.into_int_value())
    }

    /// Writes `object.length` for a view.
    pub(super) fn view_length(&mut self, object: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let (_, count) = self.elements_of(object)?;
        let number = self.context.f64_type();
        let length = self
            .builder
            .build_unsigned_int_to_float(count, number, "length")?;
        Ok(length.into())
    }

    /// Writes `object.clone()` for a view: a new array that holds a copy
    /// of each element.
    fn view_cloned(&mut self, object: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let (array, element) = self.element(self.types.of(object));
        let ty = Type::Array(array);
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let (first, count) = self.elements_of(object)?;
        let made = self.room_of(pointer)?;
        self.builder.build_store(made, pointer.const_null())?;
        let llvm = self.llvm_type(element);
        self.over_elements(first, count, element, |generator, kept| {
            let held = generator.builder.build_load(llvm, kept, "held")?;
            generator.retain(held, element)?;
            let own = generator.copied(held, element)?;
            generator.push(made, ty, own)
        })?;
        self.builder.build_load(pointer, made, "copy")
    }

    /// Adds the elements of the view `value`, of the type `ty`, to what
    /// is shown, with `each` to add one.
    pub(super) fn show_viewed(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
        mut each: impl FnMut(&mut Self, BasicValueEnum<'ctx>, Type) -> Built<()>,
    ) -> Built<()> {
        let (_, element) = self.element(ty);
        let (first, count) = self.view_parts(value)?;
        let llvm = self.llvm_type(element);
        self.over_elements(first, count, element, |generator, place| {
            let held = generator.builder.build_load(llvm, place, "held")?;
            each(generator, held, element)
        })
    }

    /// Writes `for (const name of iterable) body` where `iterable` is a
    /// view: its elements do not change in number while the loop runs.
    /// A lazy view goes through the view it picks from, and its function
    /// says of each element whether the body runs for it.
    pub(super) fn for_of_view(
        &mut self,
        pattern: PatternId,
        iterable: ExprId,
        body: StmtId,
    ) -> Built<()> {
        let (_, element) = self.element(self.types.of(iterable));
        let size = self.size_type;
        let variable = self.names.binding(pattern);
        let variable = variable.expect("the checker accepts only a named loop variable");
        self.enter();
        let picked = self.types.effects().get(&iterable);
        let picked = picked.and_then(|effect| effect.picked);
        let from = picked.map_or(iterable, |(from, _)| from);
        let (first, count) = self.elements_of(from)?;
        let picks = match picked {
            Some((_, test)) => Some(self.picking(test)?),
            None => None,
        };
        let at = self.room_of(size)?;
        self.builder.build_store(at, size.const_zero())?;
        let function = self.function();
        let test = self.context.append_basic_block(function, "test");
        let round = self.context.append_basic_block(function, "round");
        let step = self.context.append_basic_block(function, "step");
        let end = self.context.append_basic_block(function, "end");
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(test);
        let index = self.builder.build_load(size, at, "index")?.into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, index, count, "more")?;
        self.builder.build_conditional_branch(more, round, end)?;

        self.builder.position_at_end(round);
        self.breakables.push(Breakable {
            next: Some(step),
            end,
            depth: self.scopes.len(),
        });
        self.enter();
        let llvm = self.llvm_type(element);
        // SAFETY: the index is below the number of elements of the view.
        let current = unsafe { self.builder.build_gep(llvm, first, &[index], "element")? };
        if let Some((held, callable)) = picks {
            let picked = self.picked(held, callable, (current, element), index)?;
            let taken = self.context.append_basic_block(function, "picked");
            self.builder.build_conditional_branch(picked, taken, step)?;
            self.builder.position_at_end(taken);
        }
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
}
