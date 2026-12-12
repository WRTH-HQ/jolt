//! `isolate`: running a function, plain or `async`, with crash containment.
//!
//! A plain function runs synchronously through `jolt_isolate_run` and returns
//! `Result<T, CrashError>`. An `async` function (or a function returning a
//! `Promise`) runs as an isolated task registered with `jolt_task_isolate`
//! and returns `Promise<Result<T, CrashError>>`.
// errors #containing-a-bug-to-one-task

use inkwell::module::Linkage;
use inkwell::types::{BasicMetadataTypeEnum, BasicTypeEnum};
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, FunctionValue};
use inkwell::{AddressSpace, IntPredicate};

use jolt_sema::types::{Callable, Type};
use jolt_syntax::syntax::{Argument, ExprId, FunctionId};

use super::generator::{Built, Generator};
use super::task::Held;

/// An async isolated wrapper task waiting to be defined after user functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct IsolatedTask {
    pub target: IsolatedTarget,
    pub result_ty: Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum IsolatedTarget {
    Function(FunctionId),
    Held(Callable),
}

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn isolated(
        &mut self,
        id: ExprId,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.of(id);
        let value = args[0].value;
        match ty {
            Type::Promise(promise) => {
                let result_ty = self.types.awaited(promise);
                self.isolated_async(id, value, result_ty)
            }
            result_ty => self.isolated_sync(value, result_ty),
        }
    }

    fn isolated_sync(&mut self, value: ExprId, result_ty: Type) -> Built<BasicValueEnum<'ctx>> {
        let outcome = self
            .types
            .outcome(result_ty)
            .expect("sync isolate returns a Result");
        let pointer = self.context.ptr_type(AddressSpace::default());
        let (trampoline, env_ptr, held_temp) = match self.names.function_passed(self.tree, value) {
            Some(function) => {
                let used = self.names.captures(function);
                let env_ptr = if used.is_empty() {
                    pointer.const_null()
                } else {
                    let fields: Vec<BasicTypeEnum> = vec![pointer.into(); used.len()];
                    let env_ty = self.context.struct_type(&fields, false);
                    let env = self.room_of(env_ty)?;
                    for (index, variable) in used.iter().enumerate() {
                        let slot =
                            self.builder
                                .build_struct_gep(env_ty, env, index as u32, "cap")?;
                        self.builder.build_store(slot, self.variables[variable])?;
                    }
                    env
                };
                let trampoline = self.isolated_sync_trampoline_fn(function, outcome.value)?;
                (trampoline, env_ptr, None)
            }
            None => {
                let fn_ty = self.types.of(value);
                let Type::Function(callable) = fn_ty else {
                    unreachable!("the checker accepts only a function for `isolate`");
                };
                let held = self.value(value)?;
                let env = self.room(fn_ty)?;
                self.builder.build_store(env, held)?;
                let trampoline = self.isolated_sync_trampoline_held(callable, outcome.value)?;
                (trampoline, env, Some((held, fn_ty)))
            }
        };

        let out_ptr = if outcome.value == Type::Void {
            pointer.const_null()
        } else {
            self.room(outcome.value)?
        };
        let err_place = self.room_of(self.string_type)?;
        let ok_byte = self.builder.build_call(
            self.runtime.isolate_run,
            &[
                trampoline.as_global_value().as_pointer_value().into(),
                env_ptr.into(),
                out_ptr.into(),
                err_place.into(),
            ],
            "isolated",
        )?;
        let ok_byte = ok_byte
            .try_as_basic_value()
            .expect_basic("`jolt_isolate_run` returns a byte")
            .into_int_value();
        if let Some((held, fn_ty)) = held_temp {
            self.release(held, fn_ty)?;
        }

        let succeeded = self.builder.build_int_compare(
            IntPredicate::NE,
            ok_byte,
            self.context.i8_type().const_zero(),
            "ok",
        )?;
        let function = self.function();
        let ok_block = self.context.append_basic_block(function, "isolate_ok");
        let err_block = self.context.append_basic_block(function, "isolate_err");
        let after = self.context.append_basic_block(function, "isolate_after");
        let result_place = self.room(result_ty)?;
        self.builder
            .build_conditional_branch(succeeded, ok_block, err_block)?;

        self.builder.position_at_end(ok_block);
        let ok_val = if outcome.value == Type::Void {
            None
        } else {
            Some(
                self.builder
                    .build_load(self.llvm_type(outcome.value), out_ptr, "val")?,
            )
        };
        let ok_obj = self.outcome_object(outcome.ok, true, ok_val)?;
        let ok_union = self.widen(ok_obj, outcome.ok, result_ty)?;
        self.builder.build_store(result_place, ok_union)?;
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(err_block);
        let msg = self
            .builder
            .build_load(self.string_type, err_place, "msg")?;
        let err_union = self.crash_result_union(result_ty, msg)?;
        self.builder.build_store(result_place, err_union)?;
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        self.builder
            .build_load(self.llvm_type(result_ty), result_place, "result")
    }

    fn isolated_sync_trampoline_fn(
        &mut self,
        function: FunctionId,
        gives: Type,
    ) -> Built<FunctionValue<'ctx>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let ty = self
            .context
            .void_type()
            .fn_type(&[pointer.into(), pointer.into()], false);
        let trampoline = self
            .module
            .add_function("jolt.isolate.body", ty, Some(Linkage::Internal));
        let outside = self.builder.get_insert_block();
        let entry = self.context.append_basic_block(trampoline, "entry");
        self.builder.position_at_end(entry);

        let env = trampoline
            .get_nth_param(0)
            .expect("declared with env")
            .into_pointer_value();
        let out = trampoline
            .get_nth_param(1)
            .expect("declared with out")
            .into_pointer_value();
        let used = self.names.captures(function);
        let mut call_args: Vec<BasicMetadataValueEnum> = Vec::with_capacity(used.len());
        if !used.is_empty() {
            let fields: Vec<BasicTypeEnum> = vec![pointer.into(); used.len()];
            let env_ty = self.context.struct_type(&fields, false);
            for index in 0..used.len() {
                let slot = self
                    .builder
                    .build_struct_gep(env_ty, env, index as u32, "cap")?;
                let ptr = self.builder.build_load(pointer, slot, "ptr")?;
                call_args.push(ptr.into());
            }
        }
        let call = self
            .builder
            .build_call(self.functions[&function], &call_args, "")?;
        if gives != Type::Void {
            let given = call
                .try_as_basic_value()
                .expect_basic("non-void isolated function returns a value");
            let val = if self.types.returns_place(function) {
                let loaded = self.builder.build_load(
                    self.llvm_type(gives),
                    given.into_pointer_value(),
                    "val",
                )?;
                self.retain(loaded, gives)?;
                loaded
            } else {
                given
            };
            self.builder.build_store(out, val)?;
        }
        self.builder.build_return(None)?;
        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        Ok(trampoline)
    }

    fn isolated_sync_trampoline_held(
        &mut self,
        callable: Callable,
        gives: Type,
    ) -> Built<FunctionValue<'ctx>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let ty = self
            .context
            .void_type()
            .fn_type(&[pointer.into(), pointer.into()], false);
        let trampoline = self
            .module
            .add_function("jolt.isolate.held", ty, Some(Linkage::Internal));
        let outside = self.builder.get_insert_block();
        let entry = self.context.append_basic_block(trampoline, "entry");
        self.builder.position_at_end(entry);

        let env = trampoline
            .get_nth_param(0)
            .expect("declared with env")
            .into_pointer_value();
        let out = trampoline
            .get_nth_param(1)
            .expect("declared with out")
            .into_pointer_value();
        let fn_ty = self.llvm_type(Type::Function(callable));
        let held = self.builder.build_load(fn_ty, env, "held")?;
        let given = self.call_held_with(held.into_struct_value(), callable, &[])?;
        if gives != Type::Void {
            let val = given.expect("non-void isolated function returns a value");
            self.builder.build_store(out, val)?;
        }
        self.builder.build_return(None)?;
        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        Ok(trampoline)
    }

    fn isolated_async(
        &mut self,
        id: ExprId,
        value: ExprId,
        result_ty: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        let lends = self.awaited_calls_contains(id);
        let flag = self.context.bool_type();
        let goes_on = flag.const_int(u64::from(!lends), false);
        let Some(function) = self.names.function_passed(self.tree, value) else {
            let Type::Function(callable) = self.types.of(value) else {
                unreachable!("the checker accepts only a function for `isolate`");
            };
            let task_key = IsolatedTask {
                target: IsolatedTarget::Held(callable),
                result_ty,
            };
            let code = self.isolated_task_code(task_key);
            let (place, lent) = self.lend(value)?;
            let task =
                self.builder
                    .build_call(code, &[place.into(), goes_on.into()], "isolated_task")?;
            if lends {
                self.lent_to_task.push(lent);
                self.held.push(Held::Lent(lent));
            } else {
                self.hand_over(lent)?;
                self.emptied_after(value)?;
            }
            return Ok(task.try_as_basic_value().expect_basic("a task is returned"));
        };
        let task_key = IsolatedTask {
            target: IsolatedTarget::Function(function),
            result_ty,
        };
        let code = self.isolated_task_code(task_key);
        let used = self.names.captures(function).iter();
        let mut values: Vec<BasicMetadataValueEnum> = used
            .map(|variable| self.variables[variable].into())
            .collect();
        values.push(goes_on.into());
        let task = self.builder.build_call(code, &values, "isolated_task")?;
        if !lends {
            self.given_to_task(value, self.names.captures(function))?;
        }
        Ok(task.try_as_basic_value().expect_basic("a task is returned"))
    }

    fn awaited_calls_contains(&self, id: ExprId) -> bool {
        self.awaited_call == Some(id)
    }

    fn isolated_task_code(&mut self, key: IsolatedTask) -> FunctionValue<'ctx> {
        if let Some(&code) = self.isolated_tasks.get(&key) {
            return code;
        }
        let pointer = self.context.ptr_type(AddressSpace::default());
        let places = self.isolated_worked_with(key.target).len();
        let places = std::iter::repeat_n(pointer.into(), places);
        let params: Vec<BasicMetadataTypeEnum> =
            places.chain([self.context.bool_type().into()]).collect();
        let ty = pointer.fn_type(&params, false);
        let code = self
            .module
            .add_function("jolt.isolate.task", ty, Some(Linkage::Internal));
        self.isolated_tasks.insert(key, code);
        self.isolated_unwritten.push(key);
        code
    }

    fn isolated_worked_with(&self, target: IsolatedTarget) -> Vec<Type> {
        match target {
            IsolatedTarget::Function(function) => self
                .names
                .captures(function)
                .iter()
                .map(|&variable| self.types.variable(variable))
                .collect(),
            IsolatedTarget::Held(callable) => vec![Type::Function(callable)],
        }
    }

    pub(super) fn write_isolated(&mut self) -> Built<()> {
        while let Some(key) = self.isolated_unwritten.pop() {
            self.define_isolated(key)?;
        }
        Ok(())
    }

    fn define_isolated(&mut self, key: IsolatedTask) -> Built<()> {
        let code = self.isolated_tasks[&key];
        let result_ty = key.result_ty;
        let outcome = self
            .types
            .outcome(result_ty)
            .expect("isolated task returns a Result");
        let entry = self.context.append_basic_block(code, "entry");
        self.builder.position_at_end(entry);
        self.variables.clear();
        self.scopes.clear();
        self.made.clear();
        self.armed.clear();
        self.held.clear();
        self.borrowed_result = None;
        self.making = None;
        self.returning = result_ty;

        self.task_begin(result_ty)?;
        let handle = self.task_handle();
        let on_crash = self.isolated_crash_handler(result_ty)?;
        self.builder.build_call(
            self.runtime.task_isolate,
            &[
                handle.into(),
                on_crash.as_global_value().as_pointer_value().into(),
            ],
            "",
        )?;
        self.enter();
        let goes_on = code
            .get_last_param()
            .expect("declared with goes_on")
            .into_int_value();
        let mut places = Vec::new();
        for (index, ty) in self
            .isolated_worked_with(key.target)
            .into_iter()
            .enumerate()
        {
            let caller = code
                .get_nth_param(index as u32)
                .expect("declared with parameter")
                .into_pointer_value();
            places.push(self.task_parameter(caller, ty, goes_on)?);
        }
        self.task_waits_to_start(None)?;

        let inner_val = match key.target {
            IsolatedTarget::Function(function) => {
                let mut values: Vec<BasicMetadataValueEnum> =
                    places.iter().map(|&place| place.into()).collect();
                let is_async = self.tree.function(function).is_async;
                if is_async {
                    let flag = self.context.bool_type();
                    values.push(flag.const_zero().into());
                    values.push(flag.const_zero().into());
                }
                let call = self
                    .builder
                    .build_call(self.functions[&function], &values, "")?;
                let promise = call
                    .try_as_basic_value()
                    .expect_basic("async function returns a promise")
                    .into_pointer_value();
                self.waited_for(promise, outcome.value)?
            }
            IsolatedTarget::Held(callable) => {
                let ty = self.llvm_type(Type::Function(callable));
                let held = self.builder.build_load(ty, places[0], "held")?;
                let promise = self
                    .call_held_with(held.into_struct_value(), callable, &[])?
                    .expect("async function returns a promise")
                    .into_pointer_value();
                self.waited_for(promise, outcome.value)?
            }
        };

        let ok_obj = self.outcome_object(outcome.ok, true, inner_val)?;
        let ok_union = self.widen(ok_obj, outcome.ok, result_ty)?;
        self.leave()?;
        self.give_back(Some(ok_union))?;
        self.task_end()
    }

    fn isolated_crash_handler(&mut self, result_ty: Type) -> Built<FunctionValue<'ctx>> {
        if let Some(&handler) = self.isolated_crash_handlers.get(&result_ty) {
            return Ok(handler);
        }
        let pointer = self.context.ptr_type(AddressSpace::default());
        let ty = self
            .context
            .void_type()
            .fn_type(&[pointer.into(), pointer.into()], false);
        let handler = self
            .module
            .add_function("jolt.isolate.crash", ty, Some(Linkage::Internal));
        self.isolated_crash_handlers.insert(result_ty, handler);
        let outside = self.builder.get_insert_block();
        let entry = self.context.append_basic_block(handler, "entry");
        self.builder.position_at_end(entry);

        let task = handler
            .get_nth_param(0)
            .expect("declared with task")
            .into_pointer_value();
        let msg_ptr = handler
            .get_nth_param(1)
            .expect("declared with message")
            .into_pointer_value();
        let msg = self.builder.build_load(self.string_type, msg_ptr, "msg")?;
        let err_union = self.crash_result_union(result_ty, msg)?;
        let dst = self.task_value_place(task, result_ty)?;
        self.builder.build_store(dst, err_union)?;
        self.builder.build_return(None)?;

        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        Ok(handler)
    }

    fn crash_result_union(
        &mut self,
        result_ty: Type,
        message: BasicValueEnum<'ctx>,
    ) -> Built<BasicValueEnum<'ctx>> {
        let outcome = self
            .types
            .outcome(result_ty)
            .expect("isolate returns a Result");
        let Type::Object(crash_obj) = outcome.error else {
            unreachable!("CrashError is an object type");
        };
        let crash_struct = self.object_type(crash_obj).get_undef();
        let crash_val = self
            .builder
            .build_insert_value(crash_struct, message, 0, "crash")?;
        let err_obj = self.outcome_object(
            outcome.err,
            false,
            Some(crash_val.into_struct_value().into()),
        )?;
        self.widen(err_obj, outcome.err, result_ty)
    }
}
