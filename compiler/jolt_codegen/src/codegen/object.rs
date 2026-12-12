//! LLVM code for objects: an object is its fields side by side, and a
//! function is lent the object it is passed, as a pointer to where it is.

use inkwell::AddressSpace;
use inkwell::types::StructType;
use inkwell::values::{BasicMetadataValueEnum, BasicValue, BasicValueEnum, IntValue, PointerValue};

use jolt_sema::names::Definition;
use jolt_sema::types::{Object, Outcome, Type};
use jolt_syntax::syntax::{
    BinaryOp, Expr, ExprId, FunctionId, Name, Placed, PostfixOp, Property, PropertyName, Symbol,
};

use super::generator::{Built, Generator};

/// An object made for one use, to let go of after it: where it is kept,
/// and its type.
pub(super) type Temporary<'ctx> = Option<(PointerValue<'ctx>, Type)>;

/// Where a value is kept, the type that place is declared with, and what
/// to let go of after the place has been used.
pub(super) type Kept<'ctx> = (PointerValue<'ctx>, Type, Temporary<'ctx>);

/// What a call does, once it is over, with an argument it lent.
#[derive(Clone, Copy)]
pub(super) struct Lent<'ctx> {
    temporary: Temporary<'ctx>,
    moved: Option<Moved<'ctx>>,
}

impl<'ctx> Lent<'ctx> {
    pub(super) fn borrowed() -> Self {
        Self {
            temporary: None,
            moved: None,
        }
    }

    pub(super) fn temporary(place: PointerValue<'ctx>, ty: Type) -> Self {
        Self {
            temporary: Some((place, ty)),
            moved: None,
        }
    }
}

