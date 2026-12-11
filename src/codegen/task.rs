//! Tasks: an `async` function is compiled as a coroutine, and a promise
//! is the address of the block its coroutine keeps its variables in.
//!
//! A call of the function runs it up to the first place it waits at and
//! returns the promise. `await` on a promise takes the value its task
//! gives, after stopping the task that waits until that value is there.
//! A task that is let go of where it waits is ended early: the code goes
//! on from the stop to let go of everything the task holds, as a
//! `return` there would.
// concurrency #starting-tasks

use inkwell::basic_block::BasicBlock;
use inkwell::types::StructType;
use inkwell::values::{BasicValueEnum, IntValue, PointerValue};
use inkwell::{AddressSpace, IntPredicate};

use crate::syntax::{Expr, ExprId, FunctionId};
use crate::types::Type;

use super::coroutine::Token;
use super::generator::{Built, Generator};
use super::object::Lent;

/// The coroutine of the `async` function being written.
pub(super) struct Task<'ctx> {
    id: Token,
    /// The address its caller knows the task by.
    handle: PointerValue<'ctx>,
    /// Where the task keeps what its owner reaches: what the runtime
    /// notes of it, and the value it gives.
    kept: PointerValue<'ctx>,
    /// The type of the value the task gives.
    gives: Type,
    /// Where the code goes once the value is written: the last stop.
    done: BasicBlock<'ctx>,
    /// Where the code goes to free the block of the task.
    freed: BasicBlock<'ctx>,
    /// Where the code goes to return to whoever called or went on with
    /// the task.
    left: BasicBlock<'ctx>,
}

