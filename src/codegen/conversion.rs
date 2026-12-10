//! LLVM code for a number from text and text from a value: `Number`,
//! `parseFloat`, `parseInt`, `String`, `toString` and `toFixed`, with
//! `NaN`, `Infinity` and what `Number` tells about a number.
// types #numbers

use inkwell::types::BasicMetadataTypeEnum;
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, FunctionValue, IntValue};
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

    /// Writes `String(args)`: the text of a value.
    pub(super) fn conversion_called(&mut self, args: &[Argument]) -> Built<BasicValueEnum<'ctx>> {
        let first = args.first().expect("the checker asks for an argument");
        self.text_of(first.value)
    }

    /// Writes the call `id` of `parse` on a number type: the number that
    /// all of a string writes, or `null`.
    pub(super) fn parse_called(
        &mut self,
        id: ExprId,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let optional = self.types.of(id);
        let Type::Optional(inner) = optional else {
            unreachable!("the checker gives `parse` a type that may be `null`");
        };
        let target = self.types.inner(inner);
        let span = self.tree.expr_span(id);
        let text = self.value(args[0].value)?;
        let [start, length] = self.string_parts(text)?;
        let byte = self.context.i8_type();
        let (code, read) = match target {
            Type::Integer(integer) => {
                let base = match args.get(1) {
                    Some(base) => self.value(base.value)?,
                    None => self.context.f64_type().const_float(10.0).into(),
                };
                let widest = self.context.i64_type();
                let place = self.room_of(widest)?;
                self.builder.build_store(place, widest.const_zero())?;
                let bits = self
                    .context
                    .i32_type()
                    .const_int(u64::from(integer.bits()), false);
                let is_signed = byte.const_int(u64::from(integer.is_signed()), false);
                let args = [
                    start,
                    length,
                    base.into(),
                    bits.into(),
                    is_signed.into(),
                    place.into(),
                ];
                let code = self.parse_code(self.runtime.integer_parse, &args)?;
                // The runtime answers 2 for a base it cannot read in.
                let fine = self.builder.build_int_compare(
                    IntPredicate::NE,
                    code,
                    byte.const_int(2, false),
                    "fine",
                )?;
                let what = "`parse` was given a base that is no whole number from 2 to 36";
                self.guard(fine, Bug::InvalidBase, span, what)?;
                let read = self.builder.build_load(widest, place, "read")?;
                let narrow = self.integer_type(integer);
                let read = self.builder.build_int_truncate_or_bit_cast(
                    read.into_int_value(),
                    narrow,
                    "read",
                )?;
                (code, read.into())
            }
            _ => {
                let parse = match target {
                    Type::F32 => self.runtime.f32_parse,
                    _ => self.runtime.number_parse,
                };
                let llvm = self.llvm_type(target);
                let place = self.room(target)?;
                self.builder.build_store(place, llvm.const_zero())?;
                let code = self.parse_code(parse, &[start, length, place.into()])?;
                (code, self.builder.build_load(llvm, place, "read")?)
            }
        };
        self.release(text, Type::String)?;
        let is_read = self.builder.build_int_compare(
            IntPredicate::EQ,
            code,
            byte.const_int(1, false),
            "is_read",
        )?;
        let some = self.some(read, optional)?;
        self.builder
            .build_select(is_read, some, self.null(optional), "parsed")
    }

    /// Calls a function of the runtime that reads a number from a string,
    /// and gives what it answers: 1 where it read one.
    fn parse_code(
        &mut self,
        function: FunctionValue<'ctx>,
        args: &[BasicMetadataValueEnum<'ctx>],
    ) -> Built<IntValue<'ctx>> {
        let call = self.builder.build_call(function, args, "code")?;
        let code = call
            .try_as_basic_value()
            .expect_basic("the runtime answers with a byte");
        Ok(code.into_int_value())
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
