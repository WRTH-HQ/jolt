//! Functions as values: what a call is passed where it takes a function,
//! what a function gives its caller to keep, and a call through a variable
//! that holds a function.
//!
//! A function value is the address of code and the address of a block.
//! The code is called with what the function's type says it takes, then
//! the block. A function passed for the length of a call has a block of
//! the places of the variables it uses. One that is kept has a block of
//! its own, which is counted and holds the variables themselves.
// ownership #6

use inkwell::AddressSpace;
use inkwell::module::Linkage;
use inkwell::types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum, StructType};
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, PointerValue, StructValue};

use jolt_sema::names::{Definition, VariableId};
use jolt_sema::types::{Callable, Type};
use jolt_syntax::syntax::{Argument, ExprId, FunctionId};

use super::generator::{Built, Generator};

/// What the block of a function value holds for each variable the
/// function uses from around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Holds {
    Places,
    Variables,
}

/// How many fields a block that holds variables starts with before the
/// first of them: the count, the size and the code that lets go of what
/// the variables hold, as the runtime lays them out.
const HEADER: u32 = 3;

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn lent_function(
        &mut self,
        argument: FunctionId,
        callable: Callable,
    ) -> Built<BasicValueEnum<'ctx>> {
        let code = self.passed_as(argument, callable, Holds::Places)?;
        let pointer = self.context.ptr_type(AddressSpace::default());
        let used = self.names.captures(argument);
        let places = if used.is_empty() {
            pointer.const_null()
        } else {
            let places_type = self.block_type(used, Holds::Places);
            let places = self.room_of(places_type)?;
            for (index, variable) in used.iter().enumerate() {
                let place =
                    self.builder
                        .build_struct_gep(places_type, places, index as u32, "place")?;
                self.builder.build_store(place, self.variables[variable])?;
            }
            places
        };
        self.function_value(callable, code, places)
    }

    pub(super) fn kept_function(
        &mut self,
        kept: FunctionId,
        callable: Callable,
    ) -> Built<BasicValueEnum<'ctx>> {
        let used = self.names.captures(kept);
        if used.is_empty() {
            return self.lent_function(kept, callable);
        }
        let code = self.passed_as(kept, callable, Holds::Variables)?;
        let block_type = self.block_type(used, Holds::Variables);
        let size = self.target.get_abi_size(&block_type);
        let size = self.size_type.const_int(size, false);
        let dropped = self.dropped(kept)?;
        let made = self.builder.build_call(
            self.runtime.closure_new,
            &[size.into(), dropped.into()],
            "kept",
        )?;
        let made = made.try_as_basic_value().basic();
        let block = made
            .expect("the runtime gives the block")
            .into_pointer_value();
        for (index, &variable) in used.iter().enumerate() {
            let ty = self.types.variable(variable);
            let held =
                self.builder
                    .build_load(self.llvm_type(ty), self.variables[&variable], "held")?;
            self.retain(held, ty)?;
            let place = self.builder.build_struct_gep(
                block_type,
                block,
                HEADER + index as u32,
                "variable",
            )?;
            self.builder.build_store(place, held)?;
        }
        self.function_value(callable, code, block)
    }

    fn function_value(
        &mut self,
        callable: Callable,
        code: PointerValue<'ctx>,
        block: PointerValue<'ctx>,
    ) -> Built<BasicValueEnum<'ctx>> {
        let value = self.llvm_type(Type::Function(callable)).into_struct_type();
        let value = self
            .builder
            .build_insert_value(value.get_undef(), code, 0, "function")?;
        let value = self
            .builder
            .build_insert_value(value, block, 1, "function")?;
        Ok(value.into_struct_value().into())
    }

    fn block_type(&self, used: &[VariableId], holds: Holds) -> StructType<'ctx> {
        let pointer: BasicTypeEnum = self.context.ptr_type(AddressSpace::default()).into();
        let fields: Vec<BasicTypeEnum> = match holds {
            Holds::Places => vec![pointer; used.len()],
            Holds::Variables => {
                let header = [self.size_type.into(), self.size_type.into(), pointer];
                let variables = used.iter();
                let variables =
                    variables.map(|&variable| self.llvm_type(self.types.variable(variable)));
                header.into_iter().chain(variables).collect()
            }
        };
        self.context.struct_type(&fields, false)
    }

    fn dropped(&mut self, kept: FunctionId) -> Built<PointerValue<'ctx>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let address = |code: &Option<inkwell::values::FunctionValue<'ctx>>| match code {
            Some(code) => code.as_global_value().as_pointer_value(),
            None => pointer.const_null(),
        };
        if let Some(code) = self.dropped.get(&kept) {
            return Ok(address(code));
        }
        let used = self.names.captures(kept);
        let types = used.iter().map(|&variable| self.types.variable(variable));
        let types: Vec<Type> = types.collect();
        if !types.iter().any(|&ty| self.holds_counted(ty)) {
            self.dropped.insert(kept, None);
            return Ok(pointer.const_null());
        }
        let ty = self.context.void_type().fn_type(&[pointer.into()], false);
        let code = self
            .module
            .add_function("jolt.dropped", ty, Some(Linkage::Internal));
        self.dropped.insert(kept, Some(code));
        let outside = self.builder.get_insert_block();
        let entry = self.context.append_basic_block(code, "entry");
        self.builder.position_at_end(entry);

        let block_type = self.block_type(used, Holds::Variables);
        let block = code.get_nth_param(0).expect("declared with this parameter");
        let block = block.into_pointer_value();
        for (index, ty) in types.into_iter().enumerate() {
            if !self.holds_counted(ty) {
                continue;
            }
            let place = self.builder.build_struct_gep(
                block_type,
                block,
                HEADER + index as u32,
                "variable",
            )?;
            let held = self.builder.build_load(self.llvm_type(ty), place, "held")?;
            self.release(held, ty)?;
        }
        self.builder.build_return(None)?;
        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        Ok(code.as_global_value().as_pointer_value())
    }

    fn callable_type(&self, callable: Callable) -> inkwell::types::FunctionType<'ctx> {
        let ty = self.types.callable(callable);
        let pointer = self.context.ptr_type(AddressSpace::default());
        let taken = ty.params.iter().map(|&param| self.param_type(param));
        let params: Vec<BasicMetadataTypeEnum> = taken.chain([pointer.into()]).collect();
        match ty.result {
            Type::Void => self.context.void_type().fn_type(&params, false),
            result => self.llvm_type(result).fn_type(&params, false),
        }
    }

    fn passed_as(
        &mut self,
        function: FunctionId,
        callable: Callable,
        holds: Holds,
    ) -> Built<PointerValue<'ctx>> {
        if let Some(code) = self.passed.get(&(function, callable, holds)) {
            return Ok(code.as_global_value().as_pointer_value());
        }
        let ty = self.callable_type(callable);
        let code = self
            .module
            .add_function("jolt.passed", ty, Some(Linkage::Internal));
        self.passed.insert((function, callable, holds), code);
        let outside = self.builder.get_insert_block();
        let entry = self.context.append_basic_block(code, "entry");
        self.builder.position_at_end(entry);

        let wanted = self.types.callable(callable).clone();
        let taken = self.param_types(function).len();
        let param = |index: usize| {
            let param = code.get_nth_param(index as u32);
            param.expect("declared with this parameter")
        };
        let mut values: Vec<BasicMetadataValueEnum> =
            (0..taken).map(|index| param(index).into()).collect();
        let used = self.names.captures(function);
        let block_type = self.block_type(used, holds);
        let block = param(wanted.params.len()).into_pointer_value();
        let pointer = self.context.ptr_type(AddressSpace::default());
        for index in 0..used.len() as u32 {
            // The function takes the place of each variable.
            let place = match holds {
                Holds::Places => {
                    let place = self
                        .builder
                        .build_struct_gep(block_type, block, index, "place")?;
                    self.builder.build_load(pointer, place, "place")?
                }
                Holds::Variables => self
                    .builder
                    .build_struct_gep(block_type, block, HEADER + index, "variable")?
                    .into(),
            };
            values.push(place.into());
        }
        let call = self
            .builder
            .build_call(self.functions[&function], &values, "")?;
        // A function owns each value it is passed, and this one takes
        // only the first of them.
        for (index, &ty) in wanted.params.iter().enumerate().skip(taken) {
            if !self.is_lent(ty) {
                self.release(param(index), ty)?;
            }
        }
        match (wanted.result, call.try_as_basic_value().basic()) {
            (Type::Void, Some(given)) => {
                // ownership #3
                // A borrowed result stays where it is kept.
                if !self.types.returns_borrow(function) {
                    self.end(given, self.types.result(function))?;
                }
                self.builder.build_return(None)?;
            }
            (Type::Void, None) => {
                self.builder.build_return(None)?;
            }
            (_, given) => {
                let given = given.expect("the checker accepts only a function with this result");
                self.builder.build_return(Some(&given))?;
            }
        }
        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        Ok(code.as_global_value().as_pointer_value())
    }

    pub(super) fn call_passed(
        &mut self,
        callee: ExprId,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let Some(Definition::Variable(variable)) = self.names.definition(callee) else {
            unreachable!("the checker accepts only a call of a function");
        };
        let declared = self.types.variable(variable);
        let ty = self.types.of(callee);
        let Type::Function(callable) = ty else {
            unreachable!("the checker accepts only a call of a function");
        };
        let held = self.builder.build_load(
            self.llvm_type(declared),
            self.variables[&variable],
            "function",
        )?;
        let held = self.narrowed(held, declared, ty)?.into_struct_value();
        self.call_held(held, callable, args)
    }

    pub(super) fn call_returned(
        &mut self,
        callee: ExprId,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let ty = self.types.of(callee);
        let Type::Function(callable) = ty else {
            unreachable!("the checker accepts only a call of a function");
        };
        let held = self.value(callee)?;
        let result = self.call_held(held.into_struct_value(), callable, args)?;
        self.release(held, ty)?;
        Ok(result)
    }

    // types #a-part-of-an-array-is-a-view
    pub(super) fn call_held_with(
        &mut self,
        held: StructValue<'ctx>,
        callable: Callable,
        values: &[BasicMetadataValueEnum<'ctx>],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let code = self.builder.build_extract_value(held, 0, "code")?;
        let block = self.builder.build_extract_value(held, 1, "block")?;
        let values = [values, &[block.into()]].concat();
        let call = self.builder.build_indirect_call(
            self.callable_type(callable),
            code.into_pointer_value(),
            &values,
            "",
        )?;
        Ok(call.try_as_basic_value().basic())
    }

    pub(super) fn call_held(
        &mut self,
        held: StructValue<'ctx>,
        callable: Callable,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let code = self.builder.build_extract_value(held, 0, "code")?;
        let block = self.builder.build_extract_value(held, 1, "block")?;
        let params = self.types.callable(callable).params.clone();
        let so_far = self.held_so_far();
        let (mut values, lent) = self.arguments(&params, args)?;
        self.used(so_far);
        values.push(block.into());
        let call = self.builder.build_indirect_call(
            self.callable_type(callable),
            code.into_pointer_value(),
            &values,
            "",
        )?;
        for (_, argument, _) in lent {
            self.take_back(argument)?;
        }
        Ok(call.try_as_basic_value().basic())
    }
}
