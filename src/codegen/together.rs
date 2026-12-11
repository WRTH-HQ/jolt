//! Waiting for several tasks at once: `Promise.all`, `Promise.allSettled`,
//! `Promise.race` and `timeout`.
//!
//! Each starts a group, a task of the runtime that owns the tasks it
//! waits for. The runtime knows when the group is done. What the group
//! gives depends on the types, so the code that makes it is written
//! here, as functions the runtime calls: one writes the value of the
//! group from what its tasks gave, one tells whether a task failed, and
//! one lets go of a value that nobody took.
// concurrency #starting-tasks

use inkwell::module::Linkage;
use inkwell::values::{BasicValueEnum, FunctionValue, IntValue, PointerValue};
use inkwell::{AddressSpace, IntPredicate};

use crate::names::Together;
use crate::syntax::{Argument, Expr, ExprId};
use crate::types::Type;

use super::bug::Bug;
use super::generator::{Built, Generator};

/// What the runtime is told a group waits for.
const EVERY: u64 = 0;
const EVERY_OR_FAILURE: u64 = 1;
const FIRST: u64 = 2;

/// The functions the runtime calls for one kind of group.
#[derive(Clone, Copy)]
pub(super) struct GroupCode<'ctx> {
    failed: Option<FunctionValue<'ctx>>,
    finish: FunctionValue<'ctx>,
    let_go: Option<FunctionValue<'ctx>>,
}

