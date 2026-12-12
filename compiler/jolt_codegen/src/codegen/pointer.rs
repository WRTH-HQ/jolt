//! LLVM code for `Pointer<T>` and `@extern("C")` calls.
// low-level #calling-c, low-level #raw-pointers

use inkwell::types::BasicMetadataTypeEnum;
use inkwell::values::{BasicMetadataValueEnum, BasicValue, BasicValueEnum, IntValue, PointerValue};
use inkwell::{AddressSpace, IntPredicate};

use jolt_sema::types::Type;
use jolt_syntax::syntax::{Argument, ExprId, FunctionId, Name};

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn pointer_of(&mut self, target: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let (place, _) = self.place(target)?;
        Ok(place.into())
    }

    fn pointer_index_value(&mut self, index: ExprId) -> Built<IntValue<'ctx>> {
        let value = self.value(index)?;
        match self.types.used_as(index) {
            Type::Integer(integer) => {
                let raw = value.into_int_value();
                if integer.bits() < 64 {
                    if integer.is_signed() {
                        self.builder
                            .build_int_s_extend(raw, self.size_type, "offset")
                    } else {
                        self.builder
                            .build_int_z_extend(raw, self.size_type, "offset")
                    }
                } else {
                    Ok(raw)
                }
            }
            Type::Number => self.builder.build_float_to_signed_int(
                value.into_float_value(),
                self.size_type,
                "offset",
            ),
            _ => unreachable!("the checker allows only integer or number offsets"),
        }
    }

    pub(super) fn pointer_element_place(
        &mut self,
        object: ExprId,
        index: ExprId,
    ) -> Built<(PointerValue<'ctx>, Type)> {
        let Type::Pointer(pointer) = self.types.of(object) else {
            unreachable!("the checker allows pointer indexing only on Pointer<T>");
        };
        let inner = self.types.pointee(pointer);
        let base = self.value(object)?.into_pointer_value();
        let offset = self.pointer_index_value(index)?;
        let llvm = self.llvm_type(inner);
        // SAFETY: pointer indexing is explicitly inside `unsafe`.
        let elem = unsafe { self.builder.build_gep(llvm, base, &[offset], "elem")? };
        Ok((elem, inner))
    }

    pub(super) fn pointer_index(
        &mut self,
        object: ExprId,
        index: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let (elem, inner) = self.pointer_element_place(object, index)?;
        let value = self
            .builder
            .build_load(self.llvm_type(inner), elem, "deref")?;
        self.retain(value, inner)?;
        Ok(value)
    }

    pub(super) fn pointer_method(
        &mut self,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let Type::Pointer(pointer) = self.types.of(object) else {
            unreachable!("the checker allows pointer methods only on Pointer<T>");
        };
        let inner = self.types.pointee(pointer);
        let base = self.value(object)?.into_pointer_value();
        match self.tree.text(name.symbol) {
            "read" => {
                let value = self
                    .builder
                    .build_load(self.llvm_type(inner), base, "read")?;
                self.retain(value, inner)?;
                Ok(Some(value))
            }
            "write" => {
                let value = self.value(args[0].value)?;
                self.builder.build_store(base, value)?;
                Ok(None)
            }
            "add" | "offset" => {
                let offset = self.pointer_index_value(args[0].value)?;
                let llvm = self.llvm_type(inner);
                // SAFETY: pointer offsetting is explicitly inside `unsafe`.
                let shifted = unsafe { self.builder.build_gep(llvm, base, &[offset], "offset")? };
                Ok(Some(shifted.into()))
            }
            "cast" => Ok(Some(base.into())),
            _ => unreachable!("the checker allows only known Pointer methods"),
        }
    }

    pub(super) fn volatile_call(
        &mut self,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let ptr_expr = args[0].value;
        let Type::Pointer(pointer) = self.types.of(ptr_expr) else {
            unreachable!("the checker requires a Pointer<T> for volatile operations");
        };
        let inner = self.types.pointee(pointer);
        let base = self.value(ptr_expr)?.into_pointer_value();
        match self.tree.text(name.symbol) {
            "read" => {
                let value =
                    self.builder
                        .build_load(self.llvm_type(inner), base, "volatile_read")?;
                if let Some(inst) = value.as_instruction_value() {
                    let _ = inst.set_volatile(true);
                }
                self.retain(value, inner)?;
                Ok(Some(value))
            }
            "write" => {
                let value = self.value(args[1].value)?;
                let store = self.builder.build_store(base, value)?;
                let _ = store.set_volatile(true);
                Ok(None)
            }
            _ => unreachable!("the checker allows only volatile.read and volatile.write"),
        }
    }

    fn classify_c_struct(&self, ty: Type) -> CStructAbi<'ctx> {
        let struct_llvm = self.llvm_type(ty);
        let size = self.target.get_abi_size(&struct_llvm);
        if size == 0 {
            return CStructAbi::Empty;
        }
        if size > 16 {
            return CStructAbi::Indirect(struct_llvm);
        }
        let mut classes = [EightbyteClass::None; 2];
        let mut f32_only = [true; 2];
        if !self.walk_c_struct_fields(ty, 0, &mut classes, &mut f32_only) {
            return CStructAbi::Indirect(struct_llvm);
        }
        let eb_count = if size > 8 { 2 } else { 1 };
        let mut parts = Vec::with_capacity(eb_count);
        for eb in 0..eb_count {
            let eb_start = (eb * 8) as u64;
            let eb_len = size.min(eb_start + 8) - eb_start;
            let part: inkwell::types::BasicTypeEnum = match classes[eb] {
                EightbyteClass::Sse => {
                    if f32_only[eb] && eb_len <= 4 {
                        self.context.f32_type().into()
                    } else if f32_only[eb] {
                        self.context.f32_type().vec_type(2).into()
                    } else {
                        self.context.f64_type().into()
                    }
                }
                EightbyteClass::Integer | EightbyteClass::None => {
                    if eb_len == 1 {
                        self.context.i8_type().into()
                    } else if eb_len == 2 {
                        self.context.i16_type().into()
                    } else if eb_len <= 4 {
                        self.context.i32_type().into()
                    } else {
                        self.context.i64_type().into()
                    }
                }
            };
            parts.push(part);
        }
        CStructAbi::Direct(parts)
    }

    fn walk_c_struct_fields(
        &self,
        ty: Type,
        base_offset: u64,
        classes: &mut [EightbyteClass; 2],
        f32_only: &mut [bool; 2],
    ) -> bool {
        match ty {
            Type::Number => {
                if !base_offset.is_multiple_of(8) {
                    return false;
                }
                let eb = (base_offset / 8) as usize;
                classes[eb] = classes[eb].merge(EightbyteClass::Sse);
                f32_only[eb] = false;
                true
            }
            Type::F32 => {
                if !base_offset.is_multiple_of(4) {
                    return false;
                }
                let eb = (base_offset / 8) as usize;
                classes[eb] = classes[eb].merge(EightbyteClass::Sse);
                true
            }
            Type::Boolean => {
                let eb = (base_offset / 8) as usize;
                classes[eb] = classes[eb].merge(EightbyteClass::Integer);
                f32_only[eb] = false;
                true
            }
            Type::Integer(integer) => {
                let bytes = u64::from(integer.bits()) / 8;
                if bytes > 1 && !base_offset.is_multiple_of(bytes) {
                    return false;
                }
                let eb = (base_offset / 8) as usize;
                classes[eb] = classes[eb].merge(EightbyteClass::Integer);
                f32_only[eb] = false;
                true
            }
            Type::Pointer(_) | Type::Optional(_) => {
                if !base_offset.is_multiple_of(8) {
                    return false;
                }
                let eb = (base_offset / 8) as usize;
                classes[eb] = classes[eb].merge(EightbyteClass::Integer);
                f32_only[eb] = false;
                true
            }
            Type::FixedArray(fixed) => {
                let elem = self.types.fixed_element(fixed);
                let len = self.types.fixed_length(fixed);
                let elem_size = self.target.get_abi_size(&self.llvm_type(elem));
                for i in 0..len {
                    if !self.walk_c_struct_fields(
                        elem,
                        base_offset + (i as u64) * elem_size,
                        classes,
                        f32_only,
                    ) {
                        return false;
                    }
                }
                true
            }
            Type::Object(object) => {
                let struct_ty = self.object_type(object);
                let fields = self.types.fields(object);
                for (index, field) in fields.iter().enumerate() {
                    let Some(field_off) = self.target.offset_of_element(&struct_ty, index as u32)
                    else {
                        return false;
                    };
                    if !self.walk_c_struct_fields(
                        field.ty,
                        base_offset + field_off,
                        classes,
                        f32_only,
                    ) {
                        return false;
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn c_abi_scalar_type(&self, ty: Type) -> BasicMetadataTypeEnum<'ctx> {
        match ty {
            Type::Boolean => self.context.i8_type().into(),
            Type::Pointer(_) => self.context.ptr_type(AddressSpace::default()).into(),
            Type::Optional(optional) if matches!(self.types.inner(optional), Type::Pointer(_)) => {
                self.context.ptr_type(AddressSpace::default()).into()
            }
            _ => self.llvm_type(ty).into(),
        }
    }

    pub(super) fn extern_called(
        &mut self,
        id: ExprId,
        function: FunctionId,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        use inkwell::attributes::{Attribute, AttributeLoc};
        use inkwell::types::{AnyType, BasicType};

        let byte = self.context.i8_type();
        let ptr_ty = self.context.ptr_type(AddressSpace::default());
        let mut passed: Vec<BasicMetadataValueEnum> = Vec::with_capacity(args.len() + 2);
        let mut taken: Vec<BasicMetadataTypeEnum> = Vec::with_capacity(args.len() + 2);
        let mut param_attrs: Vec<(u32, Attribute)> = Vec::new();

        let result = self.types.of(id);
        let result_abi = if matches!(result, Type::Object(_) | Type::FixedArray(_)) {
            Some(self.classify_c_struct(result))
        } else {
            None
        };

        let mut sret_slot = None;
        if let Some(CStructAbi::Indirect(ret_llvm)) = &result_abi {
            let slot = self.room(result)?;
            passed.push(slot.into());
            taken.push(ptr_ty.into());
            let sret_id = Attribute::get_named_enum_kind_id("sret");
            let sret_attr = self
                .context
                .create_type_attribute(sret_id, ret_llvm.as_any_type_enum());
            param_attrs.push((0, sret_attr));
            sret_slot = Some(slot);
        }

        let byval_id = Attribute::get_named_enum_kind_id("byval");
        for argument in args {
            let ty = self.types.used_as(argument.value);
            let value = self.value(argument.value)?;
            if ty == Type::Boolean {
                let ext =
                    self.builder
                        .build_int_z_extend(value.into_int_value(), byte, "c_bool")?;
                passed.push(ext.into());
                taken.push(byte.into());
            } else if matches!(ty, Type::Object(_) | Type::FixedArray(_)) {
                match self.classify_c_struct(ty) {
                    CStructAbi::Empty => {}
                    CStructAbi::Direct(parts) => {
                        let tmp = self.room(ty)?;
                        self.builder.build_store(tmp, value)?;
                        for (i, part_ty) in parts.iter().enumerate() {
                            let slot = if i == 0 {
                                tmp
                            } else {
                                // SAFETY: `parts.len() == 2` implies struct size > 8 bytes.
                                unsafe {
                                    self.builder.build_in_bounds_gep(
                                        byte,
                                        tmp,
                                        &[self.size_type.const_int(8, false)],
                                        "c_hi",
                                    )?
                                }
                            };
                            let word = self.builder.build_load(*part_ty, slot, "c_arg")?;
                            passed.push(word.into());
                            taken.push((*part_ty).into());
                        }
                    }
                    CStructAbi::Indirect(struct_llvm) => {
                        let tmp = self.room(ty)?;
                        self.builder.build_store(tmp, value)?;
                        let param_idx = taken.len() as u32;
                        passed.push(tmp.into());
                        taken.push(ptr_ty.into());
                        let attr = self
                            .context
                            .create_type_attribute(byval_id, struct_llvm.as_any_type_enum());
                        param_attrs.push((param_idx, attr));
                    }
                }
            } else {
                passed.push(value.into());
                taken.push(self.c_abi_scalar_type(ty));
            }
        }

        let signature = match (&result_abi, result) {
            (Some(CStructAbi::Empty | CStructAbi::Indirect(_)), _) | (None, Type::Void) => {
                self.context.void_type().fn_type(&taken, false)
            }
            (Some(CStructAbi::Direct(parts)), _) => match parts.as_slice() {
                [t0] => t0.fn_type(&taken, false),
                [t0, t1] => self
                    .context
                    .struct_type(&[*t0, *t1], false)
                    .fn_type(&taken, false),
                _ => unreachable!("direct System V return has 1 or 2 eightbytes"),
            },
            (None, Type::Boolean) => byte.fn_type(&taken, false),
            (None, Type::Number) => self.context.f64_type().fn_type(&taken, false),
            (None, Type::F32) => self.context.f32_type().fn_type(&taken, false),
            (None, Type::Integer(integer)) => self.integer_type(integer).fn_type(&taken, false),
            (None, Type::Pointer(_)) => ptr_ty.fn_type(&taken, false),
            (None, Type::Optional(optional))
                if matches!(self.types.inner(optional), Type::Pointer(_)) =>
            {
                ptr_ty.fn_type(&taken, false)
            }
            _ => unreachable!("the checker validates C ABI return types"),
        };

        let name = self
            .tree
            .function(function)
            .name
            .expect("an extern function has a name");
        let name = self.tree.text(name.symbol);
        let declared = self.module.get_function(name).unwrap_or_else(|| {
            let func = self.module.add_function(name, signature, None);
            for (idx, attr) in &param_attrs {
                func.add_attribute(AttributeLoc::Param(*idx), *attr);
            }
            func
        });
        let call = self.builder.build_call(declared, &passed, "")?;
        for (idx, attr) in &param_attrs {
            call.add_attribute(AttributeLoc::Param(*idx), *attr);
        }

        match (&result_abi, result) {
            (None, Type::Void) => Ok(None),
            (Some(CStructAbi::Empty), _) => Ok(Some(self.llvm_type(result).const_zero())),
            (Some(CStructAbi::Indirect(_)), _) => {
                let slot = sret_slot.expect("sret slot allocated");
                let loaded = self
                    .builder
                    .build_load(self.llvm_type(result), slot, "ret")?;
                Ok(Some(loaded))
            }
            (Some(CStructAbi::Direct(parts)), _) => {
                let raw = call
                    .try_as_basic_value()
                    .expect_basic("direct struct extern returns value");
                let tmp = self.room(result)?;
                match parts.as_slice() {
                    [_] => {
                        self.builder.build_store(tmp, raw)?;
                    }
                    [_, _] => {
                        let pair = raw.into_struct_value();
                        let lo = self.builder.build_extract_value(pair, 0, "ret_lo")?;
                        let hi = self.builder.build_extract_value(pair, 1, "ret_hi")?;
                        self.builder.build_store(tmp, lo)?;
                        // SAFETY: 2 eightbytes implies struct size > 8 bytes.
                        let hi_slot = unsafe {
                            self.builder.build_in_bounds_gep(
                                byte,
                                tmp,
                                &[self.size_type.const_int(8, false)],
                                "ret_hi_slot",
                            )?
                        };
                        self.builder.build_store(hi_slot, hi)?;
                    }
                    _ => unreachable!("direct System V return has 1 or 2 eightbytes"),
                }
                let loaded = self
                    .builder
                    .build_load(self.llvm_type(result), tmp, "ret")?;
                Ok(Some(loaded))
            }
            (None, Type::Boolean) => {
                let raw = call
                    .try_as_basic_value()
                    .expect_basic("extern bool returns a byte")
                    .into_int_value();
                let flag = self.builder.build_int_compare(
                    IntPredicate::NE,
                    raw,
                    byte.const_zero(),
                    "bool",
                )?;
                Ok(Some(flag.into()))
            }
            _ => Ok(call.try_as_basic_value().basic()),
        }
    }

    pub(super) fn pointer_equal(
        &self,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
        equal: bool,
    ) -> Built<IntValue<'ctx>> {
        let a =
            self.builder
                .build_ptr_to_int(left.into_pointer_value(), self.size_type, "ptr_a")?;
        let b =
            self.builder
                .build_ptr_to_int(right.into_pointer_value(), self.size_type, "ptr_b")?;
        let pred = if equal {
            IntPredicate::EQ
        } else {
            IntPredicate::NE
        };
        self.builder.build_int_compare(pred, a, b, "ptr_eq")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EightbyteClass {
    None,
    Sse,
    Integer,
}

impl EightbyteClass {
    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Integer, _) | (_, Self::Integer) => Self::Integer,
            (Self::Sse, _) | (_, Self::Sse) => Self::Sse,
            (Self::None, Self::None) => Self::None,
        }
    }
}

enum CStructAbi<'ctx> {
    Empty,
    Direct(Vec<inkwell::types::BasicTypeEnum<'ctx>>),
    Indirect(inkwell::types::BasicTypeEnum<'ctx>),
}
