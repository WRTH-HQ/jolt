//! The count of the places that hold a value. A string and a function
//! that is kept are each shared by counting who holds them, on their own
//! or inside an object, a union or a `T?`.

use inkwell::values::BasicValueEnum;

use jolt_sema::types::Type;
use jolt_syntax::syntax::ExprId;

use super::generator::{Built, Generator};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Count {
    OneMore,
    OneFewer,
    // objects #classes
    Ended,
}

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn holds_counted(&self, ty: Type) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.holds_counted_seen(ty, &mut seen)
    }

    fn holds_counted_seen(
        &self,
        ty: Type,
        seen: &mut std::collections::HashSet<jolt_sema::types::Object>,
    ) -> bool {
        if self.is_boxed_optional(ty) {
            return true;
        }
        match ty {
            // ownership #6
            Type::String | Type::Function(_) => !self.no_runtime,
            Type::Array(_) => true,
            // concurrency #tasks-cannot-outlive-their-owner
            // A promise is let go of by the one place that holds it.
            Type::Promise(_) => true,
            // concurrency #two-ways-for-tasks-to-exchange-data
            // A channel is counted by every handle to it.
            Type::Channel(_) | Type::Shared(_) | Type::Weak(_) => true,
            // concurrency #keeping-a-changing-set-of-tasks
            // A group is let go of by the one place that holds it.
            Type::TaskGroup => true,
            Type::Arena => !self.no_runtime,
            Type::Object(object) if self.types.is_interface(object) => true,
            Type::Object(object) => {
                if !seen.insert(object) {
                    return false;
                }
                let mut fields = self.types.fields(object).iter();
                fields.any(|field| self.holds_counted_seen(field.ty, seen))
            }
            Type::FixedArray(fixed) => {
                self.holds_counted_seen(self.types.fixed_element(fixed), seen)
            }
            Type::Optional(optional) => self.holds_counted_seen(self.types.inner(optional), seen),
            Type::Union(union) => {
                let mut members = self.types.members(union).iter();
                members.any(|&member| self.holds_counted_seen(member, seen))
            }
            _ => false,
        }
    }

    pub(super) fn is_held(&self, ty: Type) -> bool {
        self.holds_counted(ty) || self.types.has_cleanup(ty)
    }

    pub(super) fn end(&mut self, value: BasicValueEnum<'ctx>, ty: Type) -> Built<()> {
        self.count(Count::Ended, value, ty)
    }

    pub(super) fn let_go(
        &mut self,
        id: ExprId,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        if self.types.has_cleanup(ty) && !self.has_place(id) {
            self.end(value, ty)
        } else {
            self.release(value, ty)
        }
    }

    /// A value of the type `ty` that holds nothing to let go of: what a
    /// variable holds once its object has moved on, so that the end of
    /// its scope finds nothing there. `None` for a type with a part
    /// this is not written for, whose variable goes on counting.
    // ownership #1
    pub(super) fn nothing_held(&mut self, ty: Type) -> Built<Option<BasicValueEnum<'ctx>>> {
        Ok(match ty {
            Type::Number
            | Type::F32
            | Type::Integer(_)
            | Type::Boolean
            | Type::StringSet(_)
            | Type::StringPos
            | Type::Promise(_)
            | Type::Channel(_)
            | Type::Shared(_)
            | Type::Weak(_)
            | Type::TaskGroup
            | Type::Array(_)
            | Type::Atomic(_)
            | Type::Arena => Some(self.llvm_type(ty).const_zero()),
            Type::String => Some(self.string_constant("")?),
            Type::Optional(_) => Some(self.null(ty)),
            Type::Object(object) if self.types.is_interface(object) => {
                Some(self.interface_fat_type().const_zero().into())
            }
            Type::Object(object) => {
                let mut nothing = self.object_type(object).get_undef();
                let fields = self.types.fields(object).to_vec();
                for (index, field) in fields.into_iter().enumerate() {
                    let Some(part) = self.nothing_held(field.ty)? else {
                        return Ok(None);
                    };
                    let with_part =
                        self.builder
                            .build_insert_value(nothing, part, index as u32, "nothing")?;
                    nothing = with_part.into_struct_value();
                }
                Some(nothing.into())
            }
            Type::FixedArray(fixed) if !self.holds_counted(self.types.fixed_element(fixed)) => {
                Some(self.llvm_type(ty).const_zero())
            }
            _ => None,
        })
    }

    pub(super) fn retain(&mut self, value: BasicValueEnum<'ctx>, ty: Type) -> Built<()> {
        self.count(Count::OneMore, value, ty)
    }

    pub(super) fn release(&mut self, value: BasicValueEnum<'ctx>, ty: Type) -> Built<()> {
        self.count(Count::OneFewer, value, ty)
    }

    fn counts(&self, count: Count, ty: Type) -> bool {
        self.holds_counted(ty) || (count == Count::Ended && self.types.has_cleanup(ty))
    }

    fn count(&mut self, count: Count, value: BasicValueEnum<'ctx>, ty: Type) -> Built<()> {
        if self.is_boxed_optional(ty) {
            let change = match count {
                Count::OneMore => self.runtime.box_retain,
                Count::OneFewer | Count::Ended => self.runtime.box_release,
            };
            self.builder.build_call(change, &[value.into()], "")?;
            return Ok(());
        }
        match ty {
            Type::Object(object) if self.types.is_interface(object) => {
                let fat = value.into_struct_value();
                let data = self.builder.build_extract_value(fat, 0, "data")?;
                let change = match count {
                    Count::OneMore => self.runtime.box_retain,
                    Count::OneFewer | Count::Ended => self.runtime.box_release,
                };
                self.builder.build_call(change, &[data.into()], "")?;
                Ok(())
            }
            Type::Object(object) => {
                // The cleanup is lent the object, and may change it. Its
                // fields are let go of as it leaves them.
                let value = match self.types.cleanup(object).filter(|_| count == Count::Ended) {
                    Some(cleanup) => {
                        let place = self.room(ty)?;
                        self.builder.build_store(place, value)?;
                        self.builder
                            .build_call(self.functions[&cleanup], &[place.into()], "")?;
                        self.builder
                            .build_load(self.llvm_type(ty), place, "cleaned")?
                    }
                    None => value,
                };
                let fields = self.types.fields(object).to_vec();
                for (index, field) in fields.into_iter().enumerate() {
                    if !self.counts(count, field.ty) {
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
                if !self.counts(count, ty) || value.into_struct_value().is_const() {
                    return Ok(());
                }
                self.when_present(value, ty, |generator, inside, inner| {
                    generator.count(count, inside, inner)
                })
            }
            Type::Union(_) => {
                if !self.counts(count, ty) {
                    return Ok(());
                }
                let ended = count == Count::Ended;
                self.count_in_union(value, ty, ended, |generator, inside, member| {
                    generator.count(count, inside, member)
                })
            }
            Type::String => {
                if self.no_runtime {
                    return Ok(());
                }
                let string = value.into_struct_value();
                // A string that is part of the program has no count to
                // change.
                if string.is_const() {
                    return Ok(());
                }
                let buffer = self
                    .builder
                    .build_extract_value(string, 2, "buffer")?
                    .into_pointer_value();
                let buf_int = self
                    .builder
                    .build_ptr_to_int(buffer, self.size_type, "buf_int")?;
                let is_heap = self.builder.build_int_compare(
                    inkwell::IntPredicate::SGE,
                    buf_int,
                    self.size_type.const_zero(),
                    "is_heap",
                )?;
                let function = self.function();
                let call_bb = self.context.append_basic_block(function, "str.rc");
                let done_bb = self.context.append_basic_block(function, "str.rc.done");
                self.builder
                    .build_conditional_branch(is_heap, call_bb, done_bb)?;
                self.builder.position_at_end(call_bb);
                let change = match count {
                    Count::OneMore => self.runtime.string_retain,
                    Count::OneFewer | Count::Ended => self.runtime.string_release,
                };
                self.builder.build_call(change, &[buffer.into()], "")?;
                self.builder.build_unconditional_branch(done_bb)?;
                self.builder.position_at_end(done_bb);
                Ok(())
            }
            // Letting go of a promise ends its task where it waits. No
            // second place ever holds one.
            Type::Promise(_) => {
                if count != Count::OneMore {
                    self.builder
                        .build_call(self.runtime.task_release, &[value.into()], "")?;
                }
                Ok(())
            }
            Type::Channel(_) => {
                let change = match count {
                    Count::OneMore => self.runtime.channel_retain,
                    Count::OneFewer | Count::Ended => self.runtime.channel_release,
                };
                self.builder.build_call(change, &[value.into()], "")?;
                Ok(())
            }
            Type::TaskGroup => {
                if count != Count::OneMore {
                    self.builder
                        .build_call(self.runtime.taskset_release, &[value.into()], "")?;
                }
                Ok(())
            }
            Type::Arena => {
                if count != Count::OneMore {
                    self.arena_release(value)?;
                }
                Ok(())
            }
            Type::Shared(_) | Type::Weak(_) => {
                let change = match (ty, count) {
                    (Type::Shared(_), Count::OneMore) => self.runtime.shared_retain,
                    (Type::Shared(_), _) => self.runtime.shared_release,
                    (_, Count::OneMore) => self.runtime.weak_retain,
                    (_, _) => self.runtime.weak_release,
                };
                self.builder.build_call(change, &[value.into()], "")?;
                Ok(())
            }
            // types #arrays-map-and-set
            Type::Array(_) => {
                let change = match count {
                    Count::OneMore => self.runtime.array_retain,
                    Count::OneFewer | Count::Ended => self.runtime.array_release,
                };
                self.builder.build_call(change, &[value.into()], "")?;
                Ok(())
            }
            Type::FixedArray(fixed) => {
                if !self.counts(count, self.types.fixed_element(fixed)) {
                    return Ok(());
                }
                self.show_fixed_elements(value, fixed, |generator, inside, elem| {
                    generator.count(count, inside, elem)
                })
            }
            Type::Function(_) => {
                if self.no_runtime {
                    return Ok(());
                }
                let function = value.into_struct_value();
                let kept = self.builder.build_extract_value(function, 1, "kept")?;
                let change = match count {
                    Count::OneMore => self.runtime.closure_retain,
                    Count::OneFewer | Count::Ended => self.runtime.closure_release,
                };
                self.builder.build_call(change, &[kept.into()], "")?;
                Ok(())
            }
            _ => Ok(()),
        }
    }
}