#[derive(Clone, Copy)]
struct Moved<'ctx> {
    place: PointerValue<'ctx>,
    wider: Type,
    kept: PointerValue<'ctx>,
    ty: Type,
}

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn object_type(&self, object: Object) -> StructType<'ctx> {
        if self.types.is_interface(object) {
            return self.interface_fat_type();
        }
        let layout = self.types.layout(object);
        let mut fields: Vec<_> = self
            .types
            .fields(object)
            .iter()
            .map(|field| self.llvm_type(field.ty))
            .collect();
        let raw = self.context.struct_type(&fields, layout.packed);
        if layout.align.is_some() {
            let natural = self.target.get_abi_size(&raw);
            let target = self.types.size_of(Type::Object(object));
            if target > natural {
                let pad = (target - natural) as u32;
                fields.push(self.context.i8_type().array_type(pad).into());
                return self.context.struct_type(&fields, layout.packed);
            }
        }
        raw
    }

    pub(super) fn field(&self, ty: Type, name: Name) -> (StructType<'ctx>, u32, Type) {
        let Type::Object(object) = ty else {
            unreachable!("the checker accepts a field only of an object");
        };
        let fields = self.types.fields(object);
        let index = fields.iter().position(|field| field.name == name.symbol);
        let index = index.expect("the checker accepts only a field the type has");
        (self.object_type(object), index as u32, fields[index].ty)
    }

    // objects #objects
    pub(super) fn object_literal(
        &mut self,
        id: ExprId,
        properties: &[Placed<Property>],
    ) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.of(id);
        let Type::Object(object) = ty else {
            unreachable!("the checker gives an object literal an object type");
        };
        if properties
            .iter()
            .any(|property| matches!(property.node, Property::Spread(_)))
        {
            return self.object_literal_with_spread(ty, object, properties);
        }
        let mut made = self.object_type(object).get_undef();
        let so_far = self.held_so_far();
        // types #optional
        for (index, field) in self.types.fields(object).iter().enumerate() {
            if let Type::Optional(_) = field.ty {
                let null = self.null(field.ty);
                let with_field =
                    self.builder
                        .build_insert_value(made, null, index as u32, "made")?;
                made = with_field.into_struct_value();
            }
        }
        for property in properties {
            let (name, value) = match &property.node {
                Property::Field {
                    name: PropertyName::Name(name),
                    value,
                }
                | Property::Shorthand { name, value } => (name, value),
                _ => unreachable!("the checker accepts only fields with a plain name"),
            };
            let (_, index, field) = self.field(ty, *name);
            let value = self.value(*value)?;
            self.hold(value, field);
            let with_field = self
                .builder
                .build_insert_value(made, value, index, "made")?;
            made = with_field.into_struct_value();
        }
        self.used(so_far);
        Ok(made.into())
    }

    fn object_literal_with_spread(
        &mut self,
        ty: Type,
        object: Object,
        properties: &[Placed<Property>],
    ) -> Built<BasicValueEnum<'ctx>> {
        let struct_type = self.object_type(object);
        let place = self.room(ty)?;
        let target_fields = self.types.fields(object).to_vec();
        let mut set = vec![false; target_fields.len()];
        let so_far = self.held_so_far();
        // types #optional
        for (index, field) in target_fields.iter().enumerate() {
            if let Type::Optional(_) = field.ty {
                let slot =
                    self.builder
                        .build_struct_gep(struct_type, place, index as u32, "field")?;
                self.builder.build_store(slot, self.null(field.ty))?;
            }
        }
        for (prop_index, property) in properties.iter().enumerate() {
            match &property.node {
                Property::Field {
                    name: PropertyName::Name(name),
                    value,
                }
                | Property::Shorthand { name, value } => {
                    let val_ty = self.types.used_as(*value);
                    let evaluated = self.value(*value)?;
                    if self.field_overwritten_after(properties, prop_index, name.symbol) {
                        self.release(evaluated, val_ty)?;
                        continue;
                    }
                    let index = target_fields
                        .iter()
                        .position(|field| field.name == name.symbol)
                        .expect("the checker accepts only a field the type has");
                    let dst_ty = target_fields[index].ty;
                    let wide = self.widen(evaluated, val_ty, dst_ty)?;
                    self.store_literal_field(
                        place,
                        struct_type,
                        index,
                        dst_ty,
                        wide,
                        &mut set[index],
                    )?;
                }
                Property::Spread(spread) => {
                    let source_ty = self.types.of(*spread);
                    let Type::Object(source) = source_ty else {
                        unreachable!("the checker accepts only an object in object spread");
                    };
                    let source_val = self.value(*spread)?.into_struct_value();
                    let source_fields = self.types.fields(source).to_vec();
                    for (src_index, src_field) in source_fields.into_iter().enumerate() {
                        let extracted = self.builder.build_extract_value(
                            source_val,
                            src_index as u32,
                            "spread",
                        )?;
                        if self.field_overwritten_after(properties, prop_index, src_field.name) {
                            self.release(extracted, src_field.ty)?;
                            continue;
                        }
                        let Some(dst_index) = target_fields
                            .iter()
                            .position(|field| field.name == src_field.name)
                        else {
                            self.release(extracted, src_field.ty)?;
                            continue;
                        };
                        let dst_ty = target_fields[dst_index].ty;
                        if src_field.ty == Type::Null {
                            if !set[dst_index] && dst_ty == Type::Null {
                                self.store_literal_field(
                                    place,
                                    struct_type,
                                    dst_index,
                                    dst_ty,
                                    extracted,
                                    &mut set[dst_index],
                                )?;
                            }
                            continue;
                        }
                        if let Type::Optional(optional) = src_field.ty
                            && set[dst_index]
                        {
                            let present = self.is_present(extracted, src_field.ty)?;
                            let function = self.function();
                            let overwrite = self.context.append_basic_block(function, "spread.set");
                            let after = self.context.append_basic_block(function, "spread.after");
                            self.builder
                                .build_conditional_branch(present, overwrite, after)?;
                            self.builder.position_at_end(overwrite);
                            let inner_ty = self.types.inner(optional);
                            let inner_val = self.unwrapped(extracted, src_field.ty)?;
                            let wide = self.widen(inner_val, inner_ty, dst_ty)?;
                            let slot = self.builder.build_struct_gep(
                                struct_type,
                                place,
                                dst_index as u32,
                                "field",
                            )?;
                            if self.is_held(dst_ty) {
                                let old =
                                    self.builder
                                        .build_load(self.llvm_type(dst_ty), slot, "old")?;
                                self.builder.build_store(slot, wide)?;
                                self.release(old, dst_ty)?;
                            } else {
                                self.builder.build_store(slot, wide)?;
                            }
                            self.builder.build_unconditional_branch(after)?;
                            self.builder.position_at_end(after);
                            continue;
                        }
                        let wide = self.widen(extracted, src_field.ty, dst_ty)?;
                        self.store_literal_field(
                            place,
                            struct_type,
                            dst_index,
                            dst_ty,
                            wide,
                            &mut set[dst_index],
                        )?;
                    }
                }
                _ => unreachable!("the checker accepts only fields with a plain name or spread"),
            }
        }
        self.used(so_far);
        self.builder.build_load(struct_type, place, "made")
    }

    fn store_literal_field(
        &mut self,
        place: PointerValue<'ctx>,
        struct_type: StructType<'ctx>,
        index: usize,
        field_ty: Type,
        value: BasicValueEnum<'ctx>,
        was_set: &mut bool,
    ) -> Built<()> {
        let slot = self
            .builder
            .build_struct_gep(struct_type, place, index as u32, "field")?;
        if *was_set {
            if self.is_held(field_ty) {
                let old = self
                    .builder
                    .build_load(self.llvm_type(field_ty), slot, "old")?;
                self.builder.build_store(slot, value)?;
                self.release(old, field_ty)?;
            } else {
                self.builder.build_store(slot, value)?;
            }
        } else {
            self.builder.build_store(slot, value)?;
            self.hold_kept(slot, field_ty);
            *was_set = true;
        }
        Ok(())
    }

    fn field_overwritten_after(
        &self,
        properties: &[Placed<Property>],
        after: usize,
        name: Symbol,
    ) -> bool {
        for property in properties.iter().skip(after + 1) {
            match &property.node {
                Property::Field {
                    name: PropertyName::Name(field),
                    ..
                }
                | Property::Shorthand { name: field, .. }
                    if field.symbol == name =>
                {
                    return true;
                }
                Property::Spread(spread) => {
                    if let Type::Object(source) = self.types.of(*spread)
                        && let Some(field) = self
                            .types
                            .fields(source)
                            .iter()
                            .find(|field| field.name == name)
                        && !matches!(field.ty, Type::Null | Type::Optional(_))
                    {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    pub(super) fn stops_at_null(&self, object: ExprId) -> bool {
        matches!(self.types.of(object), Type::Optional(_))
    }

    pub(super) fn has_place(&self, id: ExprId) -> bool {
        match self.tree.expr(id) {
            Expr::Name(_) => self.constant_value(id).is_none(),
            Expr::Member { .. } if self.names.library_member(self.tree, id).is_some() => false,
            Expr::Member {
                object, optional, ..
            } => !optional && !self.stops_at_null(*object),
            Expr::Postfix { op, .. } => *op == PostfixOp::NonNull,
            Expr::Assign { .. } => true,
            Expr::Index {
                object, optional, ..
            } => !optional && !self.stops_at_null(*object),
            Expr::Call { callee, .. } => self.lender(*callee).is_some(),
            Expr::Conditional { .. } | Expr::Binary { .. } => self.picked_in_place(id).is_some(),
            _ => false,
        }
    }

    // ownership #2
    fn picked_in_place(&self, id: ExprId) -> Option<[ExprId; 2]> {
        let ty = self.types.of(id);
        let (sides, first_ty) = match self.tree.expr(id) {
            Expr::Conditional {
                then, otherwise, ..
            } => ([*then, *otherwise], self.types.of(*then)),
            // The left side is kept with `null` beside it.
            Expr::Binary {
                op: BinaryOp::NullishOr,
                left,
                right,
            } => match self.types.of(*left) {
                left_ty if left_ty == ty => ([*left, *right], ty),
                left_ty => ([*left, *right], self.inner(left_ty)),
            },
            _ => return None,
        };
        let [first, second] = sides;
        let kept = first_ty == ty
            && self.types.of(second) == ty
            && self.lasts(first)
            && self.lasts(second);
        kept.then_some(sides)
    }

    fn lasts(&self, id: ExprId) -> bool {
        match self.tree.expr(id) {
            Expr::Name(_) => self.constant_value(id).is_none(),
            Expr::Member {
                object, optional, ..
            } => !optional && !self.stops_at_null(*object) && self.lasts(*object),
            Expr::Postfix {
                op: PostfixOp::NonNull,
                operand,
            } => self.lasts(*operand),
            Expr::Assign { .. } => true,
            Expr::Call { callee, .. } => self.lender(*callee).is_some(),
            Expr::Conditional { .. } | Expr::Binary { .. } => self.picked_in_place(id).is_some(),
            _ => false,
        }
    }

    // ownership #2, ownership #3
    pub(super) fn picked_place(
        &mut self,
        id: ExprId,
        result: Option<Type>,
    ) -> Built<PointerValue<'ctx>> {
        let ty = result.unwrap_or_else(|| self.types.of(id));
        match self.tree.expr(id) {
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                let condition = self.boolean(*condition)?;
                self.either_place(
                    condition,
                    |generator| generator.side_place(*then, result.map(|_| ty)),
                    |generator| generator.side_place(*otherwise, result.map(|_| ty)),
                )
            }
            // ownership #3
            // A borrow that may be `null` is an address, or none.
            Expr::Binary { left, right, .. }
                if result.is_some() && matches!(self.types.of(*left), Type::Optional(_)) =>
            {
                let address = self.lent_or_null(*left, self.types.of(*left))?;
                let present = self.has_object(address)?;
                self.either_place(
                    present,
                    |_| Ok(address),
                    |generator| generator.side_place(*right, result.map(|_| ty)),
                )
            }
            Expr::Binary { left, right, .. } => {
                let left_ty = self.types.of(*left);
                let kept = self.side_place(*left, result.map(|_| left_ty))?;
                let value = self
                    .builder
                    .build_load(self.llvm_type(left_ty), kept, "left")?;
                let present = self.is_present(value, left_ty)?;
                self.either_place(
                    present,
                    |generator| generator.narrowed_place(kept, left_ty, ty),
                    |generator| generator.side_place(*right, result.map(|_| ty)),
                )
            }
            _ => unreachable!("only `? :` and `??` pick an object"),
        }
    }

    fn side_place(&mut self, id: ExprId, result: Option<Type>) -> Built<PointerValue<'ctx>> {
        match result {
            Some(result) => self.borrowed_place(id, result),
            None => {
                let (place, temporary) = self.object_place(id)?;
                debug_assert!(temporary.is_none(), "a side that lasts has no temporary");
                Ok(place)
            }
        }
    }

    fn either_place(
        &mut self,
        condition: IntValue<'ctx>,
        first: impl FnOnce(&mut Self) -> Built<PointerValue<'ctx>>,
        second: impl FnOnce(&mut Self) -> Built<PointerValue<'ctx>>,
    ) -> Built<PointerValue<'ctx>> {
        let function = self.function();
        let first_block = self.context.append_basic_block(function, "first");
        let second_block = self.context.append_basic_block(function, "second");
        let after = self.context.append_basic_block(function, "after");
        self.builder
            .build_conditional_branch(condition, first_block, second_block)?;

        self.builder.position_at_end(first_block);
        let first = first(self)?;
        let first_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(second_block);
        let second = second(self)?;
        let second_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let pointer = self.context.ptr_type(AddressSpace::default());
        let place = self.builder.build_phi(pointer, "place")?;
        place.add_incoming(&[(&first, first_end), (&second, second_end)]);
        Ok(place.as_basic_value().into_pointer_value())
    }

    pub(super) fn lender(&self, callee: ExprId) -> Option<FunctionId> {
        // ownership #6
        // objects #classes
        // objects #interfaces-with-methods
        let found = self.types.methods_called().get(&callee).copied();
        let function = found.or_else(|| self.names.function_called(callee))?;
        self.types.returns_place(function).then_some(function)
    }

    pub(super) fn borrowed_place(&mut self, id: ExprId, result: Type) -> Built<PointerValue<'ctx>> {
        if let Type::Optional(_) = result {
            return self.lent_or_null(id, result);
        }
        let ty = self.types.of(id);
        if ty == Type::Null {
            self.value(id)?;
            return Ok(self.null_place(result));
        }
        if matches!(
            self.tree.expr(id),
            Expr::Conditional { .. }
                | Expr::Binary {
                    op: BinaryOp::NullishOr,
                    ..
                }
        ) {
            return self.picked_place(id, Some(result));
        }
        if ty == result {
            return Ok(self.object_place(id)?.0);
        }
        let place = self.declared_place(id)?;
        let (place, _, _) = place.expect("the checker accepts only a place of the result type");
        Ok(place)
    }

    pub(super) fn is_kept(&self, id: ExprId) -> bool {
        match self.tree.expr(id) {
            Expr::Name(_) => self.constant_value(id).is_none(),
            Expr::Member { .. } if self.names.library_member(self.tree, id).is_some() => false,
            Expr::Member {
                object, optional, ..
            } => !optional && !self.stops_at_null(*object) && self.is_kept(*object),
            Expr::Postfix {
                op: PostfixOp::NonNull,
                operand,
            } => self.is_kept(*operand),
            _ => false,
        }
    }

    /// Where the value of an expression is kept and the type that place is
    /// declared with, for a variable, a field or an assignment to one. With
    /// it comes what the caller lets go of when it is done.
    pub(super) fn declared_place(&mut self, id: ExprId) -> Built<Option<Kept<'ctx>>> {
        match self.tree.expr(id) {
            // A part of the library, such as `process.argv`, is a value
            // that is made where it is read.
            Expr::Member { .. } if self.names.library_member(self.tree, id).is_some() => Ok(None),
            _ if self.is_lent_or_null(id) => {
                let declared = match self.tree.expr(id) {
                    Expr::Name(_) => self.variable_place(id).1,
                    _ => self.types.of(id),
                };
                let ty = self.types.of(id);
                let address = self.lent_address(id)?;
                // Shown to be an object, it is that object where it is.
                if !matches!(ty, Type::Optional(_)) {
                    return Ok(Some((address, ty, None)));
                }
                let value = self.lent_value(address, declared)?;
                let place = self.room(declared)?;
                self.builder.build_store(place, value)?;
                Ok(Some((place, declared, Some((place, declared)))))
            }
            Expr::Name(_) | Expr::This if self.constant_value(id).is_none() => {
                let (place, declared) = self.variable_place(id);
                Ok(Some((place, declared, None)))
            }
            Expr::Name(_) | Expr::Member { .. } if self.constant_value(id).is_some() => {
                if let Some((place, declared)) = self.constant_global_place(id) {
                    return Ok(Some((place, declared, None)));
                }
                Ok(None)
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } if !self.stops_at_null(*object) && self.types.methods_called().get(&id).is_none() => {
                let (place, temporary) = self.object_place(*object)?;
                let (field, declared) = self.field_place(place, self.types.of(*object), *name)?;
                Ok(Some((field, declared, temporary)))
            }
            // types #arrays-map-and-set
            Expr::Index {
                object,
                index,
                optional: false,
            } if !self.stops_at_null(*object) => {
                if matches!(self.types.of(*object), Type::Pointer(_)) {
                    let (place, element) = self.pointer_element_place(*object, *index)?;
                    return Ok(Some((place, element, None)));
                }
                Ok(Some(self.element_place(id, *object, *index)?))
            }
            Expr::Call { callee, args, .. } => {
                let Some(function) = self.lender(*callee) else {
                    return Ok(None);
                };
                let (receiver, args) = self.called_with(*callee, args);
                let place = self.called_on(function, &args, receiver)?;
                let place = place.expect("a borrowed result is a place");
                Ok(Some((place.into_pointer_value(), self.types.of(id), None)))
            }
            // The value is the one the target now holds, not a copy of it.
            Expr::Assign { op, target, value } => {
                self.assign(id, *op, *target, *value)?;
                let (place, declared) = self.place(*target)?;
                Ok(Some((place, declared, None)))
            }
            _ => Ok(None),
        }
    }

    /// Where the object an expression gives is kept. An object that has no
    /// place yet is put in one, and is returned for the caller to let go
    /// of when it is done.
    pub(super) fn object_place(
        &mut self,
        id: ExprId,
    ) -> Built<(PointerValue<'ctx>, Temporary<'ctx>)> {
        let ty = self.types.of(id);
        if let Some((place, declared, temporary)) = self.declared_place(id)? {
            return Ok((self.narrowed_place(place, declared, ty)?, temporary));
        }
        match self.tree.expr(id) {
            Expr::Postfix {
                op: PostfixOp::NonNull,
                operand,
            } if self.is_lent_or_null(*operand)
                && matches!(self.types.of(*operand), Type::Optional(_)) =>
            {
                let address = self.lent_address(*operand)?;
                let present = self.has_object(address)?;
                self.guard_present(present, self.tree.expr_span(id))?;
                Ok((address, None))
            }
            Expr::Postfix {
                op: PostfixOp::NonNull,
                operand,
            } => {
                let (place, temporary) = self.object_place(*operand)?;
                Ok((self.non_null_place(id, *operand, place)?, temporary))
            }
            Expr::Conditional { .. } | Expr::Binary { .. }
                if self.picked_in_place(id).is_some() =>
            {
                Ok((self.picked_place(id, None)?, None))
            }
            _ => {
                let value = self.value(id)?;
                let place = self.room(ty)?;
                self.builder.build_store(place, value)?;
                Ok((place, Some((place, ty))))
            }
        }
    }

    pub(super) fn release_temporary(&mut self, temporary: Temporary<'ctx>) -> Built<()> {
        let Some((place, ty)) = temporary else {
            return Ok(());
        };
        let held = self.builder.build_load(self.llvm_type(ty), place, "held")?;
        self.end(held, ty)
    }

    /// Lends a function the object of the argument `id`: gives the place
    /// the function is to use, and what to do with it after the call.
    ///
    /// A parameter of a wider type, one that takes `null` or other
    /// objects as well, is lent a place of that type. The object is moved
    /// there for the call and back after it, and nothing else can reach
    /// it in between.
    pub(super) fn lend(&mut self, id: ExprId) -> Built<(PointerValue<'ctx>, Lent<'ctx>)> {
        self.handed_on(id)?;
        let (ty, wider) = (self.types.of(id), self.types.used_as(id));
        let moved = None;
        // A result can borrow from what the call is passed, and outlast
        // the function that makes the call.
        if ty == Type::Null {
            self.value(id)?;
            let temporary = None;
            return Ok((self.null_place(wider), Lent { temporary, moved }));
        }
        // types #a-part-of-an-array-is-a-view
        // A view is a value of its own, with nothing to give back.
        if let Type::View(..) = wider {
            let view = self.value(id)?;
            let place = self.room(wider)?;
            self.builder.build_store(place, view)?;
            let temporary = None;
            return Ok((place, Lent { temporary, moved }));
        }
        if ty != wider && (!self.has_place(id) || self.is_module_const_place(id)) {
            let value = self.value(id)?;
            let place = self.room(wider)?;
            self.builder.build_store(place, value)?;
            let temporary = Some((place, wider));
            return Ok((place, Lent { temporary, moved }));
        }
        let (kept, temporary) = self.object_place(id)?;
        if ty == wider {
            return Ok((kept, Lent { temporary, moved }));
        }
        let object = self.builder.build_load(self.llvm_type(ty), kept, "lent")?;
        let object = self.widen(object, ty, wider)?;
        let place = self.room(wider)?;
        self.builder.build_store(place, object)?;
        let moved = Some(Moved {
            place,
            wider,
            kept,
            ty,
        });
        Ok((place, Lent { temporary, moved }))
    }

    fn is_module_const_place(&self, mut id: ExprId) -> bool {
        loop {
            if self.constant_value(id).is_some() {
                return true;
            }
            match self.tree.expr(id) {
                Expr::Member { object, .. } | Expr::Index { object, .. } => id = *object,
                Expr::Postfix {
                    op: PostfixOp::NonNull,
                    operand,
                } => id = *operand,
                _ => return false,
            }
        }
    }

    pub(super) fn take_back_later(&mut self, lent: Lent<'ctx>) -> Built<()> {
        match (lent.temporary, &lent.moved) {
            (Some((place, ty)), None) => self.own_once_made(place, ty),
            _ => self.take_back(lent),
        }
    }

    // concurrency #tasks-cannot-outlive-their-owner
    pub(super) fn hold_lent(&mut self, lent: &Lent<'ctx>) {
        if let Some((place, ty)) = lent.temporary {
            self.hold_kept(place, ty);
        }
    }

    pub(super) fn take_back(&mut self, lent: Lent<'ctx>) -> Built<()> {
        if let Some(moved) = lent.moved {
            let wider = self.llvm_type(moved.wider);
            let object = self.builder.build_load(wider, moved.place, "back")?;
            if self.is_boxed_optional(moved.wider) {
                let unboxed = self.narrowed(object, moved.wider, moved.ty)?;
                self.retain(unboxed, moved.ty)?;
                self.builder.build_store(moved.kept, unboxed)?;
                self.release(object, moved.wider)?;
            } else {
                let object = self.narrowed(object, moved.wider, moved.ty)?;
                self.builder.build_store(moved.kept, object)?;
            }
        }
        self.release_temporary(lent.temporary)
    }

    /// Ends the loan of an argument that the function keeps: an object
    /// made for the call is the function's to clean up, and the caller
    /// only stops holding it.
    pub(super) fn hand_over(&mut self, lent: Lent<'ctx>) -> Built<()> {
        if let Some(moved) = lent.moved {
            let wider = self.llvm_type(moved.wider);
            let object = self.builder.build_load(wider, moved.place, "back")?;
            if self.is_boxed_optional(moved.wider) {
                self.release(object, moved.wider)?;
            } else {
                let object = self.narrowed(object, moved.wider, moved.ty)?;
                self.builder.build_store(moved.kept, object)?;
            }
        }
        let Some((place, ty)) = lent.temporary else {
            return Ok(());
        };
        let held = self.builder.build_load(self.llvm_type(ty), place, "held")?;
        self.release(held, ty)
    }

    pub(super) fn variable_place(&self, id: ExprId) -> (PointerValue<'ctx>, Type) {
        let Some(Definition::Variable(variable)) = self.names.definition(id) else {
            unreachable!("the checker accepts only a variable here");
        };
        (self.variables[&variable], self.types.variable(variable))
    }

    pub(super) fn place(&mut self, id: ExprId) -> Built<(PointerValue<'ctx>, Type)> {
        if let Expr::Index { object, index, .. } = self.tree.expr(id) {
            if matches!(self.types.of(*object), Type::Pointer(_)) {
                return self.pointer_element_place(*object, *index);
            }
            let (place, element, _) = self.element_place(id, *object, *index)?;
            return Ok((place, element));
        }
        let Expr::Member { object, name, .. } = self.tree.expr(id) else {
            if let Some((place, ty)) = self.constant_global_place(id) {
                return Ok((place, ty));
            }
            return Ok(self.variable_place(id));
        };
        let (place, _) = self.object_place(*object)?;
        self.field_place(place, self.types.of(*object), *name)
    }

    pub(super) fn field_place(
        &self,
        place: PointerValue<'ctx>,
        ty: Type,
        name: Name,
    ) -> Built<(PointerValue<'ctx>, Type)> {
        // types #union-types
        if let Type::Union(_) = ty {
            return self.field_place_in_union(place, ty, name);
        }
        if let Type::Object(interface) = ty
            && self.types.is_interface(interface)
        {
            return self.interface_field_place(place, interface, name);
        }
        let (object_type, index, field_ty) = self.field(ty, name);
        let field = self
            .builder
            .build_struct_gep(object_type, place, index, "field")?;
        Ok((field, field_ty))
    }

    /// Writes `id`, which is `object.name`: the value of the field, held
    /// by the caller.
    pub(super) fn member(
        &mut self,
        id: ExprId,
        object: ExprId,
        name: Name,
    ) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.of(id);
        let (place, temporary) = self.object_place(object)?;
        let (field, declared) = self.field_place(place, self.types.of(object), name)?;
        let held = self
            .builder
            .build_load(self.llvm_type(declared), field, "value")?;
        if let Type::Object(obj) = self.types.of(object)
            && self.types.layout(obj).packed
            && let Some(instruction) = held.as_instruction_value()
        {
            let _ = instruction.set_alignment(1);
        }
        let value = self.narrowed(held, declared, ty)?;
        let takes = matches!(ty, Type::Promise(_))
            || matches!(declared, Type::Optional(opt) if matches!(self.types.inner(opt), Type::Promise(_)));
        if takes {
            if let Some(nothing) = self.nothing_held(declared)? {
                self.builder.build_store(field, nothing)?;
            }
        } else {
            self.retain(value, ty)?;
        }
        self.release_temporary(temporary)?;
        Ok(value)
    }

    // objects #printing
    pub(super) fn log_object(
        &mut self,
        stream: IntValue<'ctx>,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        let call = self
            .builder
            .build_call(self.runtime.shown_new, &[], "shown")?;
        let shown = call
            .try_as_basic_value()
            .expect_basic("`jolt_shown_new` returns what is shown")
            .into_pointer_value();
        self.show(shown, value, ty)?;
        let print = self.runtime.console_log_shown;
        self.builder
            .build_call(print, &[stream.into(), shown.into()], "")?;
        Ok(())
    }

    pub(super) fn show(
        &mut self,
        shown: PointerValue<'ctx>,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        let tell = |generator: &Self, function| {
            generator
                .builder
                .build_call(function, &[shown.into()], "")
                .map(|_| ())
        };
        match ty {
            Type::Object(object) if self.types.is_map(object).is_some() => {
                self.show_collection(shown, value, object)
            }
            Type::Object(object) if self.types.is_interface(object) => {
                self.show_interface_value(shown, value)
            }
            Type::Object(object) if self.types.is_recursive(object) => {
                let place = self.room(ty)?;
                self.builder.build_store(place, value)?;
                self.builder.build_call(
                    self.recursive_shows[&object],
                    &[shown.into(), place.into()],
                    "",
                )?;
                Ok(())
            }
            Type::Object(object) if self.types.is_tuple(object) => {
                tell(self, self.runtime.shown_open_array)?;
                let fields = self.types.fields(object).to_vec();
                let struct_val = value.into_struct_value();
                for (index, field) in fields.into_iter().enumerate() {
                    let inside =
                        self.builder
                            .build_extract_value(struct_val, index as u32, "inside")?;
                    self.show(shown, inside, field.ty)?;
                }
                tell(self, self.runtime.shown_close)
            }
            Type::Object(object) => self.show_object_fields(shown, value, object),
            Type::Optional(_) => self.by_presence(
                value,
                ty,
                |generator, inside, inner| generator.show(shown, inside, inner),
                |generator| tell(generator, generator.runtime.shown_add_null),
            ),
            Type::Null => tell(self, self.runtime.shown_add_null),
            Type::Array(_) => {
                tell(self, self.runtime.shown_open_array)?;
                self.show_elements(value, ty, |generator, inside, element| {
                    generator.show(shown, inside, element)
                })?;
                tell(self, self.runtime.shown_close)
            }
            Type::FixedArray(fixed) => {
                tell(self, self.runtime.shown_open_array)?;
                self.show_fixed_elements(value, fixed, |generator, inside, element| {
                    generator.show(shown, inside, element)
                })?;
                tell(self, self.runtime.shown_close)
            }
            Type::View(..) => {
                tell(self, self.runtime.shown_open_array)?;
                self.show_viewed(value, ty, |generator, inside, element| {
                    generator.show(shown, inside, element)
                })?;
                tell(self, self.runtime.shown_close)
            }
            // errors #returning-a-result
            Type::Union(_) if self.types.outcome(ty).is_some() => {
                let outcome = self.types.outcome(ty);
                let outcome = outcome.expect("the arm is for a `Result`");
                self.write_union(value, ty, |generator, inside, side| {
                    generator.show_outcome(shown, inside, side, outcome)
                })
            }
            Type::Union(_) => self.write_union(value, ty, |generator, inside, member| {
                generator.show(shown, inside, member)
            }),
            _ => self.write(self.runtime.shown_add, &[shown.into()], value, ty),
        }
    }

    fn named(
        &mut self,
        shown: PointerValue<'ctx>,
        text: &str,
    ) -> Built<[BasicMetadataValueEnum<'ctx>; 3]> {
        let name = self.string_constant(text)?;
        let [start, length] = self.string_parts(name)?;
        Ok([shown.into(), start, length])
    }

    fn show_outcome(
        &mut self,
        shown: PointerValue<'ctx>,
        inside: BasicValueEnum<'ctx>,
        side: Type,
        outcome: Outcome,
    ) -> Built<()> {
        let (word, field) = if side == outcome.ok {
            ("Ok", "value")
        } else {
            ("Err", "error")
        };
        let named = self.named(shown, word)?;
        self.builder
            .build_call(self.runtime.shown_open_call, &named, "")?;
        let Type::Object(object) = side else {
            unreachable!("a `Result` is made of two object types");
        };
        let field = self.tree.result_field(field);
        let fields = self.types.fields(object).to_vec();
        if let Some(index) = fields.iter().position(|known| known.name == field) {
            let held = self.builder.build_extract_value(
                inside.into_struct_value(),
                index as u32,
                "held",
            )?;
            self.show(shown, held, fields[index].ty)?;
        }
        self.builder
            .build_call(self.runtime.shown_close, &[shown.into()], "")?;
        Ok(())
    }

    fn show_collection(
        &mut self,
        shown: PointerValue<'ctx>,
        value: BasicValueEnum<'ctx>,
        object: Object,
    ) -> Built<()> {
        let is_map = self.types.is_map(object) == Some(true);
        let fields = self.types.fields(object).to_vec();
        let named = self.named(shown, if is_map { "Map" } else { "Set" })?;
        self.builder
            .build_call(self.runtime.shown_open_collection, &named, "")?;
        let held = self
            .builder
            .build_extract_value(value.into_struct_value(), 0, "held")?;
        if is_map {
            let kept = self
                .builder
                .build_extract_value(value.into_struct_value(), 1, "kept")?;
            let (_, kept_type) = self.element(fields[1].ty);
            let kept_llvm = self.llvm_type(kept_type);
            let values = self.array_call(self.runtime.array_elements, &[kept])?;
            let size = self.size_type;
            let at = self.room_of(size)?;
            self.builder.build_store(at, size.const_zero())?;
            self.show_elements(held, fields[0].ty, |generator, key, key_type| {
                generator.show(shown, key, key_type)?;
                let arrow = generator.runtime.shown_arrow;
                generator.builder.build_call(arrow, &[shown.into()], "")?;
                let index = generator.builder.build_load(size, at, "index")?;
                // SAFETY: a `Map` keeps as many values as keys.
                let place = unsafe {
                    generator.builder.build_gep(
                        kept_llvm,
                        values.into_pointer_value(),
                        &[index.into_int_value()],
                        "place",
                    )?
                };
                let kept = generator.builder.build_load(kept_llvm, place, "kept")?;
                generator.show(shown, kept, kept_type)?;
                let next = generator.builder.build_int_add(
                    index.into_int_value(),
                    size.const_int(1, false),
                    "next",
                )?;
                generator.builder.build_store(at, next)?;
                Ok(())
            })?;
        } else {
            self.show_elements(held, fields[0].ty, |generator, inside, element| {
                generator.show(shown, inside, element)
            })?;
        }
        self.builder
            .build_call(self.runtime.shown_close, &[shown.into()], "")?;
        Ok(())
    }

    pub(super) fn show_object_fields(
        &mut self,
        shown: PointerValue<'ctx>,
        value: BasicValueEnum<'ctx>,
        object: Object,
    ) -> Built<()> {
        let fields = self.types.fields(object).to_vec();
        if let Some(name) = self.types.class_name(object) {
            let named = self.named(shown, self.tree.text(name))?;
            self.builder
                .build_call(self.runtime.shown_class, &named, "")?;
        }
        self.builder
            .build_call(self.runtime.shown_open, &[shown.into()], "")?;
        for (index, field) in fields.into_iter().enumerate() {
            let named = self.named(shown, self.tree.text(field.name))?;
            self.builder
                .build_call(self.runtime.shown_field, &named, "")?;
            let struct_val = value.into_struct_value();
            let inside = self
                .builder
                .build_extract_value(struct_val, index as u32, "inside")?;
            self.show(shown, inside, field.ty)?;
        }
        self.builder
            .build_call(self.runtime.shown_close, &[shown.into()], "")?;
        Ok(())
    }

    // objects #equality
    pub(super) fn objects_equal(
        &mut self,
        object: Object,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        if self.types.is_recursive(object) {
            let ty = Type::Object(object);
            let left_place = self.room(ty)?;
            let right_place = self.room(ty)?;
            self.builder.build_store(left_place, left)?;
            self.builder.build_store(right_place, right)?;
            let call = self.builder.build_call(
                self.recursive_eqs[&object],
                &[left_place.into(), right_place.into()],
                "eq",
            )?;
            return Ok(call
                .try_as_basic_value()
                .expect_basic("recursive eq returns i1")
                .into_int_value());
        }
        self.objects_equal_fields(object, left, right)
    }

    pub(super) fn objects_equal_fields(
        &mut self,
        object: Object,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let (left, right) = (left.into_struct_value(), right.into_struct_value());
        let mut all = self.context.bool_type().const_all_ones();
        let fields = self.types.fields(object).to_vec();
        for (index, field) in fields.into_iter().enumerate() {
            let index = index as u32;
            let left = self.builder.build_extract_value(left, index, "left")?;
            let right = self.builder.build_extract_value(right, index, "right")?;
            let same = self.equal(field.ty, left, right, true)?;
            all = self.builder.build_and(all, same, "all")?;
        }
        Ok(all)
    }
}
