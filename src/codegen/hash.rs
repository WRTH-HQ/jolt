//! The hash of a value: the number a `Map` and a `Set` find a key by.
//! It is made from the parts of the value that `===` compares, so two
//! values that are equal have one hash.
// types #arrays-map-and-set

use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, FunctionValue, IntValue};

use crate::syntax::ExprId;
use crate::types::Type;

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    /// Writes the hash of the value of `object`.
    pub(super) fn hash_called(&mut self, object: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.used_as(object);
        let value = self.value(object)?;
        let hash = self.hash_of(ty, value)?;
        self.release(value, ty)?;
        Ok(hash.into())
    }

    /// Writes the hash of `value`, a `ty`.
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
            Type::Function(_)
            | Type::Array(_)
            | Type::View(..)
            | Type::Promise(_)
            | Type::Void
            | Type::Error
            | Type::Undecided(_) => {
                unreachable!("the checker gives a key a type that is compared")
            }
        }
    }

    /// Calls `function` of the runtime, which gives a hash.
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

    /// Writes the hash of `value`, of the optional type `ty`: one number
    /// for `null`, and another made from the value where there is one.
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
