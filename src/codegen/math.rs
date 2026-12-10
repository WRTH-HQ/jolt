//! LLVM code for `Math`: its functions, and the numbers `Math` and
//! `Number` hold under a name.
// types #numbers

use inkwell::intrinsics::Intrinsic;
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, FloatValue, FunctionValue};

use crate::library;
use crate::syntax::{Argument, Name};

use super::generator::{Built, Generator, MathFunctions};

impl<'ctx> Generator<'ctx, '_> {
    /// The number that `object.name` stands for, where `object` is
    /// `Math` or `Number`.
    pub(super) fn library_number(&self, object: &str, name: Name) -> BasicValueEnum<'ctx> {
        let number = library::member(object, self.tree.text(name.symbol));
        let number = number.expect("the checker accepts only the numbers the library has");
        self.context.f64_type().const_float(number).into()
    }

    /// Writes the call of `Math.name(args)`.
    pub(super) fn math_called(
        &mut self,
        name: Name,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let mut given = Vec::new();
        for argument in args {
            given.push(self.value(argument.value)?.into_float_value());
        }
        let MathFunctions {
            round,
            sign,
            cbrt,
            tan,
            asin,
            acos,
            atan,
            atan2,
            hypot,
            random,
        } = self.runtime.math;
        let text = self.tree.text(name.symbol);
        let result = match (text, given.as_slice()) {
            ("floor" | "ceil" | "trunc" | "sqrt" | "exp" | "log" | "log2" | "log10", _)
            | ("sin" | "cos", _) => self.math_instruction(&format!("llvm.{text}"), &given)?,
            ("abs", _) => self.math_instruction("llvm.fabs", &given)?,
            ("min" | "max", [first, rest @ ..]) => {
                // The lower of two numbers is `NaN` when either is, and
                // `-0` is below `0`, as in JavaScript.
                let instruction = if text == "min" {
                    "llvm.minimum"
                } else {
                    "llvm.maximum"
                };
                let mut picked = *first;
                for &next in rest {
                    picked = self.math_instruction(instruction, &[picked, next])?;
                }
                picked
            }
            ("hypot", [first, rest @ ..]) => {
                let mut length = self.math_instruction("llvm.fabs", &[*first])?;
                for &next in rest {
                    length = self.math_function(hypot, &[length, next])?;
                }
                length
            }
            ("pow", _) => self.math_function(self.runtime.number_power, &given)?,
            ("atan2", _) => self.math_function(atan2, &given)?,
            ("random", _) => self.math_function(random, &given)?,
            (_, _) => {
                let function = match text {
                    "round" => round,
                    "sign" => sign,
                    "cbrt" => cbrt,
                    "tan" => tan,
                    "asin" => asin,
                    "acos" => acos,
                    "atan" => atan,
                    _ => unreachable!("the checker accepts only the functions `Math` has"),
                };
                self.math_function(function, &given)?
            }
        };
        Ok(result.into())
    }

    /// Calls a function that takes numbers and gives one.
    fn math_function(
        &mut self,
        function: FunctionValue<'ctx>,
        args: &[FloatValue<'ctx>],
    ) -> Built<FloatValue<'ctx>> {
        let args: Vec<BasicMetadataValueEnum> = args.iter().map(|&arg| arg.into()).collect();
        let call = self.builder.build_call(function, &args, "number")?;
        let number = call
            .try_as_basic_value()
            .expect_basic("the function gives a number");
        Ok(number.into_float_value())
    }

    /// Calls the instruction of LLVM named `name` on numbers.
    fn math_instruction(
        &mut self,
        name: &str,
        args: &[FloatValue<'ctx>],
    ) -> Built<FloatValue<'ctx>> {
        let instruction = Intrinsic::find(name).expect("LLVM has this instruction for numbers");
        let number = self.context.f64_type();
        let declared = instruction.get_declaration(&self.module, &[number.into()]);
        let declared = declared.expect("the instruction takes numbers");
        self.math_function(declared, args)
    }
}
