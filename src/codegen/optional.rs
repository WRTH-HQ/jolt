//! LLVM code for optional values. A `T?` is a bit that says whether the
//! value is there, and then the `T`. A `string?` has no bit: the address
//! of a string is never zero, so zero stands for `null`.

use inkwell::module::Linkage;
use inkwell::types::BasicTypeEnum;
use inkwell::values::{BasicValueEnum, IntValue, PointerValue};

use crate::source::Span;
use crate::syntax::{BinaryOp, Expr, ExprId, Name};
use crate::types::{Optional, Type};

use super::bug::Bug;
use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn optional_type(&self, optional: Optional) -> BasicTypeEnum<'ctx> {
        match self.types.inner(optional) {
            Type::String => self.string_type.into(),
            inner => {
                let fields = [self.context.bool_type().into(), self.llvm_type(inner)];
                self.context.struct_type(&fields, false).into()
            }
        }
    }

    /// The type an optional type `ty` adds `null` to.
    pub(super) fn inner(&self, ty: Type) -> Type {
        let Type::Optional(optional) = ty else {
            unreachable!("the checker accepts only an optional value here");
        };
        self.types.inner(optional)
    }

    /// `null` as a value of the type `ty`.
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

    /// `value` as a value of the optional type `ty`.
    pub(super) fn some(
        &self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        if self.inner(ty) == Type::String {
            return Ok(value);
        }
        let there = self.context.bool_type().const_all_ones();
        let empty = self.llvm_type(ty).into_struct_type().get_undef();
        let marked = self.builder.build_insert_value(empty, there, 0, "marked")?;
        let filled = self.builder.build_insert_value(marked, value, 1, "some")?;
        Ok(filled.into_struct_value().into())
    }

    /// Whether `value`, of the optional type `ty`, is not `null`.
    pub(super) fn is_present(
        &self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<IntValue<'ctx>> {
        let value = value.into_struct_value();
        let first = self.builder.build_extract_value(value, 0, "first")?;
        if self.inner(ty) == Type::String {
            return self
                .builder
                .build_is_not_null(first.into_pointer_value(), "present");
        }
        Ok(first.into_int_value())
    }

    /// The value inside `value`, of the optional type `ty`, which is not
    /// `null`.
    pub(super) fn unwrapped(
        &self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        if self.inner(ty) == Type::String {
            return Ok(value);
        }
        self.builder
            .build_extract_value(value.into_struct_value(), 1, "inside")
    }

    /// `value`, read from a place declared as `declared`, as the type `ty`
    /// that the checker has shown it to have there.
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

    /// Where the value of type `ty` is, inside a place declared as
    /// `declared`.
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
            Type::Optional(_) if self.inner(declared) == Type::String => (place, Type::String),
            Type::Optional(_) => {
                let optional = self.llvm_type(declared).into_struct_type();
                let inside = self
                    .builder
                    .build_struct_gep(optional, place, 1, "inside")?;
                (inside, self.inner(declared))
            }
            _ => (place, declared),
        };
        // types #union-types
        match (inside, ty) {
            _ if inside == ty => Ok(place),
            (Type::StringSet(_), Type::StringSet(_)) => Ok(place),
            _ => self.place_in_union(place, inside, ty),
        }
    }

    /// Whether the optional value of an expression is not `null`. A value
    /// that has a place is looked at where it is, and not held.
    // types #optional
    pub(super) fn present(&mut self, id: ExprId) -> Built<IntValue<'ctx>> {
        // ownership #3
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

    /// The side of `===` or `!==` that is compared with a `null` written
    /// on the other side.
    pub(super) fn compared_with_null(&self, left: ExprId, right: ExprId) -> Option<ExprId> {
        let is_optional = |id| matches!(self.types.of(id), Type::Optional(_));
        match (self.tree.expr(left), self.tree.expr(right)) {
            (_, Expr::Null) if is_optional(left) => Some(left),
            (Expr::Null, _) if is_optional(right) => Some(right),
            _ => None,
        }
    }

    /// Writes `value === null`, or `value !== null` for [`BinaryOp::NotEqual`].
    // types #optional
    pub(super) fn is_null(&mut self, op: BinaryOp, value: ExprId) -> Built<IntValue<'ctx>> {
        let present = self.present(value)?;
        if op == BinaryOp::NotEqual {
            Ok(present)
        } else {
            self.builder.build_not(present, "absent")
        }
    }

    /// Stops the program unless `present`, at the `!` that ends `span`.
    pub(super) fn guard_present(&mut self, present: IntValue<'ctx>, span: Span) -> Built<()> {
        let mark = Span::new(span.end.saturating_sub(1), span.end);
        self.guard(present, Bug::NullValue, mark, "`!` was given `null`")
    }

    /// Writes `operand!`: the value inside, held by the caller.
    // types #optional
    pub(super) fn non_null(&mut self, id: ExprId, operand: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.used_as(operand);
        let value = self.value(operand)?;
        let present = self.is_present(value, ty)?;
        self.guard_present(present, self.tree.expr_span(id))?;
        self.unwrapped(value, ty)
    }

    /// Where the value inside `operand!` is kept, for an `operand` kept at
    /// `place`.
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
    // types #optional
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
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(absent);
        let other = self.value(right)?;
        let absent_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.llvm_type(ty), "result")?;
        result.add_incoming(&[(&kept, there), (&other, absent_end)]);
        Ok(result.as_basic_value())
    }

    /// Writes `target ??= value`, and gives what the target holds after
    /// it. The value is worked out, and stored, only when the target holds
    /// `null`.
    // types #optional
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

    /// Writes `object?.clone()`, the expression `id`: a copy of the
    /// object, or `null` when there is no object.
    // types #optional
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

    /// Writes `object?.name`: the field, or `null` when there is no
    /// object.
    // types #optional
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
        let held = self
            .builder
            .build_load(self.llvm_type(object_ty), place, "object")?;
        let present = self.is_present(held, object_ty)?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(present, there, after)?;

        self.builder.position_at_end(there);
        let inside = self.narrowed_place(place, object_ty, inner)?;
        let (field, field_ty) = self.field_place(inside, inner, name)?;
        let value = self
            .builder
            .build_load(self.llvm_type(field_ty), field, "value")?;
        self.retain(value, field_ty)?;
        let value = self.widen(value, field_ty, ty)?;
        let there_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.llvm_type(ty), "result")?;
        result.add_incoming(&[(&self.null(ty), start), (&value, there_end)]);
        self.release_temporary(temporary)?;
        Ok(result.as_basic_value())
    }

    /// Whether two values of the optional type `ty` are both `null`, or
    /// both there and equal.
    // types #optional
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

    /// `value`, of the optional type `from`, as the optional type `to`,
    /// which holds every value that `from` does.
    // types #optional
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

    /// Runs `then` on the value inside `value`, of the optional type `ty`,
    /// when it is not `null`.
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
}
