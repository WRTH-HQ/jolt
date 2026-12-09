//! LLVM code for expressions.

use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, FloatValue, IntValue, PointerValue};
use inkwell::{FloatPredicate, IntPredicate};

use crate::literal;
use crate::names::{Definition, Global};
use crate::source::Span;
use crate::syntax::{Argument, AssignOp, BinaryOp, Expr, ExprId, PostfixOp, UnaryOp};
use crate::types::Type;

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    /// Writes the code of an expression. `None` is the value of a call to
    /// a function that returns nothing.
    pub(super) fn expr(&mut self, id: ExprId) -> Built<Option<BasicValueEnum<'ctx>>> {
        let Some(value) = self.own_value(id)? else {
            return Ok(None);
        };
        let value = self.widen(value, self.types.of(id), self.types.used_as(id))?;
        Ok(Some(value))
    }

    /// The value of an expression before it is turned into the type it is
    /// used as.
    fn own_value(&mut self, id: ExprId) -> Built<Option<BasicValueEnum<'ctx>>> {
        let span = self.tree.expr_span(id);
        let ty = self.types.of(id);
        let value: BasicValueEnum = match self.tree.expr(id) {
            Expr::Number(symbol) => match (ty, self.types.literal(id)) {
                (Type::Integer(integer), Some(value)) => {
                    self.integer_constant(integer, value).into()
                }
                _ => {
                    let value = literal::number(self.tree.text(*symbol));
                    self.context.f64_type().const_float(value).into()
                }
            },
            Expr::Bool(value) => {
                let value = u64::from(*value);
                self.context.bool_type().const_int(value, false).into()
            }
            Expr::String(symbol) => self.string(self.tree.text(*symbol))?,
            Expr::Name(_) => {
                let (place, ty) = self.place(id);
                self.builder
                    .build_load(self.llvm_type(ty), place, "value")?
            }
            Expr::Unary { op, operand } => match op {
                UnaryOp::Not => {
                    let operand = self.boolean(*operand)?;
                    self.builder.build_not(operand, "not")?.into()
                }
                UnaryOp::Negate => match (ty, self.types.literal(id)) {
                    (Type::Integer(integer), Some(value)) => {
                        self.integer_constant(integer, value).into()
                    }
                    (Type::Integer(integer), None) => {
                        let zero = self.integer_type(integer).const_zero();
                        let operand = self.value(*operand)?.into_int_value();
                        self.checked("sub", "-", integer, zero, operand, span)?
                            .into()
                    }
                    _ => {
                        let operand = self.value(*operand)?.into_float_value();
                        self.builder.build_float_neg(operand, "negated")?.into()
                    }
                },
                UnaryOp::Plus => self.value(*operand)?,
                UnaryOp::Increment => self.step(*operand, "++", span)?.1,
                UnaryOp::Decrement => self.step(*operand, "--", span)?.1,
                UnaryOp::BitNot => {
                    let operand = self.value(*operand)?.into_int_value();
                    self.builder.build_not(operand, "flipped")?.into()
                }
                UnaryOp::Typeof | UnaryOp::Await | UnaryOp::Try | UnaryOp::Unsafe => {
                    unreachable!("the checker reports this operator")
                }
            },
            Expr::Postfix { op, operand } => match op {
                PostfixOp::Increment => self.step(*operand, "++", span)?.0,
                PostfixOp::Decrement => self.step(*operand, "--", span)?.0,
                PostfixOp::NonNull => unreachable!("the checker reports this operator"),
            },
            Expr::Binary { op, left, right } => match op {
                BinaryOp::And | BinaryOp::Or => {
                    let left = self.boolean(*left)?;
                    self.logical(*op, left, *right)?.into()
                }
                BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::ShiftRightUnsigned => {
                    let left = self.value(*left)?;
                    self.shifted(*op, op.text(), ty, left, *right, span)?
                }
                // types #numbers
                BinaryOp::Divide => {
                    let left = self.as_number(*left)?;
                    let right = self.as_number(*right)?;
                    self.builder
                        .build_float_div(left, right, "quotient")?
                        .into()
                }
                _ => {
                    let ty = self.types.used_as(*left);
                    let left = self.value(*left)?;
                    let right = self.value(*right)?;
                    self.operator(*op, op.text(), ty, left, right, span)?
                }
            },
            Expr::Assign { op, target, value } => self.assign(*op, *target, *value, span)?,
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => self.conditional(id, *condition, *then, *otherwise)?,
            Expr::Call { callee, args, .. } => return self.call(id, *callee, args),
            Expr::As { value, .. } => {
                let from = self.types.used_as(*value);
                let value = self.value(*value)?;
                self.convert(value, from, ty, span)?
            }
            Expr::Error
            | Expr::This
            | Expr::Null
            | Expr::Template { .. }
            | Expr::Array(_)
            | Expr::Object(_)
            | Expr::Function(_)
            | Expr::Catch { .. }
            | Expr::Member { .. }
            | Expr::Index { .. }
            | Expr::New { .. } => unreachable!("the checker reports this expression"),
        };
        Ok(Some(value))
    }

    fn value(&mut self, id: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let value = self.expr(id)?;
        Ok(value.expect("the checker accepts only a value here"))
    }

    /// The value of a number of any type as a `number`.
    fn as_number(&mut self, id: ExprId) -> Built<FloatValue<'ctx>> {
        let value = self.value(id)?;
        match self.types.used_as(id) {
            Type::Integer(integer) => self.to_number(value.into_int_value(), integer),
            _ => Ok(value.into_float_value()),
        }
    }

    pub(super) fn boolean(&mut self, id: ExprId) -> Built<IntValue<'ctx>> {
        Ok(self.value(id)?.into_int_value())
    }

    /// Where the variable named by `id` is kept, and its type.
    fn place(&self, id: ExprId) -> (PointerValue<'ctx>, Type) {
        let Some(Definition::Variable(variable)) = self.names.definition(id) else {
            unreachable!("the checker accepts only a variable here");
        };
        (self.variables[&variable], self.types.variable(variable))
    }

    fn string(&mut self, literal: &str) -> Built<BasicValueEnum<'ctx>> {
        let text = literal::string(literal).expect("the checker reports a wrong escape");
        Ok(self.string_constant(&text))
    }

    /// A string that is part of the program.
    pub(super) fn string_constant(&mut self, text: &str) -> BasicValueEnum<'ctx> {
        let bytes = self.context.const_string(text.as_bytes(), false);
        let global = self.module.add_global(bytes.get_type(), None, "string");
        global.set_initializer(&bytes);
        global.set_constant(true);
        global.set_linkage(inkwell::module::Linkage::Private);
        global.set_unnamed_addr(true);
        let length = self.size_type.const_int(text.len() as u64, false);
        let fields = [global.as_pointer_value().into(), length.into()];
        self.string_type.const_named_struct(&fields).into()
    }

    /// The two parts of a string, as the runtime's functions take them.
    pub(super) fn string_parts(
        &mut self,
        string: BasicValueEnum<'ctx>,
    ) -> Built<[BasicMetadataValueEnum<'ctx>; 2]> {
        let string = string.into_struct_value();
        let start = self.builder.build_extract_value(string, 0, "start")?;
        let length = self.builder.build_extract_value(string, 1, "length")?;
        Ok([start.into(), length.into()])
    }

    /// Writes `++` or `--` on a variable. Returns its value before and
    /// after.
    fn step(
        &mut self,
        operand: ExprId,
        op: &str,
        span: Span,
    ) -> Built<(BasicValueEnum<'ctx>, BasicValueEnum<'ctx>)> {
        let (place, ty) = self.place(operand);
        let before = self
            .builder
            .build_load(self.llvm_type(ty), place, "before")?;
        let after: BasicValueEnum = match ty {
            Type::Integer(integer) => {
                let one = self.integer_type(integer).const_int(1, false);
                let instruction = if op == "++" { "add" } else { "sub" };
                self.checked(instruction, op, integer, before.into_int_value(), one, span)?
                    .into()
            }
            _ => {
                let change = if op == "++" { 1.0 } else { -1.0 };
                let change = self.context.f64_type().const_float(change);
                self.builder
                    .build_float_add(before.into_float_value(), change, "after")?
                    .into()
            }
        };
        self.builder.build_store(place, after)?;
        Ok((before, after))
    }

    /// Writes `&&` or `||` with `left` already worked out. The right side
    /// runs only when the left one does not decide the answer.
    fn logical(
        &mut self,
        op: BinaryOp,
        left: IntValue<'ctx>,
        right: ExprId,
    ) -> Built<IntValue<'ctx>> {
        let function = self.function();
        let left_block = self.builder.get_insert_block().expect("inside a function");
        let right_block = self.context.append_basic_block(function, "right");
        let after = self.context.append_basic_block(function, "after");
        if op == BinaryOp::And {
            self.builder
                .build_conditional_branch(left, right_block, after)?;
        } else {
            self.builder
                .build_conditional_branch(left, after, right_block)?;
        }

        self.builder.position_at_end(right_block);
        let right = self.boolean(right)?;
        let right_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.context.bool_type(), "result")?;
        result.add_incoming(&[(&left, left_block), (&right, right_end)]);
        Ok(result.as_basic_value().into_int_value())
    }

    /// Writes an operator on two values of type `ty` that are already
    /// worked out. `written` is the operator as the program has it, which
    /// can be `+=` for `+`.
    fn operator(
        &mut self,
        op: BinaryOp,
        written: &str,
        ty: Type,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
        span: Span,
    ) -> Built<BasicValueEnum<'ctx>> {
        let equality = match op {
            BinaryOp::Equal => Some(true),
            BinaryOp::NotEqual => Some(false),
            _ => None,
        };
        if let Some(equal) = equality {
            return Ok(self.equal(ty, left, right, equal)?.into());
        }
        if let Type::Integer(integer) = ty {
            let (left, right) = (left.into_int_value(), right.into_int_value());
            return self.integer_operator(op, written, integer, left, right, span);
        }

        let (left, right) = (left.into_float_value(), right.into_float_value());
        let builder = &self.builder;
        let compare = |predicate| builder.build_float_compare(predicate, left, right, "compared");
        let value = match op {
            BinaryOp::Add => builder.build_float_add(left, right, "sum")?.into(),
            BinaryOp::Subtract => builder.build_float_sub(left, right, "difference")?.into(),
            BinaryOp::Multiply => builder.build_float_mul(left, right, "product")?.into(),
            BinaryOp::Divide => builder.build_float_div(left, right, "quotient")?.into(),
            BinaryOp::Remainder => builder.build_float_rem(left, right, "remainder")?.into(),
            BinaryOp::Power => {
                let power = self.runtime.number_power;
                let call = builder.build_call(power, &[left.into(), right.into()], "power")?;
                call.try_as_basic_value()
                    .expect_basic("`jolt_number_power` returns a number")
            }
            // A comparison with `NaN` on either side is false.
            BinaryOp::Less => compare(FloatPredicate::OLT)?.into(),
            BinaryOp::Greater => compare(FloatPredicate::OGT)?.into(),
            BinaryOp::LessEqual => compare(FloatPredicate::OLE)?.into(),
            BinaryOp::GreaterEqual => compare(FloatPredicate::OGE)?.into(),
            _ => unreachable!("the checker reports this operator"),
        };
        Ok(value)
    }

    /// Writes a shift of `left`, a `ty`, by the value of `amount`.
    fn shifted(
        &mut self,
        op: BinaryOp,
        written: &str,
        ty: Type,
        left: BasicValueEnum<'ctx>,
        amount: ExprId,
        span: Span,
    ) -> Built<BasicValueEnum<'ctx>> {
        let (Type::Integer(integer), Type::Integer(amount_type)) = (ty, self.types.used_as(amount))
        else {
            unreachable!("the checker accepts a shift only of an integer by an integer");
        };
        let amount = (self.value(amount)?.into_int_value(), amount_type);
        let shifted = self.shift(op, written, integer, left.into_int_value(), amount, span)?;
        Ok(shifted.into())
    }

    /// Writes `===` when `equal`, and `!==` when not.
    fn equal(
        &mut self,
        ty: Type,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
        equal: bool,
    ) -> Built<IntValue<'ctx>> {
        match ty {
            Type::Number => {
                // `NaN` is equal to nothing, itself included.
                let predicate = if equal {
                    FloatPredicate::OEQ
                } else {
                    FloatPredicate::UNE
                };
                let (left, right) = (left.into_float_value(), right.into_float_value());
                self.builder
                    .build_float_compare(predicate, left, right, "equal")
            }
            Type::Boolean | Type::Integer(_) => {
                let predicate = if equal {
                    IntPredicate::EQ
                } else {
                    IntPredicate::NE
                };
                let (left, right) = (left.into_int_value(), right.into_int_value());
                self.builder
                    .build_int_compare(predicate, left, right, "equal")
            }
            Type::String => {
                let [left_start, left_length] = self.string_parts(left)?;
                let [right_start, right_length] = self.string_parts(right)?;
                let args = [left_start, left_length, right_start, right_length];
                let call = self
                    .builder
                    .build_call(self.runtime.string_equal, &args, "same")?;
                let same = call
                    .try_as_basic_value()
                    .expect_basic("`jolt_string_equal` returns a byte");
                // The runtime answers 1 for equal strings and 0 for others.
                let predicate = if equal {
                    IntPredicate::NE
                } else {
                    IntPredicate::EQ
                };
                let zero = self.context.i8_type().const_zero();
                self.builder
                    .build_int_compare(predicate, same.into_int_value(), zero, "equal")
            }
            Type::Void | Type::Error | Type::Undecided(_) => {
                unreachable!("the checker gives both sides a type")
            }
        }
    }

    fn assign(
        &mut self,
        op: AssignOp,
        target: ExprId,
        value: ExprId,
        span: Span,
    ) -> Built<BasicValueEnum<'ctx>> {
        let (place, ty) = self.place(target);
        let new = match op {
            AssignOp::Assign => self.value(value)?,
            AssignOp::Binary(op) => {
                let old = self.builder.build_load(self.llvm_type(ty), place, "old")?;
                match op {
                    BinaryOp::And | BinaryOp::Or => {
                        self.logical(op, old.into_int_value(), value)?.into()
                    }
                    BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::ShiftRightUnsigned => {
                        let written = format!("{}=", op.text());
                        self.shifted(op, &written, ty, old, value, span)?
                    }
                    _ => {
                        let value = self.value(value)?;
                        let written = format!("{}=", op.text());
                        self.operator(op, &written, ty, old, value, span)?
                    }
                }
            }
        };
        self.builder.build_store(place, new)?;
        Ok(new)
    }

    fn conditional(
        &mut self,
        id: ExprId,
        condition: ExprId,
        then: ExprId,
        otherwise: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let function = self.function();
        let then_block = self.context.append_basic_block(function, "then");
        let else_block = self.context.append_basic_block(function, "else");
        let after = self.context.append_basic_block(function, "after");
        let condition = self.boolean(condition)?;
        self.builder
            .build_conditional_branch(condition, then_block, else_block)?;

        let mut results = Vec::new();
        for (block, branch) in [(then_block, then), (else_block, otherwise)] {
            self.builder.position_at_end(block);
            let value = self.value(branch)?;
            let end = self.builder.get_insert_block().expect("inside a function");
            self.builder.build_unconditional_branch(after)?;
            results.push((value, end));
        }

        self.builder.position_at_end(after);
        let result = self
            .builder
            .build_phi(self.llvm_type(self.types.of(id)), "result")?;
        for (value, end) in &results {
            result.add_incoming(&[(value, *end)]);
        }
        Ok(result.as_basic_value())
    }

    fn call(
        &mut self,
        id: ExprId,
        callee: ExprId,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let console = Some(Definition::Global(Global::Console));
        match self.tree.expr(callee) {
            Expr::Name(_) => {
                let Some(Definition::Function(function)) = self.names.definition(callee) else {
                    unreachable!("the checker accepts only a call of a function");
                };
                let mut values = Vec::new();
                for argument in args {
                    values.push(self.value(argument.value)?.into());
                }
                let call = self
                    .builder
                    .build_call(self.functions[&function], &values, "")?;
                Ok(call.try_as_basic_value().basic())
            }
            Expr::Member { object, .. } if self.names.definition(*object) == console => {
                self.console_log(args)?;
                Ok(None)
            }
            Expr::Member { object, .. } => {
                let (Type::Integer(integer), [divisor]) = (self.types.of(id), args) else {
                    unreachable!("the checker accepts only `div` as a method of a value");
                };
                let left = self.value(*object)?.into_int_value();
                let right = self.value(divisor.value)?.into_int_value();
                let span = self.tree.expr_span(id);
                Ok(Some(self.divide(integer, left, right, span)?.into()))
            }
            _ => unreachable!("the checker accepts only a call of a function"),
        }
    }

    fn console_log(&mut self, args: &[Argument]) -> Built<()> {
        // Every argument is worked out before anything is printed, so a
        // call inside an argument prints its own line first.
        let mut values = Vec::new();
        for argument in args {
            values.push((
                self.value(argument.value)?,
                self.types.used_as(argument.value),
            ));
        }
        for (index, (value, ty)) in values.into_iter().enumerate() {
            if index > 0 {
                self.builder
                    .build_call(self.runtime.console_log_space, &[], "")?;
            }
            match ty {
                Type::Number => {
                    let log = self.runtime.console_log_number;
                    self.builder.build_call(log, &[value.into()], "")?;
                }
                Type::Integer(integer) => {
                    let widest = self.context.i64_type();
                    let value = value.into_int_value();
                    let (value, log) = if integer.is_signed() {
                        let value = self.builder.build_int_s_extend(value, widest, "wide")?;
                        (value, self.runtime.console_log_integer)
                    } else {
                        let value = self.builder.build_int_z_extend(value, widest, "wide")?;
                        (value, self.runtime.console_log_unsigned)
                    };
                    self.builder.build_call(log, &[value.into()], "")?;
                }
                Type::Boolean => {
                    let byte = self.context.i8_type();
                    let value =
                        self.builder
                            .build_int_z_extend(value.into_int_value(), byte, "byte")?;
                    let log = self.runtime.console_log_boolean;
                    self.builder.build_call(log, &[value.into()], "")?;
                }
                Type::String => {
                    let parts = self.string_parts(value)?;
                    self.builder
                        .build_call(self.runtime.console_log_string, &parts, "")?;
                }
                Type::Void | Type::Error | Type::Undecided(_) => {
                    unreachable!("the checker gives every value a type")
                }
            }
        }
        self.builder
            .build_call(self.runtime.console_log_end, &[], "")?;
        Ok(())
    }
}
