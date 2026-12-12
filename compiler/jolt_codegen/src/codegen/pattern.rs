//! LLVM code for destructuring patterns in variable declarations and `for...of`
//! loops.
// objects #objects

use inkwell::IntPredicate;
use inkwell::values::{BasicValueEnum, PointerValue};

use jolt_sema::names::VariableId;
use jolt_sema::types::Type;
use jolt_syntax::syntax::{ExprId, Pattern, PatternId};

use super::bug::Bug;
use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn destructured_declarator(
        &mut self,
        pattern: PatternId,
        init: ExprId,
    ) -> Built<()> {
        let source_ty = self.types.used_as(init);
        if self.pattern_has_borrow(pattern) {
            let (place, temporary) = self.object_place(init)?;
            debug_assert!(
                temporary.is_none(),
                "a destructured borrow is declared from a place"
            );
            return self.bind_pattern_from_place(pattern, place, source_ty);
        }
        let value = self.value(init)?;
        self.bind_pattern_from_value(pattern, value, source_ty)
    }

    fn pattern_has_borrow(&self, pattern: PatternId) -> bool {
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This => false,
            Pattern::Name(_) => self
                .names
                .binding(pattern)
                .is_some_and(|var| self.ownership.borrows(var)),
            Pattern::Object { fields, rest } => {
                if rest.is_some() {
                    return false;
                }
                fields.iter().any(|field| {
                    if field.default.is_some() {
                        return false;
                    }
                    match field.value {
                        Some(sub) => self.pattern_has_borrow(sub),
                        None => self
                            .names
                            .name_binding(pattern, field.key)
                            .is_some_and(|var| self.ownership.borrows(var)),
                    }
                })
            }
            Pattern::Array { elements, rest } => {
                if rest.is_some() {
                    return false;
                }
                elements
                    .iter()
                    .flatten()
                    .any(|elem| elem.default.is_none() && self.pattern_has_borrow(elem.pattern))
            }
        }
    }

    fn bind_variable_owned(
        &mut self,
        variable: VariableId,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        let place = self.room(ty)?;
        self.builder.build_store(place, value)?;
        self.variables.insert(variable, place);
        self.own(place, ty);
        self.arm(place, ty)
    }

    fn apply_optional_default(
        &mut self,
        value: BasicValueEnum<'ctx>,
        ty: Type,
        default_expr: ExprId,
    ) -> Built<(BasicValueEnum<'ctx>, Type)> {
        let Type::Optional(optional) = ty else {
            unreachable!("the checker accepts a field default only on an optional field");
        };
        let inner_ty = self.types.inner(optional);
        let present = self.is_present(value, ty)?;
        let function = self.function();
        let kept_block = self.context.append_basic_block(function, "pattern.kept");
        let default_block = self.context.append_basic_block(function, "pattern.default");
        let after = self.context.append_basic_block(function, "pattern.after");
        self.builder
            .build_conditional_branch(present, kept_block, default_block)?;

        self.builder.position_at_end(kept_block);
        let unwrapped = self.unwrapped(value, ty)?;
        let kept_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(default_block);
        let fallback = self.value(default_expr)?;
        let default_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self
            .builder
            .build_phi(self.llvm_type(inner_ty), "pattern.value")?;
        result.add_incoming(&[(&unwrapped, kept_end), (&fallback, default_end)]);
        Ok((result.as_basic_value(), inner_ty))
    }

    fn array_element_with_default(
        &mut self,
        first_ptr: PointerValue<'ctx>,
        length: inkwell::values::IntValue<'ctx>,
        index: u64,
        elem_ty: Type,
        default_expr: ExprId,
    ) -> Built<(BasicValueEnum<'ctx>, Type)> {
        let size = self.size_type;
        let idx_val = size.const_int(index, false);
        let in_bounds =
            self.builder
                .build_int_compare(IntPredicate::ULT, idx_val, length, "in_array")?;
        let function = self.function();
        let load_block = self.context.append_basic_block(function, "pattern.load");
        let default_block = self.context.append_basic_block(function, "pattern.default");
        let after = self.context.append_basic_block(function, "pattern.after");
        self.builder
            .build_conditional_branch(in_bounds, load_block, default_block)?;

        self.builder.position_at_end(load_block);
        let elem_llvm = self.llvm_type(elem_ty);
        // SAFETY: `in_bounds` verified `index < length`.
        let elem_ptr = unsafe {
            self.builder
                .build_gep(elem_llvm, first_ptr, &[idx_val], "element")?
        };
        let held = self.builder.build_load(elem_llvm, elem_ptr, "held")?;
        self.retain(held, elem_ty)?;
        let (kept_val, bound_ty, kept_end) = if let Type::Optional(optional) = elem_ty {
            let present = self.is_present(held, elem_ty)?;
            let unwrap_block = self.context.append_basic_block(function, "pattern.some");
            self.builder
                .build_conditional_branch(present, unwrap_block, default_block)?;
            self.builder.position_at_end(unwrap_block);
            let inner = self.unwrapped(held, elem_ty)?;
            let end = self.builder.get_insert_block().expect("inside a function");
            self.builder.build_unconditional_branch(after)?;
            (inner, self.types.inner(optional), end)
        } else {
            let end = self.builder.get_insert_block().expect("inside a function");
            self.builder.build_unconditional_branch(after)?;
            (held, elem_ty, end)
        };

        self.builder.position_at_end(default_block);
        let fallback = self.value(default_expr)?;
        let default_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self
            .builder
            .build_phi(self.llvm_type(bound_ty), "pattern.elem")?;
        result.add_incoming(&[(&kept_val, kept_end), (&fallback, default_end)]);
        Ok((result.as_basic_value(), bound_ty))
    }

    pub(super) fn bind_pattern_from_value(
        &mut self,
        pattern: PatternId,
        value: BasicValueEnum<'ctx>,
        source_ty: Type,
    ) -> Built<()> {
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This => Ok(()),
            Pattern::Name(_) => {
                let variable = self
                    .names
                    .binding(pattern)
                    .expect("the checker binds every name pattern");
                let var_ty = self.types.variable(variable);
                self.bind_variable_owned(variable, value, var_ty)
            }
            Pattern::Object { fields, rest } => {
                let Type::Object(object) = source_ty else {
                    unreachable!("the checker accepts only an object for an object pattern");
                };
                let struct_val = value.into_struct_value();
                let all_fields = self.types.fields(object).to_vec();
                for field in fields {
                    let src_idx = all_fields
                        .iter()
                        .position(|known| known.name == field.key.symbol)
                        .expect("the checker accepts only fields of the object");
                    let src_ty = all_fields[src_idx].ty;
                    let extracted =
                        self.builder
                            .build_extract_value(struct_val, src_idx as u32, "field")?;
                    let (bound_val, bound_ty) = match field.default {
                        Some(default_expr) => {
                            self.apply_optional_default(extracted, src_ty, default_expr)?
                        }
                        None => (extracted, src_ty),
                    };
                    match field.value {
                        Some(sub) => self.bind_pattern_from_value(sub, bound_val, bound_ty)?,
                        None => {
                            let variable = self
                                .names
                                .name_binding(pattern, field.key)
                                .expect("the resolver binds every shorthand field");
                            self.bind_variable_owned(variable, bound_val, bound_ty)?;
                        }
                    }
                }
                if let Some(rest_name) = rest {
                    let rest_var = self
                        .names
                        .name_binding(pattern, *rest_name)
                        .expect("the resolver binds every rest name");
                    let rest_ty = self.types.variable(rest_var);
                    let Type::Object(rest_obj) = rest_ty else {
                        unreachable!("the checker gives a rest binding an object type");
                    };
                    let mut rest_val = self.object_type(rest_obj).get_undef();
                    let rest_fields = self.types.fields(rest_obj).to_vec();
                    for (src_idx, src_field) in all_fields.iter().enumerate() {
                        if fields.iter().any(|f| f.key.symbol == src_field.name) {
                            continue;
                        }
                        let dst_idx = rest_fields
                            .iter()
                            .position(|known| known.name == src_field.name)
                            .expect("every remaining field is in the rest object");
                        let extracted =
                            self.builder
                                .build_extract_value(struct_val, src_idx as u32, "rest")?;
                        let inserted = self.builder.build_insert_value(
                            rest_val,
                            extracted,
                            dst_idx as u32,
                            "rest",
                        )?;
                        rest_val = inserted.into_struct_value();
                    }
                    self.bind_variable_owned(rest_var, rest_val.into(), rest_ty)?;
                } else {
                    for (src_idx, src_field) in all_fields.iter().enumerate() {
                        if fields.iter().any(|f| f.key.symbol == src_field.name) {
                            continue;
                        }
                        if self.is_held(src_field.ty) {
                            let unused = self.builder.build_extract_value(
                                struct_val,
                                src_idx as u32,
                                "unused",
                            )?;
                            self.release(unused, src_field.ty)?;
                        }
                    }
                }
                Ok(())
            }
            Pattern::Array { elements, rest } => {
                if let Type::Object(tuple) = source_ty {
                    let struct_val = value.into_struct_value();
                    let all_fields = self.types.fields(tuple).to_vec();
                    for (index, maybe_elem) in elements.iter().enumerate() {
                        let field_ty = all_fields[index].ty;
                        let extracted =
                            self.builder
                                .build_extract_value(struct_val, index as u32, "slot")?;
                        let Some(elem) = maybe_elem else {
                            if self.is_held(field_ty) {
                                self.release(extracted, field_ty)?;
                            }
                            continue;
                        };
                        let (bound_val, bound_ty) = match elem.default {
                            Some(default_expr) => {
                                self.apply_optional_default(extracted, field_ty, default_expr)?
                            }
                            None => (extracted, field_ty),
                        };
                        self.bind_pattern_from_value(elem.pattern, bound_val, bound_ty)?;
                    }
                    if let Some(rest_pattern) = rest {
                        let rest_ty = self.rest_tuple_type(*rest_pattern);
                        let Type::Object(rest_obj) = rest_ty else {
                            unreachable!("the checker gives a tuple rest a tuple type");
                        };
                        let mut rest_val = self.object_type(rest_obj).get_undef();
                        for (dst_idx, src_idx) in (elements.len()..all_fields.len()).enumerate() {
                            let extracted = self.builder.build_extract_value(
                                struct_val,
                                src_idx as u32,
                                "rest",
                            )?;
                            let inserted = self.builder.build_insert_value(
                                rest_val,
                                extracted,
                                dst_idx as u32,
                                "rest",
                            )?;
                            rest_val = inserted.into_struct_value();
                        }
                        self.bind_pattern_from_value(*rest_pattern, rest_val.into(), rest_ty)?;
                    } else {
                        for (src_idx, src_field) in
                            all_fields.iter().enumerate().skip(elements.len())
                        {
                            if self.is_held(src_field.ty) {
                                let unused = self.builder.build_extract_value(
                                    struct_val,
                                    src_idx as u32,
                                    "unused",
                                )?;
                                self.release(unused, src_field.ty)?;
                            }
                        }
                    }
                    return Ok(());
                }
                let (_, elem_ty) = self.element(source_ty);
                let (first_ptr, length) = self.run_of(value, source_ty)?;
                let elem_llvm = self.llvm_type(elem_ty);
                let size = self.size_type;
                let so_far = self.held_so_far();
                self.hold(value, source_ty);
                for (index, maybe_elem) in elements.iter().enumerate() {
                    let Some(elem) = maybe_elem else {
                        continue;
                    };
                    let (bound_val, bound_ty) = match elem.default {
                        Some(default_expr) => self.array_element_with_default(
                            first_ptr,
                            length,
                            index as u64,
                            elem_ty,
                            default_expr,
                        )?,
                        None => {
                            let idx_val = size.const_int(index as u64, false);
                            let in_bounds = self.builder.build_int_compare(
                                IntPredicate::ULT,
                                idx_val,
                                length,
                                "in_array",
                            )?;
                            self.guard(
                                in_bounds,
                                Bug::IndexOutOfRange,
                                self.tree.pattern_span(elem.pattern),
                                "the array has no element with this number",
                            )?;
                            // SAFETY: `self.guard` ensured `index < length`.
                            let elem_ptr = unsafe {
                                self.builder.build_gep(
                                    elem_llvm,
                                    first_ptr,
                                    &[idx_val],
                                    "element",
                                )?
                            };
                            let held = self.builder.build_load(elem_llvm, elem_ptr, "held")?;
                            self.retain(held, elem_ty)?;
                            (held, elem_ty)
                        }
                    };
                    self.bind_pattern_from_value(elem.pattern, bound_val, bound_ty)?;
                }
                if let Some(rest_pattern) = rest {
                    let rest_ty = self.rest_array_type(*rest_pattern, source_ty);
                    let rest_val = self.slice_rest_array(
                        first_ptr,
                        length,
                        elements.len() as u64,
                        elem_ty,
                        rest_ty,
                    )?;
                    self.bind_pattern_from_value(*rest_pattern, rest_val, rest_ty)?;
                }
                self.used(so_far);
                self.release(value, source_ty)
            }
        }
    }

    pub(super) fn bind_pattern_from_place(
        &mut self,
        pattern: PatternId,
        place: PointerValue<'ctx>,
        source_ty: Type,
    ) -> Built<()> {
        match self.tree.pattern(pattern) {
            Pattern::Error | Pattern::This => Ok(()),
            Pattern::Name(_) => {
                let variable = self
                    .names
                    .binding(pattern)
                    .expect("the checker binds every name pattern");
                if self.ownership.borrows(variable) {
                    self.variables.insert(variable, place);
                    return Ok(());
                }
                let llvm = self.llvm_type(source_ty);
                let value = self.builder.build_load(llvm, place, "value")?;
                self.retain(value, source_ty)?;
                self.bind_variable_owned(variable, value, source_ty)
            }
            Pattern::Object { fields, rest: None } => {
                let Type::Object(object) = source_ty else {
                    unreachable!("the checker accepts only an object for an object pattern");
                };
                let struct_type = self.object_type(object);
                let all_fields = self.types.fields(object).to_vec();
                for field in fields {
                    let src_idx = all_fields
                        .iter()
                        .position(|known| known.name == field.key.symbol)
                        .expect("the checker accepts only fields of the object");
                    let field_ty = all_fields[src_idx].ty;
                    let slot = self.builder.build_struct_gep(
                        struct_type,
                        place,
                        src_idx as u32,
                        "field",
                    )?;
                    if let Some(default_expr) = field.default {
                        let held =
                            self.builder
                                .build_load(self.llvm_type(field_ty), slot, "held")?;
                        self.retain(held, field_ty)?;
                        let (bound_val, bound_ty) =
                            self.apply_optional_default(held, field_ty, default_expr)?;
                        match field.value {
                            Some(sub) => self.bind_pattern_from_value(sub, bound_val, bound_ty)?,
                            None => {
                                let variable = self
                                    .names
                                    .name_binding(pattern, field.key)
                                    .expect("the resolver binds every shorthand field");
                                self.bind_variable_owned(variable, bound_val, bound_ty)?;
                            }
                        }
                    } else {
                        match field.value {
                            Some(sub) => self.bind_pattern_from_place(sub, slot, field_ty)?,
                            None => {
                                let variable = self
                                    .names
                                    .name_binding(pattern, field.key)
                                    .expect("the resolver binds every shorthand field");
                                if self.ownership.borrows(variable) {
                                    self.variables.insert(variable, slot);
                                } else {
                                    let held = self.builder.build_load(
                                        self.llvm_type(field_ty),
                                        slot,
                                        "held",
                                    )?;
                                    self.retain(held, field_ty)?;
                                    self.bind_variable_owned(variable, held, field_ty)?;
                                }
                            }
                        }
                    }
                }
                Ok(())
            }
            Pattern::Object { rest: Some(_), .. } => {
                let llvm = self.llvm_type(source_ty);
                let value = self.builder.build_load(llvm, place, "value")?;
                self.retain(value, source_ty)?;
                self.bind_pattern_from_value(pattern, value, source_ty)
            }
            Pattern::Array {
                elements,
                rest: None,
            } => {
                if let Type::Object(tuple) = source_ty {
                    let struct_type = self.object_type(tuple);
                    let all_fields = self.types.fields(tuple).to_vec();
                    for (index, maybe_elem) in elements.iter().enumerate() {
                        let Some(elem) = maybe_elem else {
                            continue;
                        };
                        let field_ty = all_fields[index].ty;
                        let slot = self.builder.build_struct_gep(
                            struct_type,
                            place,
                            index as u32,
                            "slot",
                        )?;
                        if let Some(default_expr) = elem.default {
                            let held =
                                self.builder
                                    .build_load(self.llvm_type(field_ty), slot, "held")?;
                            self.retain(held, field_ty)?;
                            let (bound_val, bound_ty) =
                                self.apply_optional_default(held, field_ty, default_expr)?;
                            self.bind_pattern_from_value(elem.pattern, bound_val, bound_ty)?;
                        } else {
                            self.bind_pattern_from_place(elem.pattern, slot, field_ty)?;
                        }
                    }
                    return Ok(());
                }
                let (_, elem_ty) = self.element(source_ty);
                let llvm = self.llvm_type(source_ty);
                let arr_val = self.builder.build_load(llvm, place, "array")?;
                let (first_ptr, length) = self.run_of(arr_val, source_ty)?;
                let elem_llvm = self.llvm_type(elem_ty);
                let size = self.size_type;
                for (index, maybe_elem) in elements.iter().enumerate() {
                    let Some(elem) = maybe_elem else {
                        continue;
                    };
                    if let Some(default_expr) = elem.default {
                        let (bound_val, bound_ty) = self.array_element_with_default(
                            first_ptr,
                            length,
                            index as u64,
                            elem_ty,
                            default_expr,
                        )?;
                        self.bind_pattern_from_value(elem.pattern, bound_val, bound_ty)?;
                    } else {
                        let idx_val = size.const_int(index as u64, false);
                        let in_bounds = self.builder.build_int_compare(
                            IntPredicate::ULT,
                            idx_val,
                            length,
                            "in_array",
                        )?;
                        self.guard(
                            in_bounds,
                            Bug::IndexOutOfRange,
                            self.tree.pattern_span(elem.pattern),
                            "the array has no element with this number",
                        )?;
                        // SAFETY: `self.guard` ensured `index < length`.
                        let elem_ptr = unsafe {
                            self.builder
                                .build_gep(elem_llvm, first_ptr, &[idx_val], "element")?
                        };
                        self.bind_pattern_from_place(elem.pattern, elem_ptr, elem_ty)?;
                    }
                }
                Ok(())
            }
            Pattern::Array { rest: Some(_), .. } => {
                let llvm = self.llvm_type(source_ty);
                let value = self.builder.build_load(llvm, place, "value")?;
                self.retain(value, source_ty)?;
                self.bind_pattern_from_value(pattern, value, source_ty)
            }
        }
    }

    fn rest_tuple_type(&self, rest_pattern: PatternId) -> Type {
        self.names
            .binding(rest_pattern)
            .map(|var| self.types.variable(var))
            .expect("the checker binds the tuple rest pattern")
    }

    fn rest_array_type(&self, rest_pattern: PatternId, source_ty: Type) -> Type {
        if let Some(var) = self.names.binding(rest_pattern) {
            return self.types.variable(var);
        }
        let (array, _) = self.element(source_ty);
        Type::Array(array)
    }

    fn slice_rest_array(
        &mut self,
        first_ptr: PointerValue<'ctx>,
        length: inkwell::values::IntValue<'ctx>,
        start: u64,
        elem_ty: Type,
        rest_ty: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let size = self.size_type;
        let rest_place = self.room_of(pointer)?;
        self.builder.build_store(rest_place, pointer.const_null())?;
        let at = self.room_of(size)?;
        self.builder.build_store(at, size.const_int(start, false))?;
        let function = self.function();
        let test = self.context.append_basic_block(function, "rest.test");
        let body = self.context.append_basic_block(function, "rest.elem");
        let end = self.context.append_basic_block(function, "rest.end");
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(test);
        let index = self.builder.build_load(size, at, "index")?.into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, index, length, "more")?;
        self.builder.build_conditional_branch(more, body, end)?;

        self.builder.position_at_end(body);
        let elem_llvm = self.llvm_type(elem_ty);
        // SAFETY: `index < length` by the loop condition.
        let elem_ptr = unsafe {
            self.builder
                .build_gep(elem_llvm, first_ptr, &[index], "element")?
        };
        let held = self.builder.build_load(elem_llvm, elem_ptr, "held")?;
        self.retain(held, elem_ty)?;
        self.push(rest_place, rest_ty, held)?;
        let next = self
            .builder
            .build_int_add(index, size.const_int(1, false), "next")?;
        self.builder.build_store(at, next)?;
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(end);
        self.builder.build_load(pointer, rest_place, "rest")
    }
}
