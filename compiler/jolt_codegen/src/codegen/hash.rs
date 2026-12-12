//! The hash of a value: the number a `Map` and a `Set` find a key by.
//! It is made from the parts of the value that `===` compares, so two
//! values that are equal have one hash.
// types #arrays-map-and-set

use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, FunctionValue, IntValue};

use inkwell::FloatPredicate;
use inkwell::module::Linkage;

use jolt_sema::types::{Array, Type};
use jolt_syntax::syntax::ExprId;

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn hash_called(&mut self, object: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.used_as(object);
        let value = self.value(object)?;
        let hash = self.hash_of(ty, value)?;
        self.release(value, ty)?;
        Ok(hash.into())
    }

    pub(super) fn same_key_called(
        &mut self,
        left: ExprId,
        right: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.used_as(left);
        let (held, wanted) = (self.value(left)?, self.value(right)?);
        let mut same = self.equal(ty, held, wanted, true)?;
        if matches!(ty, Type::Number | Type::F32) {
            let is_nan = |generator: &Self, value: BasicValueEnum<'ctx>| {
                let value = value.into_float_value();
                generator
                    .builder
                    .build_float_compare(FloatPredicate::UNO, value, value, "is_nan")
            };
            let both =
                self.builder
                    .build_and(is_nan(self, held)?, is_nan(self, wanted)?, "both")?;
            same = self.builder.build_or(same, both, "same")?;
        }
        self.release(held, ty)?;
        self.release(wanted, ty)?;
        Ok(same.into())
    }

    pub(super) fn hash_of(
        &mut self,
        ty: Type,
        value: BasicValueEnum<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let word = self.context.i64_type();
        match ty {
            // types #enums
            Type::Enum(of) => self.hash_of(self.types.kept_as(of), value),
            Type::Number | Type::F32 => {
                let number = self.widen(value, ty, Type::Number)?;
                self.hashed(self.runtime.hash_number, &[number.into()])
            }
            Type::Boolean | Type::Integer(_) | Type::StringSet(_) | Type::StringPos => {
                let bits = value.into_int_value();
                let bits = self
                    .builder
                    .build_int_z_extend_or_bit_cast(bits, word, "bits")?;
                self.hashed(self.runtime.hash_integer, &[bits.into()])
            }
            Type::Pointer(_) => {
                let bits =
                    self.builder
                        .build_ptr_to_int(value.into_pointer_value(), word, "bits")?;
                self.hashed(self.runtime.hash_integer, &[bits.into()])
            }
            Type::String => {
                let parts = self.string_parts(value)?;
                self.hashed(self.runtime.hash_string, &parts)
            }
            Type::Object(object) => {
                let held = value.into_struct_value();
                let mut hash = word.const_zero();
                let fields = self.types.fields(object).to_vec();
                for (index, field) in fields.into_iter().enumerate() {
                    let part = self
                        .builder
                        .build_extract_value(held, index as u32, "part")?;
                    let part = self.hash_of(field.ty, part)?;
                    hash = self.hashed(self.runtime.hash_both, &[hash.into(), part.into()])?;
                }
                Ok(hash)
            }
            Type::Optional(_) => self.optional_hash(ty, value),
            Type::Union(_) => self.union_hash(ty, value),
            Type::Null => Ok(word.const_zero()),
            Type::Array(array) => {
                let (first, length) = self.run_of(value, ty)?;
                let code = self.hash_code_of(array)?;
                self.hashed(code, &[first.into(), length.into()])
            }
            Type::FixedArray(fixed) => {
                let acc = self.room_of(word)?;
                self.builder.build_store(acc, word.const_zero())?;
                self.show_fixed_elements(value, fixed, |generator, inside, elem| {
                    let prev = generator
                        .builder
                        .build_load(word, acc, "h")?
                        .into_int_value();
                    let part = generator.hash_of(elem, inside)?;
                    let next = generator
                        .hashed(generator.runtime.hash_both, &[prev.into(), part.into()])?;
                    generator.builder.build_store(acc, next)?;
                    Ok(())
                })?;
                Ok(self.builder.build_load(word, acc, "hash")?.into_int_value())
            }
            Type::Function(_)
            | Type::View(..)
            | Type::Promise(_)
            | Type::Channel(_)
            | Type::Shared(_)
            | Type::Weak(_)
            | Type::TaskGroup
            | Type::Atomic(_)
            | Type::Void
            | Type::Error
            | Type::Undecided(_) => {
                unreachable!("the checker gives a key a type that is compared")
            }
        }
    }

    fn hash_code_of(&mut self, array: Array) -> Built<FunctionValue<'ctx>> {
        if let Some(&code) = self.hash_code.get(&array) {
            return Ok(code);
        }
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let word = self.context.i64_type();
        let ty = word.fn_type(&[pointer.into(), self.size_type.into()], false);
        let code = self
            .module
            .add_function("jolt.elements.hash", ty, Some(Linkage::Internal));
        self.hash_code.insert(array, code);
        let outside = self.builder.get_insert_block();
        let entry = self.context.append_basic_block(code, "entry");
        self.builder.position_at_end(entry);
        let param = |index| {
            code.get_nth_param(index)
                .expect("declared with this parameter")
        };
        let (first, length) = (param(0).into_pointer_value(), param(1).into_int_value());
        let hash = self.room_of(word)?;
        let count = self
            .builder
            .build_int_z_extend_or_bit_cast(length, word, "count")?;
        self.builder.build_store(hash, count)?;
        let element = self.types.element(array);
        let llvm = self.llvm_type(element);
        self.over_elements(first, length, element, |generator, place| {
            let held = generator.builder.build_load(llvm, place, "held")?;
            let part = generator.hash_of(element, held)?;
            let so_far = generator.builder.build_load(word, hash, "so_far")?;
            let both = [so_far.into(), part.into()];
            let both = generator.hashed(generator.runtime.hash_both, &both)?;
            generator.builder.build_store(hash, both)?;
            Ok(())
        })?;
        let hash = self.builder.build_load(word, hash, "hash")?;
        self.builder.build_return(Some(&hash))?;
        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        Ok(code)
    }

    pub(super) fn hashed(
        &self,
        function: FunctionValue<'ctx>,
        args: &[BasicMetadataValueEnum<'ctx>],
    ) -> Built<IntValue<'ctx>> {
        let call = self.builder.build_call(function, args, "hash")?;
        let hash = call
            .try_as_basic_value()
            .expect_basic("a hash function of the runtime returns the hash");
        Ok(hash.into_int_value())
    }

    fn optional_hash(&mut self, ty: Type, value: BasicValueEnum<'ctx>) -> Built<IntValue<'ctx>> {
        let word = self.context.i64_type();
        let function = self.function();
        let there = self.context.append_basic_block(function, "there");
        let after = self.context.append_basic_block(function, "after");
        let present = self.is_present(value, ty)?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(present, there, after)?;

        self.builder.position_at_end(there);
        let inside = self.unwrapped(value, ty)?;
        let inside = self.hash_of(self.inner(ty), inside)?;
        let one = word.const_int(1, false);
        let held = self.hashed(self.runtime.hash_both, &[one.into(), inside.into()])?;
        let there_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let hash = self.builder.build_phi(word, "hash")?;
        hash.add_incoming(&[(&word.const_zero(), start), (&held, there_end)]);
        Ok(hash.as_basic_value().into_int_value())
    }
}