impl<'ctx> Generator<'ctx, '_> {
    /// Writes the call `id` that waits for several tasks at once: the
    /// promise of the group it starts.
    pub(super) fn waited_together(
        &mut self,
        id: ExprId,
        callee: ExprId,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let found = self.names.waited_together(self.tree, callee, args);
        let (together, tasks) = found.expect("the checker accepts only tasks written in the call");
        // concurrency #A
        // Awaited where they start, the tasks borrow what they are
        // passed, and the `await` ends those loans.
        let lends = self.awaited_call == Some(id);
        let pointer = self.context.ptr_type(AddressSpace::default());
        let so_far = self.held_so_far();
        let mut members = Vec::new();
        let wait = match together {
            Together::Timeout => Some(self.value(args[0].value)?),
            _ => None,
        };
        let mut promise = Type::Error;
        for task in tasks {
            if lends && matches!(self.tree.expr(task.value), Expr::Call { .. }) {
                self.awaited_call = Some(task.value);
            }
            promise = self.types.of(task.value);
            let member = self.value(task.value)?;
            self.hold(member, promise);
            members.push(member);
        }
        if let Some(wait) = wait {
            let sleep = self.module.get_function("jolt_time_sleep");
            let sleep = sleep.unwrap_or_else(|| {
                let ty = pointer.fn_type(&[self.context.f64_type().into()], false);
                self.module.add_function("jolt_time_sleep", ty, None)
            });
            let timer = self.builder.build_call(sleep, &[wait.into()], "timer")?;
            members.push(timer.try_as_basic_value().expect_basic("a timer is a task"));
        }
        let Type::Promise(each) = promise else {
            unreachable!("the checker accepts only promises to wait for");
        };
        let each = self.types.awaited(each);
        let Type::Promise(gives) = self.types.of(id) else {
            unreachable!("waiting for several tasks gives a promise");
        };
        let gives = self.types.awaited(gives);
        let code = self.group_code(together, each, gives)?;

        let count = members.len() as u64;
        let buffer = self.room_of(pointer.array_type(count as u32))?;
        for (at, member) in members.into_iter().enumerate() {
            let index = self.size_type.const_int(at as u64, false);
            // SAFETY: the buffer has room for each of the tasks.
            let slot = unsafe {
                self.builder
                    .build_gep(pointer, buffer, &[index], "member")?
            };
            self.builder.build_store(slot, member)?;
        }
        let count = self.size_type.const_int(count, false);
        let group = self.started_group(together, each, gives, code, (buffer.into(), count))?;
        // The group owns its tasks from here.
        self.used_but_lent(so_far);
        Ok(group)
    }

    /// Writes the call `id` that waits for the tasks of `array`, an
    /// array of promises that a variable holds or a call gives: the
    /// promise of the group it starts. The promises move out of the
    /// array, which holds none afterwards.
    pub(super) fn waited_in_array(
        &mut self,
        id: ExprId,
        callee: ExprId,
        array: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let together = self.names.waits_together(self.tree, callee);
        let together = together.expect("the checker accepts only a function of `Promise`");
        let pointer = self.context.ptr_type(AddressSpace::default());
        let (_, promise) = self.element(self.types.of(array));
        let Type::Promise(each) = promise else {
            unreachable!("the checker accepts only an array of promises");
        };
        let each = self.types.awaited(each);
        let Type::Promise(gives) = self.types.of(id) else {
            unreachable!("waiting for several tasks gives a promise");
        };
        let gives = self.types.awaited(gives);
        let (place, lent) = self.lend(array)?;
        let code = self.group_code(together, each, gives)?;
        let held = self.builder.build_load(pointer, place, "tasks")?;
        let count = self
            .builder
            .build_call(self.runtime.array_length, &[held.into()], "count")?;
        let count = count
            .try_as_basic_value()
            .expect_basic("an array has a length")
            .into_int_value();
        if together == Together::Race {
            let zero = self.size_type.const_zero();
            let has_task =
                self.builder
                    .build_int_compare(IntPredicate::NE, count, zero, "has_task")?;
            let span = self.tree.expr_span(id);
            let what = "`Promise.race` was given no task to wait for";
            self.guard(has_task, Bug::EmptyRace, span, what)?;
        }
        let members =
            self.builder
                .build_call(self.runtime.array_elements, &[held.into()], "members")?;
        let members = members
            .try_as_basic_value()
            .expect_basic("an array has its elements");
        let group = self.started_group(together, each, gives, code, (members, count))?;
        // The group owns the tasks from here.
        self.builder
            .build_call(self.runtime.array_emptied, &[held.into()], "")?;
        self.take_back(lent)?;
        Ok(group)
    }

    /// Starts the group that waits in the way of `together` for the
    /// `count` tasks at `members`, each of which gives an `each`, and
    /// that gives a `gives` itself.
    fn started_group(
        &mut self,
        together: Together,
        each: Type,
        gives: Type,
        code: GroupCode<'ctx>,
        (members, count): (BasicValueEnum<'ctx>, IntValue<'ctx>),
    ) -> Built<BasicValueEnum<'ctx>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let waits = match together {
            Together::All if self.types.outcome(each).is_some() => EVERY_OR_FAILURE,
            Together::All | Together::AllSettled => EVERY,
            Together::Race | Together::Timeout => FIRST,
        };
        let value_size = match gives {
            Type::Void => 0,
            gives => self.target.get_abi_size(&self.llvm_type(gives)),
        };
        let address = |code: Option<FunctionValue<'ctx>>| match code {
            Some(code) => code.as_global_value().as_pointer_value(),
            None => pointer.const_null(),
        };
        let group = self.builder.build_call(
            self.runtime.tasks_group,
            &[
                self.size_type.const_int(waits, false).into(),
                members.into(),
                count.into(),
                self.size_type.const_int(value_size, false).into(),
                address(code.failed).into(),
                address(Some(code.finish)).into(),
                address(code.let_go).into(),
            ],
            "group",
        )?;
        Ok(group.try_as_basic_value().expect_basic("a group is a task"))
    }

    /// The functions the runtime calls for a group that waits in the way
    /// of `together` for tasks that each give an `each`, and that gives
    /// a `gives` itself.
    fn group_code(
        &mut self,
        together: Together,
        each: Type,
        gives: Type,
    ) -> Built<GroupCode<'ctx>> {
        if let Some(&code) = self.groups.get(&(together, each)) {
            return Ok(code);
        }
        let outside = self.builder.get_insert_block();
        let pointer = self.context.ptr_type(AddressSpace::default());
        let nothing = self.context.void_type();
        let size = self.size_type;

        let finish_type = nothing.fn_type(
            &[pointer.into(), size.into(), pointer.into(), size.into()],
            false,
        );
        let finish =
            self.module
                .add_function("jolt.group.finish", finish_type, Some(Linkage::Internal));
        let entry = self.context.append_basic_block(finish, "entry");
        self.builder.position_at_end(entry);
        let param = |at: u32| finish.get_nth_param(at).expect("declared with it");
        let members = param(0).into_pointer_value();
        let count = param(1).into_int_value();
        let out = param(2).into_pointer_value();
        let decided_by = param(3).into_int_value();
        let value = match together {
            Together::All | Together::AllSettled => {
                self.given_by_every(members, count, decided_by, each, gives)?
            }
            Together::Race => self.given_by_member(members, decided_by, each)?,
            Together::Timeout => self.given_in_time(members, decided_by, each, gives)?,
        };
        if let Some(value) = value {
            self.builder.build_store(out, value)?;
        }
        self.builder.build_return(None)?;

        let failed = match (together, self.types.outcome(each)) {
            (Together::All, Some(outcome)) => {
                let ty = self.context.i8_type().fn_type(&[pointer.into()], false);
                let failed =
                    self.module
                        .add_function("jolt.group.failed", ty, Some(Linkage::Internal));
                let entry = self.context.append_basic_block(failed, "entry");
                self.builder.position_at_end(entry);
                let given = failed.get_first_param().expect("declared with it");
                let given = self.builder.build_load(
                    self.llvm_type(each),
                    given.into_pointer_value(),
                    "",
                )?;
                let worked = self.worked(given, each, outcome)?;
                let failed_one = self.builder.build_not(worked, "failed")?;
                let byte = self.context.i8_type();
                let failed_one = self.builder.build_int_z_extend(failed_one, byte, "")?;
                self.builder.build_return(Some(&failed_one))?;
                Some(failed)
            }
            _ => None,
        };

        let let_go = match gives {
            Type::Void => None,
            gives if !self.is_held(gives) => None,
            gives => {
                let ty = nothing.fn_type(&[pointer.into()], false);
                let let_go =
                    self.module
                        .add_function("jolt.group.let_go", ty, Some(Linkage::Internal));
                let entry = self.context.append_basic_block(let_go, "entry");
                self.builder.position_at_end(entry);
                let kept = let_go.get_first_param().expect("declared with it");
                let kept = self.builder.build_load(
                    self.llvm_type(gives),
                    kept.into_pointer_value(),
                    "",
                )?;
                self.end(kept, gives)?;
                self.builder.build_return(None)?;
                Some(let_go)
            }
        };
        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        let code = GroupCode {
            failed,
            finish,
            let_go,
        };
        self.groups.insert((together, each), code);
        Ok(code)
    }

    /// What the task numbered `at` of `members` gave, an `each`, which
    /// moves out of the task. `None` where a task gives nothing.
    fn given_by_member(
        &mut self,
        members: PointerValue<'ctx>,
        at: IntValue<'ctx>,
        each: Type,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        if each == Type::Void {
            return Ok(None);
        }
        let pointer = self.context.ptr_type(AddressSpace::default());
        // SAFETY: the runtime passes the number of one of the tasks.
        let slot = unsafe { self.builder.build_gep(pointer, members, &[at], "member")? };
        let member = self.builder.build_load(pointer, slot, "member")?;
        let given = self.task_value_place(member.into_pointer_value(), each)?;
        let given = self
            .builder
            .build_load(self.llvm_type(each), given, "given")?;
        Ok(Some(given))
    }

    /// What a group that waits for every one of its `count` tasks gives:
    /// what each gave, in the order the tasks are written. Where a task
    /// can fail, it is the `Result` that holds those values, or the
    /// error of the task `decided_by` where that is one of them.
    fn given_by_every(
        &mut self,
        members: PointerValue<'ctx>,
        count: IntValue<'ctx>,
        decided_by: IntValue<'ctx>,
        each: Type,
        gives: Type,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let function = self.function();
        let (Some(sides), Some(made)) = (self.types.outcome(each), self.types.outcome(gives))
        else {
            return self.values_of_every(members, count, each, gives, None);
        };
        let failed = self.context.append_basic_block(function, "failed");
        let worked = self.context.append_basic_block(function, "worked");
        let zero = self.size_type.const_zero();
        let none_failed =
            self.builder
                .build_int_compare(IntPredicate::SLT, decided_by, zero, "none_failed")?;
        self.builder
            .build_conditional_branch(none_failed, worked, failed)?;

        self.builder.position_at_end(failed);
        let result = self.given_by_member(members, decided_by, each)?;
        let result = result.expect("a `Result` is a value");
        let error = self.held_in(result, each, sides.err, self.tree.result_field("error"))?;
        let object = self.outcome_object(made.err, false, Some(error))?;
        let object = self.widen(object, made.err, gives)?;
        let out = function.get_nth_param(2).expect("declared with it");
        self.builder.build_store(out.into_pointer_value(), object)?;
        self.builder.build_return(None)?;

        self.builder.position_at_end(worked);
        let field = self.tree.result_field("value");
        let values =
            self.values_of_every(members, count, each, made.value, Some((sides.ok, field)))?;
        let object = self.outcome_object(made.ok, true, values)?;
        Ok(Some(self.widen(object, made.ok, gives)?))
    }

    /// An array, of the type `array`, of what each of the `count` tasks
    /// gave, in order: the value itself, or with `held` the field of
    /// that name in the side of the `Result` the task gave. `None` where
    /// there is no value to keep.
    fn values_of_every(
        &mut self,
        members: PointerValue<'ctx>,
        count: IntValue<'ctx>,
        each: Type,
        array: Type,
        held: Option<(Type, crate::syntax::Symbol)>,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        if array == Type::Void {
            return Ok(None);
        }
        let function = self.function();
        let pointer = self.context.ptr_type(AddressSpace::default());
        let place = self.room_of(pointer)?;
        self.builder.build_store(place, pointer.const_null())?;
        let at = self.room_of(self.size_type)?;
        self.builder.build_store(at, self.size_type.const_zero())?;
        let test = self.context.append_basic_block(function, "test");
        let next = self.context.append_basic_block(function, "next");
        let end = self.context.append_basic_block(function, "end");
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(test);
        let index = self.builder.build_load(self.size_type, at, "index")?;
        let index = index.into_int_value();
        let more = self
            .builder
            .build_int_compare(IntPredicate::ULT, index, count, "more")?;
        self.builder.build_conditional_branch(more, next, end)?;

        self.builder.position_at_end(next);
        let given = self.given_by_member(members, index, each)?;
        let given = given.expect("a task that gives nothing leaves no array");
        let value = match held {
            Some((side, field)) => self.held_in(given, each, side, field)?,
            None => given,
        };
        self.push(place, array, value)?;
        let one = self.size_type.const_int(1, false);
        let after = self.builder.build_int_add(index, one, "next")?;
        self.builder.build_store(at, after)?;
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(end);
        Ok(Some(self.builder.build_load(pointer, place, "values")?))
    }

    /// What `timeout` gives, a `gives`: the `Result` that holds what its
    /// task gave, where that was done first, and the error it is declared
    /// with where the time ran out.
    fn given_in_time(
        &mut self,
        members: PointerValue<'ctx>,
        decided_by: IntValue<'ctx>,
        each: Type,
        gives: Type,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let function = self.function();
        let made = self.types.outcome(gives);
        let made = made.expect("`timeout` gives a `Result`");
        let in_time = self.context.append_basic_block(function, "in_time");
        let late = self.context.append_basic_block(function, "late");
        let zero = self.size_type.const_zero();
        let is_task =
            self.builder
                .build_int_compare(IntPredicate::EQ, decided_by, zero, "in_time")?;
        self.builder
            .build_conditional_branch(is_task, in_time, late)?;

        self.builder.position_at_end(late);
        let error = self.llvm_type(made.error).const_zero();
        let object = self.outcome_object(made.err, false, Some(error))?;
        let object = self.widen(object, made.err, gives)?;
        let out = function.get_nth_param(2).expect("declared with it");
        self.builder.build_store(out.into_pointer_value(), object)?;
        self.builder.build_return(None)?;

        self.builder.position_at_end(in_time);
        let value = self.given_by_member(members, zero, each)?;
        let object = self.outcome_object(made.ok, true, value)?;
        Ok(Some(self.widen(object, made.ok, gives)?))
    }
}
