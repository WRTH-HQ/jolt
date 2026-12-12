//! LLVM code for integers: arithmetic that stops the program when the
//! answer does not fit, and the conversions between the number types.

use inkwell::intrinsics::Intrinsic;
use inkwell::types::IntType;
use inkwell::values::{BasicValueEnum, FloatValue, IntValue};
use inkwell::{FloatPredicate, IntPredicate};

use jolt_sema::names::Builtin;
use jolt_sema::types::{Integer, Type};
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{Argument, BinaryOp, ExprId, Name};

use super::bug::Bug;
use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn integer_type(&self, integer: Integer) -> IntType<'ctx> {
        match integer.bits() {
            8 => self.context.i8_type(),
            16 => self.context.i16_type(),
            32 => self.context.i32_type(),
            _ => self.context.i64_type(),
        }
    }

    pub(super) fn integer_constant(&self, integer: Integer, value: i128) -> IntValue<'ctx> {
        self.integer_type(integer)
            .const_int(value as u64, integer.is_signed())
    }

    pub(super) fn expect_bool(
        &self,
        condition: IntValue<'ctx>,
        likely: bool,
    ) -> Built<IntValue<'ctx>> {
        let bool_ty = self.context.bool_type();
        let Some(expect) = Intrinsic::find("llvm.expect")
            .and_then(|intrinsic| intrinsic.get_declaration(&self.module, &[bool_ty.into()]))
        else {
            return Ok(condition);
        };
        let expected = bool_ty.const_int(u64::from(likely), false);
        let call =
            self.builder
                .build_call(expect, &[condition.into(), expected.into()], "likely")?;
        Ok(call
            .try_as_basic_value()
            .expect_basic("llvm.expect returns i1")
            .into_int_value())
    }

    pub(super) fn guard(
        &mut self,
        fine: IntValue<'ctx>,
        bug: Bug,
        span: Span,
        what: &str,
    ) -> Built<()> {
        let function = self.function();
        let stop = self.context.append_basic_block(function, "stop");
        let go = self.context.append_basic_block(function, "go");
        let fine = self.expect_bool(fine, true)?;
        self.builder.build_conditional_branch(fine, go, stop)?;

        self.builder.position_at_end(stop);
        if self.no_runtime {
            let trap = Intrinsic::find("llvm.trap")
                .and_then(|intrinsic| intrinsic.get_declaration(&self.module, &[]))
                .expect("LLVM provides `llvm.trap`");
            self.builder.build_call(trap, &[], "")?;
        } else {
            let message = bug.message(self.source, span, what);
            let message = self.string_constant(&message)?;
            let parts = self.string_parts(message)?;
            self.builder.build_call(self.runtime.bug, &parts, "")?;
        }
        self.builder.build_unreachable()?;

        self.builder.position_at_end(go);
        Ok(())
    }

    /// Turns `value` into the type it is used as: an integer into a
    /// `number` or a wider integer, a value into a union that holds its
    /// type, and a value or `null` into an optional.
    /// None of these can fail.
    pub(super) fn widen(
        &self,
        value: BasicValueEnum<'ctx>,
        from: Type,
        to: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        match (from, to) {
            _ if from == to => Ok(value),
            (Type::Integer(from), Type::Number) => {
                Ok(self.to_number(value.into_int_value(), from)?.into())
            }
            (Type::F32, Type::Number) => {
                let number = self.context.f64_type();
                let value = value.into_float_value();
                Ok(self
                    .builder
                    .build_float_ext(value, number, "number")?
                    .into())
            }
            // A literal written as a `number` and used as an `f32`.
            (Type::Number, Type::F32) => Ok(self.to_f32(value.into_float_value())?.into()),
            (Type::Integer(from), Type::Integer(to)) => {
                Ok(self.resize(value.into_int_value(), from, to)?.into())
            }
            // types #enums
            (Type::Enum(of), Type::Number | Type::Integer(_) | Type::String) => {
                self.widen(value, self.types.kept_as(of), to)
            }
            // types #a-part-of-an-array-is-a-view
            (Type::View(..), Type::View(..)) => Ok(value),
            // types #union-types
            (Type::StringSet(_), Type::StringSet(_)) => Ok(value),
            (Type::StringSet(_), Type::String) => self.string_of_set(value),
            (_, Type::Union(_)) => self.in_union(value, from, to),
            (Type::Null, Type::Optional(_)) => Ok(self.null(to)),
            (Type::Optional(_), Type::Optional(_)) => self.widen_optional(value, from, to),
            (_, Type::Optional(optional)) => {
                let value = self.widen(value, from, self.types.inner(optional))?;
                self.some(value, to)
            }
            (Type::Object(class), Type::Object(interface))
                if self.types.is_interface(interface) =>
            {
                self.box_for_interface(value, class, interface)
            }
            // projects #tests
            // A value with no object in it, as the object that has it as
            // its one field.
            (_, Type::Object(holder)) if matches!(self.types.fields(holder), [held] if held.ty == from) =>
            {
                let made = self.object_type(holder).get_undef();
                let made = self.builder.build_insert_value(made, value, 0, "held")?;
                Ok(made.into_struct_value().into())
            }
            _ => {
                unreachable!(
                    "the checker widens only numbers, sets of strings and into unions and optionals"
                )
            }
        }
    }

    pub(super) fn to_number(
        &self,
        value: IntValue<'ctx>,
        from: Integer,
    ) -> Built<FloatValue<'ctx>> {
        let number = self.context.f64_type();
        if from.is_signed() {
            self.builder
                .build_signed_int_to_float(value, number, "number")
        } else {
            self.builder
                .build_unsigned_int_to_float(value, number, "number")
        }
    }

    fn to_f32(&self, value: FloatValue<'ctx>) -> Built<FloatValue<'ctx>> {
        let f32 = self.context.f32_type();
        self.builder.build_float_trunc(value, f32, "f32")
    }

    fn resize(&self, value: IntValue<'ctx>, from: Integer, to: Integer) -> Built<IntValue<'ctx>> {
        let ty = self.integer_type(to);
        if to.bits() < from.bits() {
            self.builder.build_int_truncate(value, ty, "narrowed")
        } else if to.bits() == from.bits() {
            Ok(value)
        } else if from.is_signed() {
            self.builder.build_int_s_extend(value, ty, "widened")
        } else {
            self.builder.build_int_z_extend(value, ty, "widened")
        }
    }

    /// Writes `value as to`. Stops the program when `to` cannot hold the
    /// value.
    // types #numbers
    pub(super) fn convert(
        &mut self,
        value: BasicValueEnum<'ctx>,
        from: Type,
        to: Type,
        span: Span,
    ) -> Built<BasicValueEnum<'ctx>> {
        match (from, to) {
            _ if from == to => Ok(value),
            (Type::Integer(from), Type::Number) => {
                Ok(self.to_number(value.into_int_value(), from)?.into())
            }
            (Type::Number, Type::Integer(to)) => Ok(self
                .number_to_integer(value.into_float_value(), to, span)?
                .into()),
            (Type::F32, Type::Number) | (Type::Number, Type::F32) => self.widen(value, from, to),
            (Type::Integer(from), Type::F32) => {
                let (value, f32) = (value.into_int_value(), self.context.f32_type());
                let converted = if from.is_signed() {
                    self.builder.build_signed_int_to_float(value, f32, "f32")?
                } else {
                    self.builder
                        .build_unsigned_int_to_float(value, f32, "f32")?
                };
                Ok(converted.into())
            }
            (Type::F32, Type::Integer(to)) => {
                let number = self.widen(value, from, Type::Number)?;
                Ok(self
                    .number_to_integer(number.into_float_value(), to, span)?
                    .into())
            }
            (Type::Integer(from), Type::Integer(to)) => {
                let value = value.into_int_value();
                self.guard_range(value, from, to, span)?;
                Ok(self.resize(value, from, to)?.into())
            }
            _ => unreachable!("the checker accepts `as` only between number types"),
        }
    }

    fn failed_conversion(to: Integer) -> String {
        format!(
            "`as {}` was given a number that {} cannot hold",
            to.name(),
            to.described()
        )
    }

    fn number_to_integer(
        &mut self,
        value: FloatValue<'ctx>,
        to: Integer,
        span: Span,
    ) -> Built<IntValue<'ctx>> {
        let number = self.context.f64_type();
        let trunc = Intrinsic::find("llvm.trunc").expect("LLVM has `llvm.trunc`");
        let trunc = trunc.get_declaration(&self.module, &[number.into()]);
        let trunc = trunc.expect("`llvm.trunc` takes a number");
        let whole_part = self.builder.build_call(trunc, &[value.into()], "whole")?;
        let whole_part = whole_part
            .try_as_basic_value()
            .expect_basic("`llvm.trunc` returns a number")
            .into_float_value();
        let is_whole =
            self.builder
                .build_float_compare(FloatPredicate::OEQ, value, whole_part, "is_whole")?;
        // Both limits are powers of two, which a `number` holds exactly.
        let low = number.const_float(to.min() as f64);
        let above = number.const_float((to.max() + 1) as f64);
        let not_below =
            self.builder
                .build_float_compare(FloatPredicate::OGE, value, low, "not_below")?;
        let not_above =
            self.builder
                .build_float_compare(FloatPredicate::OLT, value, above, "not_above")?;
        let in_range = self.builder.build_and(not_below, not_above, "in_range")?;
        let fine = self.builder.build_and(is_whole, in_range, "fine")?;
        self.guard(
            fine,
            Bug::FailedConversion,
            span,
            &Self::failed_conversion(to),
        )?;

        let ty = self.integer_type(to);
        if to.is_signed() {
            self.builder.build_float_to_signed_int(value, ty, "integer")
        } else {
            self.builder
                .build_float_to_unsigned_int(value, ty, "integer")
        }
    }

    fn guard_range(
        &mut self,
        value: IntValue<'ctx>,
        from: Integer,
        to: Integer,
        span: Span,
    ) -> Built<()> {
        let (at_least, at_most) = if from.is_signed() {
            (IntPredicate::SGE, IntPredicate::SLE)
        } else {
            (IntPredicate::UGE, IntPredicate::ULE)
        };
        let mut fine = None;
        if to.min() > from.min() {
            let low = self.integer_constant(from, to.min());
            fine = Some(
                self.builder
                    .build_int_compare(at_least, value, low, "not_below")?,
            );
        }
        if to.max() < from.max() {
            let high = self.integer_constant(from, to.max());
            let not_above = self
                .builder
                .build_int_compare(at_most, value, high, "not_above")?;
            fine = Some(match fine {
                Some(not_below) => self.builder.build_and(not_below, not_above, "fine")?,
                None => not_above,
            });
        }
        match fine {
            Some(fine) => self.guard(
                fine,
                Bug::FailedConversion,
                span,
                &Self::failed_conversion(to),
            ),
            None => Ok(()),
        }
    }

    pub(super) fn integer_operator(
        &mut self,
        op: BinaryOp,
        written: &str,
        integer: Integer,
        left: IntValue<'ctx>,
        right: IntValue<'ctx>,
        span: Span,
    ) -> Built<BasicValueEnum<'ctx>> {
        let signed = integer.is_signed();
        let instruction = match op {
            BinaryOp::Add => Some("add"),
            BinaryOp::Subtract => Some("sub"),
            BinaryOp::Multiply => Some("mul"),
            _ => None,
        };
        if let Some(instruction) = instruction {
            let result = self.checked(instruction, written, integer, left, right, span)?;
            return Ok(result.into());
        }
        let predicate = match op {
            BinaryOp::BitAnd => return Ok(self.builder.build_and(left, right, "and")?.into()),
            BinaryOp::BitOr => return Ok(self.builder.build_or(left, right, "or")?.into()),
            BinaryOp::BitXor => return Ok(self.builder.build_xor(left, right, "xor")?.into()),
            BinaryOp::Remainder => {
                return Ok(self.remainder(written, integer, left, right, span)?.into());
            }
            BinaryOp::Power => {
                return Ok(self
                    .integer_power(written, integer, left, right, span)?
                    .into());
            }
            BinaryOp::Less if signed => IntPredicate::SLT,
            BinaryOp::Less => IntPredicate::ULT,
            BinaryOp::Greater if signed => IntPredicate::SGT,
            BinaryOp::Greater => IntPredicate::UGT,
            BinaryOp::LessEqual if signed => IntPredicate::SLE,
            BinaryOp::LessEqual => IntPredicate::ULE,
            BinaryOp::GreaterEqual if signed => IntPredicate::SGE,
            BinaryOp::GreaterEqual => IntPredicate::UGE,
            _ => unreachable!("the checker reports this operator"),
        };
        let compared = self
            .builder
            .build_int_compare(predicate, left, right, "compared")?;
        Ok(compared.into())
    }

    // low-level #integer-arithmetic
    pub(super) fn shift(
        &mut self,
        op: BinaryOp,
        written: &str,
        integer: Integer,
        left: IntValue<'ctx>,
        (amount, amount_type): (IntValue<'ctx>, Integer),
        span: Span,
    ) -> Built<IntValue<'ctx>> {
        // Read as unsigned, an amount below zero is past every width.
        let width = self.integer_constant(amount_type, integer.bits().into());
        let fine = self
            .builder
            .build_int_compare(IntPredicate::ULT, amount, width, "fine")?;
        let what = format!(
            "`{written}` was asked to move the bits of {} by {} places or more",
            integer.described(),
            integer.bits()
        );
        self.guard(fine, Bug::ShiftTooFar, span, &what)?;
        let amount = self.resize(amount, amount_type, integer)?;
        if op == BinaryOp::ShiftLeft {
            self.builder.build_left_shift(left, amount, "shifted")
        } else {
            self.builder
                .build_right_shift(left, amount, integer.is_signed(), "shifted")
        }
    }

    fn overflow(op: &str, integer: Integer) -> String {
        format!(
            "`{op}` gave a number that does not fit in {}",
            integer.described()
        )
    }

    pub(super) fn checked(
        &mut self,
        instruction: &str,
        op: &str,
        integer: Integer,
        left: IntValue<'ctx>,
        right: IntValue<'ctx>,
        span: Span,
    ) -> Built<IntValue<'ctx>> {
        if self.optimize {
            return match instruction {
                "add" => self.builder.build_int_add(left, right, "added"),
                "sub" => self.builder.build_int_sub(left, right, "subtracted"),
                "mul" => self.builder.build_int_mul(left, right, "multiplied"),
                _ => unreachable!("only add, sub, mul are checked"),
            };
        }
        let sign = if integer.is_signed() { 's' } else { 'u' };
        let name = format!("llvm.{sign}{instruction}.with.overflow");
        let intrinsic = Intrinsic::find(&name).expect("LLVM has the overflow intrinsics");
        let ty = self.integer_type(integer);
        let function = intrinsic.get_declaration(&self.module, &[ty.into()]);
        let function = function.expect("the overflow intrinsics take any integer");
        let call = self
            .builder
            .build_call(function, &[left.into(), right.into()], "checked")?;
        let both = call
            .try_as_basic_value()
            .expect_basic("an overflow intrinsic returns two values")
            .into_struct_value();
        let result = self.builder.build_extract_value(both, 0, "result")?;
        let overflowed = self.builder.build_extract_value(both, 1, "overflowed")?;
        let fine = self
            .builder
            .build_not(overflowed.into_int_value(), "fine")?;
        let what = Self::overflow(op, integer);
        self.guard(fine, Bug::IntegerOverflow, span, &what)?;
        Ok(result.into_int_value())
    }

    // low-level #integer-arithmetic
    pub(super) fn integer_math(
        &mut self,
        id: ExprId,
        builtin: Builtin,
        name: Name,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let Type::Integer(integer) = self.types.used_as(args[0].value) else {
            unreachable!("the checker allows std/math integer ops only on sized integers");
        };
        let left = self.value(args[0].value)?.into_int_value();
        let right = self.value(args[1].value)?.into_int_value();
        let sign = if integer.is_signed() { 's' } else { 'u' };
        let llvm_ty = self.integer_type(integer);
        let op = self.tree.text(name.symbol);
        match (builtin, op) {
            (Builtin::Wrap, "add") => {
                Ok(self.builder.build_int_add(left, right, "wrapped")?.into())
            }
            (Builtin::Wrap, "sub") => {
                Ok(self.builder.build_int_sub(left, right, "wrapped")?.into())
            }
            (Builtin::Wrap, "mul") => {
                Ok(self.builder.build_int_mul(left, right, "wrapped")?.into())
            }
            (Builtin::Clamp, "add" | "sub") => {
                let intrinsic_name = format!("llvm.{sign}{op}.sat");
                let intrinsic =
                    Intrinsic::find(&intrinsic_name).expect("LLVM has saturating intrinsics");
                let function = intrinsic
                    .get_declaration(&self.module, &[llvm_ty.into()])
                    .expect("saturating intrinsics take any integer");
                let call =
                    self.builder
                        .build_call(function, &[left.into(), right.into()], "clamped")?;
                Ok(call
                    .try_as_basic_value()
                    .expect_basic("a saturating intrinsic returns an integer"))
            }
            (Builtin::Safe, "add" | "sub" | "mul") => {
                let intrinsic_name = format!("llvm.{sign}{op}.with.overflow");
                let intrinsic =
                    Intrinsic::find(&intrinsic_name).expect("LLVM has overflow intrinsics");
                let function = intrinsic
                    .get_declaration(&self.module, &[llvm_ty.into()])
                    .expect("overflow intrinsics take any integer");
                let call =
                    self.builder
                        .build_call(function, &[left.into(), right.into()], "safe")?;
                let both = call
                    .try_as_basic_value()
                    .expect_basic("an overflow intrinsic returns two values")
                    .into_struct_value();
                let value = self.builder.build_extract_value(both, 0, "result")?;
                let overflowed = self
                    .builder
                    .build_extract_value(both, 1, "overflowed")?
                    .into_int_value();
                let result_ty = self.types.of(id);
                let some = self.some(value, result_ty)?;
                let null = self.null(result_ty);
                self.builder
                    .build_select(overflowed, null, some, "safe_opt")
            }
            _ => unreachable!("the checker accepts only known std/math operations"),
        }
    }

    fn guard_divisor(&mut self, op: &str, right: IntValue<'ctx>, span: Span) -> Built<()> {
        let zero = right.get_type().const_zero();
        let fine = self
            .builder
            .build_int_compare(IntPredicate::NE, right, zero, "not_zero")?;
        let what = format!("`{op}` was given zero to divide by");
        self.guard(fine, Bug::DivisionByZero, span, &what)
    }

    fn remainder(
        &mut self,
        written: &str,
        integer: Integer,
        left: IntValue<'ctx>,
        right: IntValue<'ctx>,
        span: Span,
    ) -> Built<IntValue<'ctx>> {
        self.guard_divisor(written, right, span)?;
        if !integer.is_signed() {
            return self
                .builder
                .build_int_unsigned_rem(left, right, "remainder");
        }
        // The lowest value divided by -1 has no answer for the machine,
        // though its remainder is zero like any other.
        let ty = self.integer_type(integer);
        let minus_one = self.integer_constant(integer, -1);
        let by_minus_one =
            self.builder
                .build_int_compare(IntPredicate::EQ, right, minus_one, "by_minus_one")?;
        let divisor =
            self.builder
                .build_select(by_minus_one, ty.const_int(1, false), right, "divisor")?;
        let remainder =
            self.builder
                .build_int_signed_rem(left, divisor.into_int_value(), "remainder")?;
        let result =
            self.builder
                .build_select(by_minus_one, ty.const_zero(), remainder, "result")?;
        Ok(result.into_int_value())
    }

    pub(super) fn divide(
        &mut self,
        integer: Integer,
        left: IntValue<'ctx>,
        right: IntValue<'ctx>,
        span: Span,
    ) -> Built<IntValue<'ctx>> {
        self.guard_divisor("div", right, span)?;
        if !integer.is_signed() {
            return self.builder.build_int_unsigned_div(left, right, "quotient");
        }
        let lowest = self.integer_constant(integer, integer.min());
        let minus_one = self.integer_constant(integer, -1);
        let is_lowest =
            self.builder
                .build_int_compare(IntPredicate::NE, left, lowest, "not_lowest")?;
        let not_by_minus_one = self.builder.build_int_compare(
            IntPredicate::NE,
            right,
            minus_one,
            "not_by_minus_one",
        )?;
        let fine = self.builder.build_or(is_lowest, not_by_minus_one, "fine")?;
        let what = Self::overflow("div", integer);
        self.guard(fine, Bug::IntegerOverflow, span, &what)?;
        self.builder.build_int_signed_div(left, right, "quotient")
    }

    fn integer_power(
        &mut self,
        written: &str,
        integer: Integer,
        left: IntValue<'ctx>,
        right: IntValue<'ctx>,
        span: Span,
    ) -> Built<IntValue<'ctx>> {
        let widest = if integer.is_signed() {
            Integer::I64
        } else {
            Integer::U64
        };
        let left = self.resize(left, integer, widest)?;
        let right = self.resize(right, integer, widest)?;
        let bits = self
            .context
            .i32_type()
            .const_int(integer.bits().into(), false);
        let signed = self.context.i8_type();
        let signed = signed.const_int(integer.is_signed().into(), false);
        let result = self.room(Type::Integer(widest))?;
        let args = [
            left.into(),
            right.into(),
            bits.into(),
            signed.into(),
            result.into(),
        ];
        let call = self
            .builder
            .build_call(self.runtime.integer_power, &args, "fits")?;
        let fits = call
            .try_as_basic_value()
            .expect_basic("`jolt_integer_power` returns a byte")
            .into_int_value();
        let fine = self.builder.build_int_compare(
            IntPredicate::NE,
            fits,
            fits.get_type().const_zero(),
            "fine",
        )?;
        let what = Self::overflow(written, integer);
        self.guard(fine, Bug::IntegerOverflow, span, &what)?;
        let power = self
            .builder
            .build_load(self.integer_type(widest), result, "power")?;
        self.resize(power.into_int_value(), widest, integer)
    }
}
