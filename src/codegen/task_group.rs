//! Task groups: making one, adding a task to it and waiting for it to
//! have none left. A group is the address of a block the runtime keeps,
//! and its one owner is the `const` it is declared with.
// concurrency #keeping-a-changing-set-of-tasks

use inkwell::AddressSpace;
use inkwell::values::BasicValueEnum;

use crate::syntax::{Argument, ExprId, Name};

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    /// Writes `new TaskGroup()`: a group with no task in it.
    pub(super) fn task_group_made(&mut self) -> Built<BasicValueEnum<'ctx>> {
        let made = self
            .builder
            .build_call(self.runtime.taskset_new, &[], "group")?;
        Ok(made.try_as_basic_value().expect_basic("a group is made"))
    }

    /// Writes the call of `object.name(args)`, where `object` names the
    /// task group its owner holds: `add` or `join`.
    pub(super) fn task_group_method(
        &mut self,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let (place, _) = self.variable_place(object);
        let group = self.builder.build_load(pointer, place, "group")?;
        match self.tree.text(name.symbol) {
            "add" => {
                // The promise moves into the group.
                let task = self.value(args[0].value)?;
                self.builder.build_call(
                    self.runtime.taskset_add,
                    &[group.into(), task.into()],
                    "",
                )?;
                Ok(None)
            }
            "join" => {
                let join =
                    self.builder
                        .build_call(self.runtime.taskset_join, &[group.into()], "join")?;
                Ok(join.try_as_basic_value().basic())
            }
            _ => unreachable!("the checker accepts only the methods a group has"),
        }
    }
}
