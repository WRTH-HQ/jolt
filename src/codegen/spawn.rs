//! `spawn`: a function started as a task of its own.
//!
//! An `async` function is a task already, and `spawn` calls it with the
//! word to start from its first line as a task of its own. Any other
//! function is run by a task written for it here: a coroutine that takes
//! what the function works with, waits for its turn, calls the function
//! and gives what it returns. A function of the file works with the
//! variables it uses from around it, and a function that a variable
//! holds is itself what the task takes.
// concurrency #starting-tasks

use inkwell::AddressSpace;
use inkwell::module::Linkage;
use inkwell::types::BasicMetadataTypeEnum;
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, FunctionValue};

use crate::syntax::{Argument, ExprId, FunctionId};
use crate::types::{Callable, Type};

use super::generator::{Built, Generator};
use super::task::Held;

/// A function that `spawn` runs and that is no task itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Spawned {
    /// A function of the file, which is passed the place of each
    /// variable it uses from around it.
    Function(FunctionId),
    /// A function of this type that a variable holds.
    Held(Callable),
}

impl<'ctx> Generator<'ctx, '_> {
    /// Writes `spawn(function)`, the call `id`: the promise of the task
    /// it starts.
    pub(super) fn spawned(&mut self, id: ExprId, args: &[Argument]) -> Built<BasicValueEnum<'ctx>> {
        // concurrency #A
        // Awaited where it starts, the task works with what is around it
        // where that is kept. Any other takes it along.
        let lends = self.awaited_call == Some(id);
        let flag = self.context.bool_type();
        let goes_on = flag.const_int(u64::from(!lends), false);
        let value = args[0].value;
        let Some(function) = self.names.function_passed(self.tree, value) else {
            let Type::Function(callable) = self.types.of(value) else {
                unreachable!("the checker accepts only a function for `spawn`");
            };
            let code = self.spawned_code(Spawned::Held(callable));
            let (place, lent) = self.lend(value)?;
            let task = self
                .builder
                .build_call(code, &[place.into(), goes_on.into()], "task")?;
            if lends {
                self.lent_to_task.push(lent);
                self.held.push(Held::Lent(lent));
            } else {
                self.hand_over(lent)?;
                self.emptied_after(value)?;
            }
            return Ok(task.try_as_basic_value().expect_basic("a task is returned"));
        };
        let is_async = self.tree.function(function).is_async;
        let code = match is_async {
            true => self.functions[&function],
            false => self.spawned_code(Spawned::Function(function)),
        };
        let used = self.names.captures(function).iter();
        let mut values: Vec<BasicMetadataValueEnum> = used
            .map(|variable| self.variables[variable].into())
            .collect();
        values.push(goes_on.into());
        if is_async {
            values.push(flag.const_all_ones().into());
        }
        let task = self.builder.build_call(code, &values, "task")?;
        if !lends {
            self.given_to_task(value, self.names.captures(function))?;
        }
        Ok(task.try_as_basic_value().expect_basic("a task is returned"))
    }

    /// The code of the task that runs `spawned`. It is passed the place
    /// of each thing the function works with, and then whether the task
    /// goes on without the code that starts it.
    fn spawned_code(&mut self, spawned: Spawned) -> FunctionValue<'ctx> {
        if let Some(&code) = self.spawned.get(&spawned) {
            return code;
        }
        let pointer = self.context.ptr_type(AddressSpace::default());
        let places = self.worked_with(spawned).len();
        let places = std::iter::repeat_n(pointer.into(), places);
        let params: Vec<BasicMetadataTypeEnum> =
            places.chain([self.context.bool_type().into()]).collect();
        let ty = pointer.fn_type(&params, false);
        let code = self
            .module
            .add_function("jolt.spawned", ty, Some(Linkage::Internal));
        self.spawned.insert(spawned, code);
        self.spawned_unwritten.push(spawned);
        code
    }

    /// The types of what the task that runs `spawned` takes: the
    /// variables a function of the file uses, or the function a variable
    /// holds.
    fn worked_with(&self, spawned: Spawned) -> Vec<Type> {
        match spawned {
            Spawned::Function(function) => {
                let used = self.names.captures(function).iter();
                used.map(|&variable| self.types.variable(variable))
                    .collect()
            }
            Spawned::Held(callable) => vec![Type::Function(callable)],
        }
    }

    /// Writes the tasks that `spawn` needs for the functions it was
    /// given, once every function of the program is written.
    pub(super) fn write_spawned(&mut self) -> Built<()> {
        while let Some(spawned) = self.spawned_unwritten.pop() {
            self.define_spawned(spawned)?;
        }
        Ok(())
    }

    fn define_spawned(&mut self, spawned: Spawned) -> Built<()> {
        let code = self.spawned[&spawned];
        let entry = self.context.append_basic_block(code, "entry");
        self.builder.position_at_end(entry);
        self.variables.clear();
        self.scopes.clear();
        self.made.clear();
        self.armed.clear();
        self.held.clear();
        self.borrowed_result = None;
        self.making = None;
        let result = match spawned {
            Spawned::Function(function) => self.types.result(function),
            Spawned::Held(callable) => self.types.callable(callable).result,
        };
        // A function that gives a promise is waited for, so the task
        // gives what that promise gives.
        let gives = match result {
            Type::Promise(promise) => self.types.awaited(promise),
            result => result,
        };
        self.returning = gives;
        self.task_begin(gives)?;
        self.enter();
        let goes_on = code.get_last_param().expect("declared with it");
        let goes_on = goes_on.into_int_value();
        let mut places = Vec::new();
        for (index, ty) in self.worked_with(spawned).into_iter().enumerate() {
            let caller = code.get_nth_param(index as u32);
            let caller = caller.expect("declared with this parameter");
            places.push(self.task_parameter(caller.into_pointer_value(), ty, goes_on)?);
        }
        self.task_waits_to_start(None)?;
        let given = match spawned {
            Spawned::Function(function) => {
                let values: Vec<BasicMetadataValueEnum> =
                    places.iter().map(|&place| place.into()).collect();
                let call = self
                    .builder
                    .build_call(self.functions[&function], &values, "")?;
                let given = call.try_as_basic_value().basic();
                // ownership #3
                // A function that returns one of the variables it uses
                // says where that is kept. The task took the variable
                // along, and what it gives is the caller's to keep.
                match given {
                    Some(place) if self.types.returns_place(function) => {
                        let ty = self.llvm_type(result);
                        let own =
                            self.builder
                                .build_load(ty, place.into_pointer_value(), "given")?;
                        self.retain(own, result)?;
                        Some(own)
                    }
                    given => given,
                }
            }
            Spawned::Held(callable) => {
                let ty = self.llvm_type(Type::Function(callable));
                let held = self.builder.build_load(ty, places[0], "held")?;
                self.call_held_with(held.into_struct_value(), callable, &[])?
            }
        };
        let value = match result {
            Type::Promise(_) => {
                let promise = given.expect("the function returns its promise");
                self.waited_for(promise.into_pointer_value(), gives)?
            }
            Type::Void => None,
            _ => given,
        };
        self.leave()?;
        self.give_back(value)?;
        self.task_end()
    }
}
