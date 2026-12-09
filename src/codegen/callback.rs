//! Functions as values: what a call is passed where it takes a function,
//! and a call through a parameter that holds one.
// ownership #6

use inkwell::AddressSpace;
use inkwell::module::Linkage;
use inkwell::types::{BasicMetadataTypeEnum, BasicType, StructType};
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, PointerValue};

use crate::names::Definition;
use crate::syntax::{Argument, ExprId, FunctionId};
use crate::types::{Callable, Type};

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    /// The function `argument` passes where a `callable` is taken: the
    /// address of code that calls it as one, and the places of the
    /// variables it uses from around it.
    pub(super) fn function_value(
        &mut self,
        argument: ExprId,
        callable: Callable,
    ) -> Built<BasicValueEnum<'ctx>> {
        let Some(function) = self.names.function_passed(self.tree, argument) else {
            // A function that was passed here is passed on as it is.
            return self.value(argument);
        };
        let code = self.passed_as(function, callable)?;
        let pointer = self.context.ptr_type(AddressSpace::default());
        let used = self.names.captures(function);
        let places = if used.is_empty() {
            pointer.const_null()
        } else {
            let places_type = self.places_type(used.len());
            let places = self.room_of(places_type)?;
            for (index, variable) in used.iter().enumerate() {
                let place =
                    self.builder
                        .build_struct_gep(places_type, places, index as u32, "place")?;
                self.builder.build_store(place, self.variables[variable])?;
            }
            places
        };
        let value = self.llvm_type(Type::Function(callable)).into_struct_type();
        let value = self
            .builder
            .build_insert_value(value.get_undef(), code, 0, "function")?;
        let value = self
            .builder
            .build_insert_value(value, places, 1, "function")?;
        Ok(value.into_struct_value().into())
    }

    /// The places of `count` variables, one after the other.
    fn places_type(&self, count: usize) -> StructType<'ctx> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        self.context
            .struct_type(&vec![pointer.into(); count], false)
    }

    /// How a function of the type `callable` is called: with what the
    /// type says it takes, then the places of the variables it uses.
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

    /// The address of the code that calls `function` the way a `callable`
    /// is called. A function may take fewer values than a `callable` is
    /// passed, and give a value where a `callable` gives none.
    fn passed_as(&mut self, function: FunctionId, callable: Callable) -> Built<PointerValue<'ctx>> {
        if let Some(code) = self.passed.get(&(function, callable)) {
            return Ok(code.as_global_value().as_pointer_value());
        }
        let ty = self.callable_type(callable);
        let code = self
            .module
            .add_function("jolt.passed", ty, Some(Linkage::Internal));
        self.passed.insert((function, callable), code);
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
        let used = self.names.captures(function).len();
        let places_type = self.places_type(used);
        let places = param(wanted.params.len()).into_pointer_value();
        let pointer = self.context.ptr_type(AddressSpace::default());
        for index in 0..used {
            let place =
                self.builder
                    .build_struct_gep(places_type, places, index as u32, "place")?;
            values.push(self.builder.build_load(pointer, place, "place")?.into());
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
                    self.release(given, self.types.result(function))?;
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

    /// Writes a call of the function that `callee`, a parameter, holds.
    pub(super) fn call_passed(
        &mut self,
        callee: ExprId,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let Some(Definition::Variable(variable)) = self.names.definition(callee) else {
            unreachable!("the checker accepts only a call of a function");
        };
        let ty = self.types.variable(variable);
        let Type::Function(callable) = ty else {
            unreachable!("the checker accepts only a call of a function");
        };
        let held = self
            .builder
            .build_load(self.llvm_type(ty), self.variables[&variable], "function")?
            .into_struct_value();
        let code = self.builder.build_extract_value(held, 0, "code")?;
        let places = self.builder.build_extract_value(held, 1, "places")?;
        let params = self.types.callable(callable).params.clone();
        let (mut values, lent) = self.arguments(&params, args)?;
        values.push(places.into());
        let call = self.builder.build_indirect_call(
            self.callable_type(callable),
            code.into_pointer_value(),
            &values,
            "",
        )?;
        for argument in lent {
            self.take_back(argument)?;
        }
        Ok(call.try_as_basic_value().basic())
    }
}
