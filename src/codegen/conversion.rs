//! LLVM code for a number from text and text from a value: `Number`,
//! `parseFloat`, `parseInt`, `String`, `toString` and `toFixed`, with
//! `NaN`, `Infinity` and what `Number` tells about a number.
// types #numbers

use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, FloatValue, FunctionValue};
use inkwell::{FloatPredicate, IntPredicate};

use crate::syntax::{Argument, ExprId, Name};
use crate::types::Type;

use super::bug::Bug;
use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    /// The value the library has under the name `text`: `NaN` or
    /// `Infinity`.
    pub(super) fn library_value(&self, text: &str) -> BasicValueEnum<'ctx> {
        let number = self.context.f64_type();
        match text {
            "NaN" => number.const_float(f64::NAN).into(),
            "Infinity" => number.const_float(f64::INFINITY).into(),
            _ => unreachable!("the checker accepts only the values that are built"),
        }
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
