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

    fn c_abi_type(&self, ty: Type) -> BasicMetadataTypeEnum<'ctx> {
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
        let byte = self.context.i8_type();
        let mut passed: Vec<BasicMetadataValueEnum> = Vec::with_capacity(args.len());
        let mut taken: Vec<BasicMetadataTypeEnum> = Vec::with_capacity(args.len());
        for argument in args {
            let ty = self.types.used_as(argument.value);
            let value = self.value(argument.value)?;
            if ty == Type::Boolean {
                let ext =
                    self.builder
                        .build_int_z_extend(value.into_int_value(), byte, "c_bool")?;
                passed.push(ext.into());
            } else {
                passed.push(value.into());
            }
            taken.push(self.c_abi_type(ty));
        }
        let result = self.types.of(id);
        let signature = match result {
            Type::Void => self.context.void_type().fn_type(&taken, false),
            Type::Boolean => byte.fn_type(&taken, false),
            Type::Number => self.context.f64_type().fn_type(&taken, false),
            Type::F32 => self.context.f32_type().fn_type(&taken, false),
            Type::Integer(integer) => self.integer_type(integer).fn_type(&taken, false),
            Type::Pointer(_) => self
                .context
                .ptr_type(AddressSpace::default())
                .fn_type(&taken, false),
            Type::Optional(optional) if matches!(self.types.inner(optional), Type::Pointer(_)) => {
                self.context
                    .ptr_type(AddressSpace::default())
                    .fn_type(&taken, false)
            }
            _ => unreachable!("the checker validates C ABI return types"),
        };
        let name = self
            .tree
            .function(function)
            .name
            .expect("an extern function has a name");
        let name = self.tree.text(name.symbol);
        let declared = self
            .module
            .get_function(name)
            .unwrap_or_else(|| self.module.add_function(name, signature, None));
        let call = self.builder.build_call(declared, &passed, "")?;
        match result {
            Type::Void => Ok(None),
            Type::Boolean => {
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
