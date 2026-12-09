//! The count of the places that hold a value. A string and a function
//! that is kept are each shared by counting who holds them, on their own
//! or inside an object, a union or a `T?`.

use inkwell::values::BasicValueEnum;

use crate::types::Type;

use super::generator::{Built, Generator};

/// Which way a count goes.
#[derive(Clone, Copy)]
enum Count {
    OneMore,
    OneFewer,
}

impl<'ctx> Generator<'ctx, '_> {
    /// Whether a value of the type is counted or has a counted value
    /// inside it.
    pub(super) fn holds_counted(&self, ty: Type) -> bool {
        match ty {
            // ownership #6
            Type::String | Type::Function(_) => true,
            Type::Object(object) => {
                let mut fields = self.types.fields(object).iter();
                fields.any(|field| self.holds_counted(field.ty))
            }
            Type::Optional(optional) => self.holds_counted(self.types.inner(optional)),
            Type::Union(union) => {
                let mut members = self.types.members(union).iter();
                members.any(|&member| self.holds_counted(member))
            }
            _ => false,
        }
    }

    /// Records one more place that holds `value`.
    pub(super) fn retain(&mut self, value: BasicValueEnum<'ctx>, ty: Type) -> Built<()> {
        self.count(Count::OneMore, value, ty)
    }

    /// Records one place fewer that holds `value`, which frees it when
    /// that was the last.
    pub(super) fn release(&mut self, value: BasicValueEnum<'ctx>, ty: Type) -> Built<()> {
        self.count(Count::OneFewer, value, ty)
    }

    fn count(&mut self, count: Count, value: BasicValueEnum<'ctx>, ty: Type) -> Built<()> {
        match ty {
            Type::Object(object) => {
                let fields = self.types.fields(object).to_vec();
                for (index, field) in fields.into_iter().enumerate() {
                    if !self.holds_counted(field.ty) {
                        continue;
                    }
                    let object = value.into_struct_value();
                    let inside =
                        self.builder
                            .build_extract_value(object, index as u32, "inside")?;
                    self.count(count, inside, field.ty)?;
                }
                Ok(())
            }
            Type::Optional(_) => {
                if !self.holds_counted(ty) || value.into_struct_value().is_const() {
                    return Ok(());
                }
                self.when_present(value, ty, |generator, inside, inner| {
                    generator.count(count, inside, inner)
                })
            }
            Type::Union(_) => {
                if !self.holds_counted(ty) {
                    return Ok(());
                }
                self.count_in_union(value, ty, |generator, inside, member| {
                    generator.count(count, inside, member)
                })
            }
            Type::String => {
                let string = value.into_struct_value();
                // A string that is part of the program has no count to
                // change.
                if string.is_const() {
                    return Ok(());
                }
                let start = self.builder.build_extract_value(string, 0, "start")?;
                let change = match count {
                    Count::OneMore => self.runtime.string_retain,
                    Count::OneFewer => self.runtime.string_release,
                };
                self.builder.build_call(change, &[start.into()], "")?;
                Ok(())
            }
            // ownership #6
            Type::Function(_) => {
                let function = value.into_struct_value();
                let kept = self.builder.build_extract_value(function, 1, "kept")?;
                let change = match count {
                    Count::OneMore => self.runtime.closure_retain,
                    Count::OneFewer => self.runtime.closure_release,
                };
                self.builder.build_call(change, &[kept.into()], "")?;
                Ok(())
            }
            _ => Ok(()),
        }
    }
}
