//! Results: making one with `Ok` and `Err`, what `try` and `catch` do with
//! one that holds an error, and `panic`.
// errors

use inkwell::IntPredicate;
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, IntValue};

use crate::syntax::{Argument, CatchHandler, ExprId, FunctionId, Symbol};
use crate::types::{Outcome, Type};

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    /// Writes `Ok(args)` or `Err(args)`, the call `id`: the object that
    /// holds the value or the error.
    // errors #returning-a-result
    pub(super) fn outcome_made(
        &mut self,
        id: ExprId,
        holds_value: bool,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let held = match args.first() {
            Some(argument) => Some(self.value(argument.value)?),
            None => None,
        };
        self.outcome_object(self.types.of(id), holds_value, held)
    }

    /// An object of the type `ty`, one of the two a `Result` is made of:
    /// its field `ok` says whether it `holds_value`, and `held` is the
    /// value or the error.
    pub(super) fn outcome_object(
        &mut self,
        ty: Type,
        holds_value: bool,
        held: Option<BasicValueEnum<'ctx>>,
    ) -> Built<BasicValueEnum<'ctx>> {
        let Type::Object(object) = ty else {
            unreachable!("a `Result` is made of two object types");
        };
        let mut made = self.object_type(object).get_undef();
        let told = self.llvm_type(Type::Boolean).into_int_type();
        let told = told.const_int(u64::from(holds_value), false);
        for (index, field) in self.types.fields(object).iter().enumerate() {
            let value = match field.always {
                Some(_) => told.into(),
                None => held.expect("the checker accepts only a result with its value"),
            };
            let with_field = self
                .builder
                .build_insert_value(made, value, index as u32, "made")?;
            made = with_field.into_struct_value();
        }
        Ok(made.into())
    }

    /// Whether `result`, of the `Result` type `ty`, holds a value and not
    /// an error.
    pub(super) fn worked(
        &mut self,
        result: BasicValueEnum<'ctx>,
        ty: Type,
        outcome: Outcome,
    ) -> Built<IntValue<'ctx>> {
        let held = self.held_tag(result)?;
        let ok = self.tag(ty, outcome.ok);
        self.builder
            .build_int_compare(IntPredicate::EQ, held, ok, "worked")
    }

    /// What `result`, of the `Result` type `ty`, holds in the field named
    /// `name` of the object type `side`, which the checker has shown it
    /// to be.
    pub(super) fn held_in(
        &mut self,
        result: BasicValueEnum<'ctx>,
        ty: Type,
        side: Type,
        name: Symbol,
    ) -> Built<BasicValueEnum<'ctx>> {
        let Type::Object(object) = side else {
            unreachable!("a `Result` is made of two object types");
        };
        let fields = self.types.fields(object);
        let index = fields.iter().position(|field| field.name == name);
        let index = index.expect("the side of the result has the field");
        let object = self.out_of_union(result, ty, side)?;
        self.builder
            .build_extract_value(object.into_struct_value(), index as u32, "held")
    }

    /// Writes `try operand`, the expression `id`: the value the result
    /// holds, after a return of its error where it holds one.
    // errors #try-pass-the-error-up
    pub(super) fn tried(
        &mut self,
        id: ExprId,
        operand: ExprId,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let ty = self.types.of(operand);
        let outcome = self.types.outcome(ty);
        let outcome = outcome.expect("the checker accepts only `try` of a `Result`");
        let result = self.value(operand)?;
        let function = self.function();
        let failed = self.context.append_basic_block(function, "failed");
        let went_on = self.context.append_basic_block(function, "went_on");
        let worked = self.worked(result, ty, outcome)?;
        self.builder
            .build_conditional_branch(worked, went_on, failed)?;

        self.builder.position_at_end(failed);
        let (from, to) = self.types.tried(id).expect("the checker notes each `try`");
        let error = self.held_in(result, ty, outcome.err, self.tree.result_field("error"))?;
        let error = self.widen(error, from, to)?;
        let returned = self.returning;
        let sides = self.types.outcome(returned);
        let sides = sides.expect("the checker accepts `try` only where a `Result` is returned");
        let made = self.outcome_object(sides.err, false, Some(error))?;
        let made = self.widen(made, sides.err, returned)?;
        self.let_go_of_held()?;
        self.release_scopes(0, None)?;
        self.give_back(Some(made))?;

        self.builder.position_at_end(went_on);
        if outcome.value == Type::Void {
            return Ok(None);
        }
        let value = self.held_in(result, ty, outcome.ok, self.tree.result_field("value"))?;
        Ok(Some(value))
    }

    /// Writes `call catch handler`, the expression `id`: the value the
    /// result holds, or what the handler gives where it holds an error.
    // errors #catch-deal-with-it-here
    pub(super) fn caught(
        &mut self,
        id: ExprId,
        call: ExprId,
        handler: &CatchHandler,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let ty = self.types.of(call);
        let outcome = self.types.outcome(ty);
        let outcome = outcome.expect("the checker accepts only `catch` after a `Result`");
        let result = self.value(call)?;
        let function = self.function();
        let failed = self.context.append_basic_block(function, "failed");
        let went_on = self.context.append_basic_block(function, "went_on");
        let after = self.context.append_basic_block(function, "after");
        let worked = self.worked(result, ty, outcome)?;
        self.builder
            .build_conditional_branch(worked, went_on, failed)?;

        self.builder.position_at_end(went_on);
        let gives_value = outcome.value != Type::Void;
        let mut values = Vec::new();
        if gives_value {
            let field = self.tree.result_field("value");
            let value = self.held_in(result, ty, outcome.ok, field)?;
            let end = self.builder.get_insert_block().expect("inside a function");
            values.push((value, end));
        }
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(failed);
        let field = self.tree.result_field("error");
        let error = self.held_in(result, ty, outcome.err, field)?;
        match handler {
            CatchHandler::Fallback(fallback) => {
                self.end(error, outcome.error)?;
                match (gives_value, self.expr(*fallback)?) {
                    (true, Some(fallen)) => {
                        let end = self.builder.get_insert_block().expect("inside a function");
                        values.push((fallen, end));
                    }
                    // `panic` gives no value, and nothing runs after it.
                    (true, None) => {
                        self.builder.build_unreachable()?;
                    }
                    (false, _) => {}
                }
            }
            CatchHandler::Block { body, .. } => {
                self.enter();
                match self.names.caught(id) {
                    Some(variable) => {
                        let place = self.room(outcome.error)?;
                        self.builder.build_store(place, error)?;
                        self.variables.insert(variable, place);
                        self.own(place, outcome.error);
                        self.arm(place, outcome.error)?;
                    }
                    None => self.end(error, outcome.error)?,
                }
                self.stmt(*body)?;
                self.leave()?;
            }
            CatchHandler::Arrow(function) => {
                let fallen = self.handler_called(*function, error, outcome.error)?;
                match (gives_value, fallen) {
                    (true, Some(fallen)) => {
                        let end = self.builder.get_insert_block().expect("inside a function");
                        values.push((fallen, end));
                    }
                    (false, Some(unused)) => self.end(unused, self.types.result(*function))?,
                    (_, None) => {}
                }
            }
        }
        if !self.ended() {
            self.builder.build_unconditional_branch(after)?;
        }

        self.builder.position_at_end(after);
        if !gives_value {
            return Ok(None);
        }
        let value = self
            .builder
            .build_phi(self.llvm_type(outcome.value), "value")?;
        for (given, end) in &values {
            value.add_incoming(&[(given, *end)]);
        }
        Ok(Some(value.as_basic_value()))
    }

    /// Writes the call of `function`, the handler of a `catch`, with
    /// `error`, the `ty` its call failed with. Gives what it returns.
    // errors #catch-deal-with-it-here
    fn handler_called(
        &mut self,
        function: FunctionId,
        error: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let mut values: Vec<BasicMetadataValueEnum<'ctx>> = Vec::new();
        let takes_error = !self.tree.function(function).params.is_empty();
        // An object is lent from a place of its own, and any other value
        // is the handler's to free.
        let mut lent = None;
        match (takes_error, self.is_lent(ty)) {
            (true, true) => {
                let place = self.room(ty)?;
                self.builder.build_store(place, error)?;
                values.push(place.into());
                lent = Some(place);
            }
            (true, false) => values.push(error.into()),
            (false, _) => self.end(error, ty)?,
        }
        for &variable in self.names.captures(function) {
            values.push(self.variables[&variable].into());
        }
        let call = self
            .builder
            .build_call(self.functions[&function], &values, "")?;
        if let Some(place) = lent {
            let held = self
                .builder
                .build_load(self.llvm_type(ty), place, "error")?;
            // The handler may have kept the error, which is then its
            // new owner's to clean up.
            if self.ownership.keeps(function, 0) {
                self.release(held, ty)?;
            } else {
                self.end(held, ty)?;
            }
        }
        Ok(call.try_as_basic_value().basic())
    }

    /// Writes `panic(args)`, the call `id`: the program stops with the
    /// message, and names the line.
    // errors #errors-and-bugs-are-different-things
    pub(super) fn panic_called(&mut self, id: ExprId, args: &[Argument]) -> Built<()> {
        let message = match args.first() {
            Some(argument) => self.value(argument.value)?,
            None => unreachable!("the checker accepts only `panic` with a message"),
        };
        let position = self.source.position(self.tree.expr_span(id).start);
        let place = format!(
            "{}:{}:{}",
            self.source.path(),
            position.line,
            position.column
        );
        let place = self.string_constant(&place)?;
        let [start, length] = self.string_parts(message)?;
        let [place_start, place_length] = self.string_parts(place)?;
        let stopped = [start, length, place_start, place_length];
        self.builder.build_call(self.runtime.panic, &stopped, "")?;
        self.builder.build_unreachable()?;
        // What is written after this never runs, and still needs a block
        // to be written in.
        let never = self.context.append_basic_block(self.function(), "never");
        self.builder.position_at_end(never);
        Ok(())
    }

    /// Writes what the program does with what `main` returned, `result`
    /// of the `Result` type `ty`: where it holds an error, the error is
    /// printed and the program ends as one that failed.
    // errors #main
    pub(super) fn main_returned(&mut self, result: BasicValueEnum<'ctx>, ty: Type) -> Built<()> {
        let outcome = self.types.outcome(ty);
        let outcome = outcome.expect("the checker accepts only a `Result` from `main`");
        let function = self.function();
        let failed = self.context.append_basic_block(function, "failed");
        let went_on = self.context.append_basic_block(function, "went_on");
        let worked = self.worked(result, ty, outcome)?;
        self.builder
            .build_conditional_branch(worked, went_on, failed)?;

        self.builder.position_at_end(failed);
        let stream = self.context.i32_type().const_int(2, false);
        let field = self.tree.result_field("error");
        let error = self.held_in(result, ty, outcome.err, field)?;
        let word = self.string_constant("error:")?;
        self.log(stream, word, Type::String)?;
        self.builder
            .build_call(self.runtime.console_log_space, &[stream.into()], "")?;
        self.log(stream, error, outcome.error)?;
        self.builder
            .build_call(self.runtime.console_log_end, &[stream.into()], "")?;
        self.builder.build_call(self.runtime.failed, &[], "")?;
        self.builder.build_unreachable()?;

        self.builder.position_at_end(went_on);
        Ok(())
    }
}
