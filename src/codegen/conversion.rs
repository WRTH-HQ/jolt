//! LLVM code for a number from text and text from a value: `Number`,
//! `parseFloat`, `parseInt`, `String`, `toString` and `toFixed`, with
//! `NaN`, `Infinity` and what `Number` tells about a number.
// types #numbers

use inkwell::types::BasicMetadataTypeEnum;
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, FloatValue, FunctionValue};
use inkwell::{AddressSpace, FloatPredicate, IntPredicate};

use crate::library;
use crate::syntax::{Argument, ExprId, FunctionId, Name};
use crate::types::Type;

use super::bug::Bug;
use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    /// The number the library has under the name `text`: `NaN` or
    /// `Infinity`.
    pub(super) fn library_value(&self, text: &str) -> BasicValueEnum<'ctx> {
        let number = library::value(text);
        let number = number.expect("the checker accepts only the numbers the library has");
        self.context.f64_type().const_float(number).into()
    }

    /// Writes the call `id` of `name(args)`, a function of the library
    /// that gives a number from text or text from a value.
    pub(super) fn conversion_called(
        &mut self,
        name: &str,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let first = args.first().expect("the checker asks for an argument");
        if name == "String" {
            return self.text_of(first.value);
        }
        let text = self.value(first.value)?;
        let [start, length] = self.string_parts(text)?;
        let number = self.context.f64_type();
        let read = match (name, args.get(1)) {
            ("Number", _) => self.number_given(self.runtime.number_from_text, &[start, length])?,
            ("parseFloat", _) => {
                self.number_given(self.runtime.number_parse_float, &[start, length])?
            }
            ("parseInt", radix) => {
                // A radix of zero stands for none given.
                let radix = match radix {
                    Some(radix) => self.value(radix.value)?,
                    None => number.const_zero().into(),
                };
                let args = [start, length, radix.into()];
                self.number_given(self.runtime.number_parse_int, &args)?
            }
            _ => unreachable!("the checker accepts only the functions that are built"),
        };
        self.release(text, Type::String)?;
        Ok(read.into())
    }

    fn number_given(
        &mut self,
        function: FunctionValue<'ctx>,
        args: &[BasicMetadataValueEnum<'ctx>],
    ) -> Built<FloatValue<'ctx>> {
        let call = self.builder.build_call(function, args, "number")?;
        let number = call
            .try_as_basic_value()
            .expect_basic("the runtime gives a number");
        Ok(number.into_float_value())
    }

    /// The text of the value of `id`, as a template string writes it.
    fn text_of(&mut self, id: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.used_as(id);
        let value = self.value(id)?;
        if ty == Type::String {
            return Ok(value);
        }
        let text = self.new_text()?;
        self.write(self.runtime.text_add, &[text.into()], value, ty)?;
        self.finish(text)
    }

    /// Writes the call `id` of `function`, which the library declares and
    /// the runtime has under the same name. A string goes in as its
    /// address and its size, a number as it is and a `boolean` as a byte.
    /// A string, or one that may be `null`, comes back through a place
    /// the runtime writes it to, after the arguments.
    // projects #the-standard-library
    pub(super) fn runtime_called(
        &mut self,
        id: ExprId,
        function: FunctionId,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let byte = self.context.i8_type();
        let mut given = Vec::new();
        let mut held = Vec::new();
        let mut passed: Vec<BasicMetadataValueEnum> = Vec::new();
        let mut taken: Vec<BasicMetadataTypeEnum> = Vec::new();
        for argument in args {
            let ty = self.types.used_as(argument.value);
            let value = self.value(argument.value)?;
            held.push((value, ty));
            match ty {
                Type::String => {
                    passed.extend(self.string_parts(value)?);
                    taken.push(pointer.into());
                    taken.push(self.size_type.into());
                }
                Type::Boolean => {
                    let value = value.into_int_value();
                    let value = self.builder.build_int_z_extend(value, byte, "byte")?;
                    passed.push(value.into());
                    taken.push(byte.into());
                }
                _ => {
                    passed.push(value.into());
                    taken.push(self.llvm_type(ty).into());
                }
            }
            given.push(ty);
        }
        let result = self.types.of(id);
        let gives_string = matches!(result, Type::String | Type::Optional(_));
        let place = match gives_string {
            true => {
                let place = self.room(result)?;
                passed.push(place.into());
                taken.push(pointer.into());
                Some(place)
            }
            false => None,
        };
        let signature = match result {
            Type::Number => self.context.f64_type().fn_type(&taken, false),
            Type::Boolean => byte.fn_type(&taken, false),
            _ => self.context.void_type().fn_type(&taken, false),
        };
        let name = self.tree.function(function).name;
        let name = name.expect("a function the library declares has a name");
        let name = self.tree.text(name.symbol);
        let declared = self.module.get_function(name);
        let declared = declared.unwrap_or_else(|| self.module.add_function(name, signature, None));
        let call = self.builder.build_call(declared, &passed, "")?;
        for (value, ty) in held {
            self.release(value, ty)?;
        }
        let value = match (result, place) {
            (_, Some(place)) => {
                let llvm = self.llvm_type(result);
                Some(self.builder.build_load(llvm, place, "given")?)
            }
            (Type::Boolean, None) => {
                let answer = call
                    .try_as_basic_value()
                    .expect_basic("the runtime answers with a byte");
                let zero = byte.const_zero();
                let answer = self.builder.build_int_compare(
                    IntPredicate::NE,
                    answer.into_int_value(),
                    zero,
                    "answer",
                )?;
                Some(answer.into())
            }
            (_, None) => call.try_as_basic_value().basic(),
        };
        Ok(value)
    }

    /// Writes `process.argv`, the expression `id`: a new array with what
    /// the program was started with.
    // projects #the-program-entry
    pub(super) fn process_arguments(&mut self, id: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.of(id);
        let pointer = self.context.ptr_type(AddressSpace::default());
        let size = self.size_type;
        let made = self.room_of(pointer)?;
        self.builder.build_store(made, pointer.const_null())?;
        let at = self.room_of(size)?;
        self.builder.build_store(at, size.const_zero())?;
        let argument = self.room(Type::String)?;
        let function = self.function();
        let test = self.context.append_basic_block(function, "test");
        let add = self.context.append_basic_block(function, "add");
        let end = self.context.append_basic_block(function, "end");
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(test);
        let index = self.builder.build_load(size, at, "index")?.into_int_value();
        let given = self.runtime.process_argument;
        let call = self
            .builder
            .build_call(given, &[index.into(), argument.into()], "given")?;
        let is_given = call
            .try_as_basic_value()
            .expect_basic("`jolt_process_argument` returns a byte");
        let zero = self.context.i8_type().const_zero();
        let more = self.builder.build_int_compare(
            IntPredicate::NE,
            is_given.into_int_value(),
            zero,
            "more",
        )?;
        self.builder.build_conditional_branch(more, add, end)?;

        self.builder.position_at_end(add);
        let value = self
            .builder
            .build_load(self.string_type, argument, "argument")?;
        self.push(made, ty, value)?;
        let next = self
            .builder
            .build_int_add(index, size.const_int(1, false), "next")?;
        self.builder.build_store(at, next)?;
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(end);
        self.builder.build_load(pointer, made, "arguments")
    }

    /// Writes `process.exit(args)`: the program ends with the code it is
    /// passed, or with 0.
    // projects #the-program-entry
    pub(super) fn process_exit(&mut self, args: &[Argument]) -> Built<()> {
        let code = match args.first() {
            Some(code) => self.value(code.value)?,
            None => self.context.f64_type().const_zero().into(),
        };
        let exit = self.runtime.process_exit;
        self.builder.build_call(exit, &[code.into()], "")?;
        self.builder.build_unreachable()?;
        // What is written after this never runs, and still needs a block
        // to be written in.
        let never = self.context.append_basic_block(self.function(), "never");
        self.builder.position_at_end(never);
        Ok(())
    }

    /// Writes the call of `Number.name(args)`: a question about a number.
    pub(super) fn number_asked(
        &mut self,
        name: Name,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let asked = args.first().expect("the checker asks for an argument");
        let value = self.value(asked.value)?.into_float_value();
        let number = self.context.f64_type();
        let answer = match self.tree.text(name.symbol) {
            "isNaN" => {
                self.builder
                    .build_float_compare(FloatPredicate::UNO, value, value, "is_nan")?
            }
            // `NaN` is neither below `Infinity` nor above `-Infinity`.
            "isFinite" => {
                let below = self.builder.build_float_compare(
                    FloatPredicate::OLT,
                    value,
                    number.const_float(f64::INFINITY),
                    "below",
                )?;
                let above = self.builder.build_float_compare(
                    FloatPredicate::OGT,
                    value,
                    number.const_float(f64::NEG_INFINITY),
                    "above",
                )?;
                self.builder.build_and(below, above, "is_finite")?
            }
            "isInteger" => {
                let is_integer = self.runtime.number_is_integer;
                let call = self
                    .builder
                    .build_call(is_integer, &[value.into()], "answer")?;
                let answer = call
                    .try_as_basic_value()
                    .expect_basic("`jolt_number_is_integer` returns a byte");
                let zero = self.context.i8_type().const_zero();
                self.builder.build_int_compare(
                    IntPredicate::NE,
                    answer.into_int_value(),
                    zero,
                    "is_integer",
                )?
            }
            _ => unreachable!("the checker accepts only the questions that are built"),
        };
        Ok(answer.into())
    }

    /// Writes the call `id` of `object.name(args)`, where `object` is a
    /// number or a `boolean`: `toString` or `toFixed`.
    pub(super) fn text_method(
        &mut self,
        id: ExprId,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let Some(digits) = args.first() else {
            return self.text_of(object);
        };
        let span = self.tree.expr_span(id);
        let number = self.context.f64_type();
        let value = self.value(object)?;
        let digits = self.value(digits.value)?.into_float_value();
        // A count that is no number is zero, as in JavaScript.
        let not_below = self.builder.build_float_compare(
            FloatPredicate::UGT,
            digits,
            number.const_float(-1.0),
            "not_below",
        )?;
        let not_above = self.builder.build_float_compare(
            FloatPredicate::ULT,
            digits,
            number.const_float(101.0),
            "not_above",
        )?;
        let fine = self.builder.build_and(not_below, not_above, "fine")?;
        let method = self.tree.text(name.symbol);
        let what = format!("`{method}` was given a count of digits below 0 or above 100");
        self.guard(fine, Bug::InvalidCount, span, &what)?;
        let result = self.room(Type::String)?;
        let fixed = self.runtime.number_fixed;
        let args = [value.into(), digits.into(), result.into()];
        self.builder.build_call(fixed, &args, "")?;
        self.builder.build_load(self.string_type, result, "fixed")
    }
}