/// A value that an expression has worked out and not yet used.
#[derive(Clone, Copy)]
pub(super) enum Held<'ctx> {
    Value(BasicValueEnum<'ctx>, Type),
    /// What is kept at a place that no scope lets go of.
    Kept(PointerValue<'ctx>, Type),
    /// A text that is being put together.
    Text(PointerValue<'ctx>),
    /// What a call lent the task that the expression waits for.
    Lent(Lent<'ctx>),
}

/// How far into the block of a task what it keeps for its owner starts:
/// after the two addresses LLVM keeps there.
const KEPT_AT: u64 = 16;

impl<'ctx> Generator<'ctx, '_> {
    /// How a task lays out what it keeps for its owner: four words that
    /// the runtime notes the task in, then the value the task gives.
    fn task_layout(&self, gives: Type) -> StructType<'ctx> {
        let noted = self.context.i64_type().array_type(4);
        match gives {
            Type::Void => self.context.struct_type(&[noted.into()], false),
            gives => self
                .context
                .struct_type(&[noted.into(), self.llvm_type(gives)], false),
        }
    }

    /// Where the task at `task` keeps the value it gives, a `gives`.
    pub(super) fn task_value_place(
        &self,
        task: PointerValue<'ctx>,
        gives: Type,
    ) -> Built<PointerValue<'ctx>> {
        let byte = self.context.i8_type();
        let at = self.context.i64_type().const_int(KEPT_AT, false);
        // SAFETY: what a task keeps for its owner follows the two
        // addresses at the start of its block.
        let kept = unsafe { self.builder.build_gep(byte, task, &[at], "kept")? };
        self.builder
            .build_struct_gep(self.task_layout(gives), kept, 1, "given")
    }

    /// What a `return` in the function `id` gives: for an `async`
    /// function, what its task gives.
    pub(super) fn returned_by(&self, id: FunctionId) -> Type {
        match self.types.result(id) {
            Type::Promise(promise) if self.tree.function(id).is_async => {
                self.types.awaited(promise)
            }
            result => result,
        }
    }

    /// Starts the coroutine of the `async` function `id`, at the start
    /// of its code: the block of the task is made, and the runtime notes
    /// the task.
    pub(super) fn task_begin(&mut self, gives: Type) -> Built<()> {
        let function = self.function();
        self.mark_coroutine(function);
        let pointer = self.context.ptr_type(AddressSpace::default());
        let kept = self.builder.build_alloca(self.task_layout(gives), "task")?;
        let kept_instruction = kept.as_instruction();
        let kept_instruction = kept_instruction.expect("room is made by an instruction");
        kept_instruction
            .set_alignment(16)
            .expect("16 is a power of two");
        let coroutine = self.coroutine_id(kept);
        let needs_room = self.coroutine_needs_room(coroutine);
        let entry = self.builder.get_insert_block().expect("inside a function");
        let make = self.context.append_basic_block(function, "make");
        let begin = self.context.append_basic_block(function, "begin");
        self.builder
            .build_conditional_branch(needs_room, make, begin)?;

        self.builder.position_at_end(make);
        let size = self.coroutine_size();
        let made = self
            .builder
            .build_call(self.runtime.task_room, &[size.into()], "room")?;
        let made = made
            .try_as_basic_value()
            .expect_basic("`jolt_task_room` returns the room");
        self.builder.build_unconditional_branch(begin)?;

        self.builder.position_at_end(begin);
        let room = self.builder.build_phi(pointer, "room")?;
        room.add_incoming(&[(&pointer.const_null(), entry), (&made, make)]);
        let room = room.as_basic_value().into_pointer_value();
        let handle = self.coroutine_begin(coroutine, room);
        self.builder
            .build_call(self.runtime.task_begin, &[handle.into()], "")?;
        let done = self.context.append_basic_block(function, "done");
        let freed = self.context.append_basic_block(function, "freed");
        let left = self.context.append_basic_block(function, "left");
        self.task = Some(Task {
            id: coroutine,
            handle,
            kept,
            gives,
            done,
            freed,
            left,
        });
        Ok(())
    }

    /// Where a parameter of an `async` function is kept, where its
    /// caller keeps it at `caller`. A task that is waited for where it
    /// starts borrows what it is passed, and uses it there. A task that
    /// goes on without its caller holds a copy of its own, which it lets
    /// go of when it ends: `owns` says which of the two this one is.
    pub(super) fn task_parameter(
        &mut self,
        caller: PointerValue<'ctx>,
        ty: Type,
        owns: IntValue<'ctx>,
    ) -> Built<PointerValue<'ctx>> {
        let own = self.room(ty)?;
        let is_own = self.room_of(self.context.bool_type())?;
        self.builder.build_store(is_own, owns)?;
        let function = self.function();
        let copy = self.context.append_basic_block(function, "copy");
        let after = self.context.append_basic_block(function, "after");
        self.builder.build_conditional_branch(owns, copy, after)?;

        self.builder.position_at_end(copy);
        let held = self
            .builder
            .build_load(self.llvm_type(ty), caller, "passed")?;
        self.retain(held, ty)?;
        self.builder.build_store(own, held)?;
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        if self.is_held(ty) {
            self.made.insert(own, is_own);
            let scope = self.scopes.last_mut();
            scope.expect("inside a function").push((own, ty));
        }
        let place = self.builder.build_select(owns, own, caller, "param")?;
        Ok(place.into_pointer_value())
    }

    /// Whether the task of `function`, which is being written, holds
    /// what it is passed for its parameter number `param` itself. A task
    /// that goes on without its caller does. So does every task for a
    /// parameter its function keeps: the caller lets go of that when the
    /// call returns, which is at the task's first stop and not at its
    /// end.
    pub(super) fn task_owns(&self, function: FunctionId, param: usize) -> IntValue<'ctx> {
        if self.ownership.keeps(function, param) {
            return self.context.bool_type().const_all_ones();
        }
        self.task_goes_on()
    }

    /// Whether the task of the `async` function being written goes on
    /// without its caller: the first of the two things such a function
    /// is passed last.
    pub(super) fn task_goes_on(&self) -> IntValue<'ctx> {
        let function = self.function();
        let goes_on = function.get_nth_param(function.count_params() - 2);
        goes_on
            .expect("an `async` function is passed how its task starts")
            .into_int_value()
    }

    /// Stops the task being written before its first line where `later`
    /// says so, and always where it is `None`: the task is put in the
    /// line of those that can go on, and starts from there as a task of
    /// its own. One that is let go of before its turn never starts.
    pub(super) fn task_waits_to_start(&mut self, later: Option<IntValue<'ctx>>) -> Built<()> {
        let task = self.task.as_ref().expect("inside a task");
        let (handle, freed, left) = (task.handle, task.freed, task.left);
        let function = self.function();
        let byte = self.context.i8_type();
        let wait = self.context.append_basic_block(function, "start_later");
        let never = self.context.append_basic_block(function, "never_started");
        let start = self.context.append_basic_block(function, "start");
        match later {
            Some(later) => self.builder.build_conditional_branch(later, wait, start)?,
            None => self.builder.build_unconditional_branch(wait)?,
        };

        self.builder.position_at_end(wait);
        let save = self.coroutine_save(handle);
        self.builder
            .build_call(self.runtime.task_later, &[handle.into()], "")?;
        let how = self.coroutine_suspend(save, false);
        self.builder.build_switch(
            how,
            left,
            &[
                (byte.const_zero(), start),
                (byte.const_int(1, false), never),
            ],
        )?;

        self.builder.position_at_end(never);
        self.release_scopes(0, None)?;
        self.builder.build_unconditional_branch(freed)?;

        self.builder.position_at_end(start);
        Ok(())
    }

    /// Ends the function being written with `value`: a `return` of it,
    /// or, in an `async` function, the value its task gives. The scopes
    /// are let go of before this.
    pub(super) fn give_back(&mut self, value: Option<BasicValueEnum<'ctx>>) -> Built<()> {
        let Some(task) = &self.task else {
            match value {
                Some(value) => self.builder.build_return(Some(&value))?,
                None => self.builder.build_return(None)?,
            };
            return Ok(());
        };
        let (kept, gives, done) = (task.kept, task.gives, task.done);
        if let (Some(value), true) = (value, gives != Type::Void) {
            let given = self
                .builder
                .build_struct_gep(self.task_layout(gives), kept, 1, "given")?;
            self.builder.build_store(given, value)?;
        }
        self.builder.build_unconditional_branch(done)?;
        Ok(())
    }

    /// Writes the ends of the coroutine being written: its last stop,
    /// where its owner finds the value, the freeing of its block, and
    /// the return to whoever called or went on with it.
    pub(super) fn task_end(&mut self) -> Built<()> {
        let Some(task) = self.task.take() else {
            return Ok(());
        };
        let function = self.function();
        let byte = self.context.i8_type();
        let dropped = self.context.append_basic_block(function, "dropped");
        let unread = self.context.append_basic_block(function, "unread");

        // The value is written. From the note on, the task that waits
        // may take it and end this one.
        self.builder.position_at_end(task.done);
        let save = self.coroutine_save(task.handle);
        self.builder
            .build_call(self.runtime.task_finished, &[task.handle.into()], "")?;
        let how = self.coroutine_suspend(save, true);
        self.builder
            .build_switch(how, task.left, &[(byte.const_int(1, false), dropped)])?;

        // A value nobody took is let go of with the task.
        self.builder.position_at_end(dropped);
        let holds = self.builder.build_call(
            self.runtime.task_holds_value,
            &[task.handle.into()],
            "holds",
        )?;
        let holds = holds
            .try_as_basic_value()
            .expect_basic("the runtime answers with a byte")
            .into_int_value();
        let holds =
            self.builder
                .build_int_compare(IntPredicate::NE, holds, byte.const_zero(), "holds")?;
        self.builder
            .build_conditional_branch(holds, unread, task.freed)?;

        self.builder.position_at_end(unread);
        if task.gives != Type::Void && self.is_held(task.gives) {
            let layout = self.task_layout(task.gives);
            let given = self
                .builder
                .build_struct_gep(layout, task.kept, 1, "given")?;
            let value = self
                .builder
                .build_load(self.llvm_type(task.gives), given, "unread")?;
            self.end(value, task.gives)?;
        }
        self.builder.build_unconditional_branch(task.freed)?;

        self.builder.position_at_end(task.freed);
        let room = self.coroutine_room(task.id, task.handle);
        self.builder
            .build_call(self.runtime.task_free, &[room.into()], "")?;
        self.builder.build_unconditional_branch(task.left)?;

        self.builder.position_at_end(task.left);
        self.coroutine_end(task.handle);
        self.builder.build_return(Some(&task.handle))?;
        Ok(())
    }

    /// Writes `await operand`, the expression `id`: the value the task
    /// of the promise gives. The task being written stops until that
    /// value is there. Let go of while it waits, it lets go of the
    /// promise, which ends that task too, and of all it holds.
    pub(super) fn awaited(
        &mut self,
        id: ExprId,
        operand: ExprId,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        // concurrency #A
        // A call that `await` stands right before lends what it is
        // passed.
        if let Expr::Call { .. } = self.tree.expr(operand) {
            self.awaited_call = Some(operand);
        }
        // The tasks started here borrow what their calls lent until they
        // are done or ended. A wait that stands around this one keeps
        // its own loans.
        let so_far = self.held_so_far();
        let around = std::mem::take(&mut self.lent_to_task);
        let promise = self.value(operand)?.into_pointer_value();
        let lent = std::mem::replace(&mut self.lent_to_task, around);
        let value = self.waited_for(promise, self.types.of(id))?;
        self.used(so_far);
        for lent in lent {
            self.take_back(lent)?;
        }
        Ok(value)
    }

    /// Writes the wait for the task of `promise`, which gives a `gives`:
    /// the value, once the task being written has stopped until it is
    /// there. A task that is ended at this stop lets go of the promise,
    /// of what the expression being written holds and of its variables.
    pub(super) fn waited_for(
        &mut self,
        promise: PointerValue<'ctx>,
        gives: Type,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let task = self.task.as_ref();
        let task = task.expect("the checker accepts `await` only in an `async` function");
        let (handle, freed, left) = (task.handle, task.freed, task.left);
        let function = self.function();
        let byte = self.context.i8_type();
        let wait = self.context.append_basic_block(function, "wait");
        let let_go = self.context.append_basic_block(function, "let_go");
        let got = self.context.append_basic_block(function, "got");
        let is_done =
            self.builder
                .build_call(self.runtime.task_done, &[promise.into()], "is_done")?;
        let is_done = is_done
            .try_as_basic_value()
            .expect_basic("the runtime answers with a byte")
            .into_int_value();
        let is_done = self.builder.build_int_compare(
            IntPredicate::NE,
            is_done,
            byte.const_zero(),
            "is_done",
        )?;
        self.builder.build_conditional_branch(is_done, got, wait)?;

        self.builder.position_at_end(wait);
        let save = self.coroutine_save(handle);
        self.builder.build_call(
            self.runtime.task_await,
            &[handle.into(), promise.into()],
            "",
        )?;
        let how = self.coroutine_suspend(save, false);
        self.builder.build_switch(
            how,
            left,
            &[(byte.const_zero(), got), (byte.const_int(1, false), let_go)],
        )?;

        self.builder.position_at_end(let_go);
        self.builder
            .build_call(self.runtime.task_release, &[promise.into()], "")?;
        self.let_go_of_held()?;
        self.release_scopes(0, None)?;
        self.builder.build_unconditional_branch(freed)?;

        self.builder.position_at_end(got);
        let value = match gives {
            Type::Void => None,
            gives => {
                let given = self.task_value_place(promise, gives)?;
                let value = self
                    .builder
                    .build_load(self.llvm_type(gives), given, "awaited")?;
                Some(value)
            }
        };
        self.builder
            .build_call(self.runtime.task_take, &[promise.into()], "")?;
        self.builder
            .build_call(self.runtime.task_release, &[promise.into()], "")?;
        Ok(value)
    }

    /// How many values the expression being written holds so far. What
    /// is held from here on is given up with [`Self::used`].
    pub(super) fn held_so_far(&self) -> usize {
        self.held.len()
    }

    /// Notes that the expression being written holds `value`, a `ty`,
    /// while it works out more.
    pub(super) fn hold(&mut self, value: BasicValueEnum<'ctx>, ty: Type) {
        if self.is_held(ty) {
            self.held.push(Held::Value(value, ty));
        }
    }

    /// Notes that the expression being written holds what is kept at
    /// `place`, a `ty` that no scope lets go of.
    pub(super) fn hold_kept(&mut self, place: PointerValue<'ctx>, ty: Type) {
        if self.is_held(ty) {
            self.held.push(Held::Kept(place, ty));
        }
    }

    /// Notes that the expression being written is putting `text`
    /// together.
    pub(super) fn hold_text(&mut self, text: PointerValue<'ctx>) {
        self.held.push(Held::Text(text));
    }

    /// Notes that what was held since `so_far` has been used: it has
    /// gone into a value, a call or a variable.
    pub(super) fn used(&mut self, so_far: usize) {
        self.held.truncate(so_far);
    }

    /// Notes that what was held since `so_far` has been used, but for
    /// what calls lent their tasks: the `await` that waits for those
    /// tasks ends the loans.
    pub(super) fn used_but_lent(&mut self, so_far: usize) {
        let mut at = 0;
        self.held.retain(|held| {
            at += 1;
            at <= so_far || matches!(held, Held::Lent(_))
        });
    }

    /// Lets go of everything the expression being written holds, where
    /// the code leaves the function from the middle of it.
    pub(super) fn let_go_of_held(&mut self) -> Built<()> {
        for held in self.held.clone().into_iter().rev() {
            match held {
                Held::Value(value, ty) => self.release(value, ty)?,
                Held::Kept(place, ty) => {
                    let value = self.builder.build_load(self.llvm_type(ty), place, "held")?;
                    self.release(value, ty)?;
                }
                Held::Text(text) => {
                    self.builder
                        .build_call(self.runtime.text_drop, &[text.into()], "")?;
                }
                Held::Lent(lent) => self.take_back(lent)?,
            }
        }
        Ok(())
    }

    /// Starts the program in a `main` that is `async`: its task is run,
    /// with every task it starts, until it has given its value, which
    /// this gives.
    // projects #the-program-entry
    pub(super) fn main_task(&mut self) -> Built<Option<BasicValueEnum<'ctx>>> {
        let main = self.main_function();
        // The program waits for the task where it starts it.
        let no = self.context.bool_type().const_zero();
        let task =
            self.builder
                .build_call(self.functions[&main], &[no.into(), no.into()], "main")?;
        let task = task
            .try_as_basic_value()
            .expect_basic("an `async` function returns its task")
            .into_pointer_value();
        self.builder
            .build_call(self.runtime.tasks_run, &[task.into()], "")?;
        let value = match self.returned_by(main) {
            Type::Void => None,
            gives => {
                let given = self.task_value_place(task, gives)?;
                let value = self
                    .builder
                    .build_load(self.llvm_type(gives), given, "given")?;
                Some(value)
            }
        };
        self.builder
            .build_call(self.runtime.task_take, &[task.into()], "")?;
        self.builder
            .build_call(self.runtime.task_release, &[task.into()], "")?;
        Ok(value)
    }

    /// Writes the two functions the runtime goes on with a task and ends
    /// one early by, and tells the runtime of them.
    pub(super) fn tasks_code(&mut self) -> Built<()> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let ty = self.context.void_type().fn_type(&[pointer.into()], false);
        let mut written = Vec::new();
        for (name, instruction) in [
            ("jolt.task.resume", "llvm.coro.resume"),
            ("jolt.task.destroy", "llvm.coro.destroy"),
        ] {
            let function = self.module.add_function(name, ty, None);
            let entry = self.context.append_basic_block(function, "entry");
            let outside = self.builder.get_insert_block();
            self.builder.position_at_end(entry);
            let found = inkwell::intrinsics::Intrinsic::find(instruction);
            let declared = found.and_then(|found| found.get_declaration(&self.module, &[]));
            let declared = declared.expect("LLVM has the coroutine instructions");
            let task = function.get_first_param().expect("declared with one");
            self.builder.build_call(declared, &[task.into()], "")?;
            self.builder.build_return(None)?;
            if let Some(outside) = outside {
                self.builder.position_at_end(outside);
            }
            written.push(function.as_global_value().as_pointer_value());
        }
        self.builder.build_call(
            self.runtime.tasks_code,
            &[written[0].into(), written[1].into()],
            "",
        )?;
        Ok(())
    }
}
