//! LLVM code for unions of values. A union is a number that says which of
//! its types the value has, and then room for the largest of them.

use inkwell::types::StructType;
use inkwell::values::{BasicValueEnum, IntValue, PointerValue};
use inkwell::{AddressSpace, IntPredicate};

use crate::syntax::{ExprId, Name};
use crate::types::{Integer, Kind, Type, Union};

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn union_type(&self, union: Union) -> StructType<'ctx> {
        let members = self.types.members(union).iter();
        let words = members.map(|&member| self.words(member)).max();
        let room = self.context.i64_type().array_type(words.unwrap_or(1));
        let fields = [self.context.i32_type().into(), room.into()];
        self.context.struct_type(&fields, false)
    }

    /// How many words of eight bytes a value in a union takes.
    fn words(&self, member: Type) -> u32 {
        let bytes = self.target.get_abi_size(&self.llvm_type(member));
        bytes.div_ceil(8).max(1) as u32
    }

    /// The number that says the union type `union` holds its type
    /// `member`.
    pub(super) fn tag(&self, union: Type, member: Type) -> IntValue<'ctx> {
        let Type::Union(union) = union else {
            unreachable!("the checker accepts only a union here");
        };
        let tag = self.types.tag(union, member);
        let tag = tag.expect("the checker accepts only a type the union holds");
        self.context.i32_type().const_int(u64::from(tag), false)
    }

    /// Where the value of type `ty` is, inside the place of a union that
    /// the checker has shown to hold it. A smaller union starts where the
    /// whole one does.
    pub(super) fn place_in_union(
        &self,
        place: PointerValue<'ctx>,
        union: Type,
        ty: Type,
    ) -> Built<PointerValue<'ctx>> {
        if let Type::Union(_) = ty {
            return Ok(place);
        }
        let llvm = self.llvm_type(union).into_struct_type();
        self.builder.build_struct_gep(llvm, place, 1, "inside")
    }

    /// The number that says which of its objects the union kept at `place`
    /// holds.
    fn object_held(&self, place: PointerValue<'ctx>, union: Type) -> Built<BasicValueEnum<'ctx>> {
        let llvm = self.llvm_type(union).into_struct_type();
        let tag = self.builder.build_struct_gep(llvm, place, 0, "tag")?;
        self.builder
            .build_load(self.context.i32_type(), tag, "told")
    }

    /// Where the field `name`, which every object of `union` has with one
    /// type, is kept in the union at `place`, and the field's type. Each
    /// object may keep it at a place of its own.
    pub(super) fn field_place_in_union(
        &self,
        place: PointerValue<'ctx>,
        union: Type,
        name: Name,
    ) -> Built<(PointerValue<'ctx>, Type)> {
        let function = self.function();
        let after = self.context.append_basic_block(function, "after");
        let tag = self.object_held(place, union)?.into_int_value();
        let start = self.builder.get_insert_block().expect("inside a function");
        let mut cases = Vec::new();
        let mut places = Vec::new();
        let mut field_ty = Type::Error;
        for member in self.members(union) {
            let block = self.context.append_basic_block(function, "holds");
            cases.push((self.tag(union, member), block));
            self.builder.position_at_end(block);
            let inside = self.place_in_union(place, union, member)?;
            let (object_type, index, ty) = self.field(member, name);
            let field = self
                .builder
                .build_struct_gep(object_type, inside, index, "field")?;
            places.push((field, block));
            field_ty = ty;
            self.builder.build_unconditional_branch(after)?;
        }
        self.builder.position_at_end(start);
        // A union holds one of its objects, so the last case stands for
        // any tag the others do not name.
        let (_, last) = cases.pop().expect("a union holds a type");
        self.builder.build_switch(tag, last, &cases)?;
        self.builder.position_at_end(after);
        let pointer = self.context.ptr_type(AddressSpace::default());
        let field = self.builder.build_phi(pointer, "field")?;
        for (place, block) in &places {
            field.add_incoming(&[(place, *block)]);
        }
        Ok((field.as_basic_value().into_pointer_value(), field_ty))
    }

    pub(super) fn held_tag(&self, value: BasicValueEnum<'ctx>) -> Built<IntValue<'ctx>> {
        let tag = self
            .builder
            .build_extract_value(value.into_struct_value(), 0, "tag")?;
        Ok(tag.into_int_value())
    }

    /// Writes `value instanceof Class`, the expression `id`: whether the
    /// value, which is `value`, holds an object of the class.
    // objects #classes
    pub(super) fn instance_of(&mut self, id: ExprId, value: ExprId) -> Built<IntValue<'ctx>> {
        let asked = self.types.instance_check(id);
        let asked = asked.expect("the checker notes each `instanceof`");
        let ty = self.types.of(value);
        let held = self.value(value)?;
        let answer = match ty {
            Type::Union(_) => {
                let tag = self.held_tag(held)?;
                self.builder.build_int_compare(
                    IntPredicate::EQ,
                    tag,
                    self.tag(ty, asked),
                    "is_instance",
                )?
            }
            // The checker has shown which class the object is of.
            _ => self
                .context
                .bool_type()
                .const_int(u64::from(ty == asked), false),
        };
        self.let_go(value, held, ty)?;
        Ok(answer)
    }

    /// The types of the union type `ty`.
    fn members(&self, ty: Type) -> Vec<Type> {
        let Type::Union(union) = ty else {
            unreachable!("the checker accepts only a union here");
        };
        self.types.members(union).to_vec()
    }

    /// `value` as a value of the union type `union`. `from` is its type:
    /// a type that becomes one of the union's, or a smaller union.
    pub(super) fn in_union(
        &self,
        value: BasicValueEnum<'ctx>,
        from: Type,
        union: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        let Type::Union(to) = union else {
            unreachable!("the checker accepts only a union here");
        };
        if let Type::Union(part) = from {
            let strings = |union| self.types.member_for(union, Type::String);
            return match (strings(part), strings(to)) {
                (Some(set @ Type::StringSet(_)), Some(Type::String)) => {
                    self.set_as_string_in_union(value, from, set, union)
                }
                _ => self.resized(value, union),
            };
        }
        let member = self.types.member_for(to, from);
        let member = member.expect("the checker accepts only a type the union holds");
        let value = self.widen(value, from, member)?;
        let place = self.room(union)?;
        let ty = self.union_type(to);
        let tag = self.builder.build_struct_gep(ty, place, 0, "tag")?;
        self.builder.build_store(tag, self.tag(union, member))?;
        let inside = self.builder.build_struct_gep(ty, place, 1, "inside")?;
        self.builder.build_store(inside, value)?;
        self.builder.build_load(ty, place, "union")
    }

    /// `value`, of the union type `from`, as the union type `union`, which
    /// holds a `string` where `from` holds the set of strings `set`. A
    /// string of a set is kept as its number, and as a `string` it is its
    /// text.
    fn set_as_string_in_union(
        &self,
        value: BasicValueEnum<'ctx>,
        from: Type,
        set: Type,
        union: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        let function = self.function();
        let text = self.context.append_basic_block(function, "text");
        let after = self.context.append_basic_block(function, "after");
        let resized = self.resized(value, union)?;
        let holds = self.builder.build_int_compare(
            IntPredicate::EQ,
            self.held_tag(value)?,
            self.tag(from, set),
            "holds",
        )?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_conditional_branch(holds, text, after)?;

        self.builder.position_at_end(text);
        let inside = self.out_of_union(value, from, set)?;
        let string = self.string_of_set(inside)?;
        let as_string = self.in_union(string, Type::String, union)?;
        let text_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.llvm_type(union), "union")?;
        result.add_incoming(&[(&resized, start), (&as_string, text_end)]);
        Ok(result.as_basic_value())
    }

    /// `value`, of the union type `union`, as the type `ty` the checker
    /// has shown it to hold: one of the union's types, or a smaller union.
    pub(super) fn out_of_union(
        &self,
        value: BasicValueEnum<'ctx>,
        union: Type,
        ty: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        if let Type::Union(_) = ty {
            return self.resized(value, ty);
        }
        let place = self.room(union)?;
        self.builder.build_store(place, value)?;
        let llvm = self.llvm_type(union).into_struct_type();
        let inside = self.builder.build_struct_gep(llvm, place, 1, "inside")?;
        self.builder.build_load(self.llvm_type(ty), inside, "held")
    }

    /// A union value as the union type `to`, which holds the type the
    /// value has. Only the room differs.
    fn resized(&self, value: BasicValueEnum<'ctx>, to: Type) -> Built<BasicValueEnum<'ctx>> {
        let from = value.into_struct_value();
        let to = self.llvm_type(to).into_struct_type();
        if from.get_type() == to {
            return Ok(value);
        }
        let room = |ty: StructType<'ctx>| {
            let room = ty.get_field_type_at_index(1);
            room.expect("a union has room").into_array_type()
        };
        let (from_room, to_room) = (room(from.get_type()), room(to));
        let words = self.builder.build_extract_value(from, 1, "words")?;
        let mut kept = to_room.get_undef();
        for index in 0..from_room.len().min(to_room.len()) {
            let word = self
                .builder
                .build_extract_value(words.into_array_value(), index, "word")?;
            let filled = self.builder.build_insert_value(kept, word, index, "kept")?;
            kept = filled.into_array_value();
        }
        let tagged =
            self.builder
                .build_insert_value(to.get_undef(), self.held_tag(value)?, 0, "tagged")?;
        let resized = self
            .builder
            .build_insert_value(tagged, kept, 1, "resized")?;
        Ok(resized.into_struct_value().into())
    }

    /// Runs `then` on the value inside the union `value`, for the type it
    /// holds. `skip` says which types `then` is not run for. With a
    /// `result`, which is a type and the value to give for a skipped
    /// type, the value `then` gave is returned.
    fn by_member(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
        result: Option<(Type, BasicValueEnum<'ctx>)>,
        skip: impl Fn(&Self, Type) -> bool,
        mut then: impl FnMut(
            &mut Self,
            BasicValueEnum<'ctx>,
            Type,
        ) -> Built<Option<BasicValueEnum<'ctx>>>,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let function = self.function();
        let after = self.context.append_basic_block(function, "after");
        let tag = self.held_tag(value)?;
        let start = self.builder.get_insert_block().expect("inside a function");
        let mut cases = Vec::new();
        let mut incoming = Vec::new();
        for member in self.members(ty) {
            if skip(self, member) {
                continue;
            }
            let block = self.context.append_basic_block(function, "holds");
            cases.push((self.tag(ty, member), block));
            self.builder.position_at_end(block);
            let inside = self.out_of_union(value, ty, member)?;
            let given = then(self, inside, member)?;
            let end = self.builder.get_insert_block().expect("inside a function");
            incoming.extend(given.map(|given| (given, end)));
            self.builder.build_unconditional_branch(after)?;
        }
        self.builder.position_at_end(start);
        self.builder.build_switch(tag, after, &cases)?;
        self.builder.position_at_end(after);
        let Some((result, other)) = result else {
            return Ok(None);
        };
        let phi = self.builder.build_phi(self.llvm_type(result), "result")?;
        phi.add_incoming(&[(&other, start)]);
        for (given, end) in &incoming {
            phi.add_incoming(&[(given, *end)]);
        }
        Ok(Some(phi.as_basic_value()))
    }

    /// Runs `count` on what a union holds, when that is counted. With
    /// `ended`, the place that owned the union is done with it, and
    /// `count` runs for an object with a cleanup as well.
    pub(super) fn count_in_union(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
        ended: bool,
        mut count: impl FnMut(&mut Self, BasicValueEnum<'ctx>, Type) -> Built<()>,
    ) -> Built<()> {
        let skip = |generator: &Self, member| {
            let cleans = ended && generator.types.has_cleanup(member);
            !generator.holds_counted(member) && !cleans
        };
        self.by_member(value, ty, None, skip, |generator, inside, member| {
            count(generator, inside, member)?;
            Ok(None)
        })?;
        Ok(())
    }

    /// Whether two values of the union type `ty` hold the same type and
    /// equal values of it.
    // types #union-types
    pub(super) fn unions_equal(
        &mut self,
        ty: Type,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let function = self.function();
        let compare = self.context.append_basic_block(function, "compare");
        let after = self.context.append_basic_block(function, "after");
        let (left_tag, right_tag) = (self.held_tag(left)?, self.held_tag(right)?);
        let same_type =
            self.builder
                .build_int_compare(IntPredicate::EQ, left_tag, right_tag, "same_type")?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(same_type, compare, after)?;

        self.builder.position_at_end(compare);
        let differ = self.context.bool_type().const_zero();
        let result = Some((Type::Boolean, differ.into()));
        let same = self.by_member(
            left,
            ty,
            result,
            |_, _| false,
            |generator, inside, member| {
                let other = generator.out_of_union(right, ty, member)?;
                let same = generator.equal(member, inside, other, true)?;
                Ok(Some(same.into()))
            },
        )?;
        let same = same.expect("asked for a result").into_int_value();
        let compare_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.context.bool_type(), "equal")?;
        result.add_incoming(&[(&differ, start), (&same, compare_end)]);
        Ok(result.as_basic_value().into_int_value())
    }

    /// Writes the hash of `value`, of the union type `ty`: made from
    /// which type it holds and the hash of the value as that type.
    // types #arrays-map-and-set
    pub(super) fn union_hash(
        &mut self,
        ty: Type,
        value: BasicValueEnum<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let word = self.context.i64_type();
        let tag = self.held_tag(value)?;
        let tag = self
            .builder
            .build_int_z_extend_or_bit_cast(tag, word, "tag")?;
        let result = Some((Type::Integer(Integer::U64), word.const_zero().into()));
        let inside = self.by_member(
            value,
            ty,
            result,
            |_, _| false,
            |generator, inside, member| {
                let hash = generator.hash_of(member, inside)?;
                Ok(Some(hash.into()))
            },
        )?;
        let inside = inside.expect("asked for a result");
        self.hashed(self.runtime.hash_both, &[tag.into(), inside.into()])
    }

    /// Runs `write` on the value a union holds, with its type.
    pub(super) fn write_union(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
        mut write: impl FnMut(&mut Self, BasicValueEnum<'ctx>, Type) -> Built<()>,
    ) -> Built<()> {
        self.by_member(
            value,
            ty,
            None,
            |_, _| false,
            |generator, inside, member| {
                write(generator, inside, member)?;
                Ok(None)
            },
        )?;
        Ok(())
    }

    /// Writes `typeof operand`: the string for the type the value has, as
    /// one of the set of strings `typeof` gives here.
    // types #union-types
    pub(super) fn type_of(&mut self, operand: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.used_as(operand);
        let value = self.value(operand)?;
        let result = self.name_of_type(value, ty)?;
        self.let_go(operand, value, ty)?;
        Ok(result.into())
    }

    /// What `typeof` says about `value`, of the type `ty`.
    fn name_of_type(&self, value: BasicValueEnum<'ctx>, ty: Type) -> Built<IntValue<'ctx>> {
        // types #enums
        let ty = match ty {
            Type::Enum(of) => self.types.kept_as(of),
            ty => ty,
        };
        let name = |ty: Type| {
            let name = match Kind::of(ty) {
                Some(kind) => kind.name(),
                None => "object",
            };
            self.string_in_set(&format!("{name:?}"))
        };
        match ty {
            // types #optional
            Type::Optional(_) => {
                let present = self.is_present(value, ty)?;
                let inside = self.unwrapped(value, ty)?;
                let held = self.name_of_type(inside, self.inner(ty))?;
                let named = self
                    .builder
                    .build_select(present, held, name(Type::Null), "name")?;
                Ok(named.into_int_value())
            }
            Type::Union(_) => {
                let members = self.members(ty);
                let mut result = name(members[0]);
                let tag = self.held_tag(value)?;
                for &member in &members[1..] {
                    let holds = self.builder.build_int_compare(
                        IntPredicate::EQ,
                        tag,
                        self.tag(ty, member),
                        "holds",
                    )?;
                    let named = self
                        .builder
                        .build_select(holds, name(member), result, "name")?;
                    result = named.into_int_value();
                }
                Ok(result)
            }
            _ => Ok(name(ty)),
        }
    }
}
