//! Channels: making one, sending and receiving through one, closing
//! one, and `for await` through the values one gives.
//!
//! The runtime keeps a channel and the values in it as bytes. What a
//! value is depends on its type, so the code that makes what `receive`
//! gives of a value, takes a value back out of that, and lets go of a
//! value is written here, as functions the runtime calls.
// concurrency #two-ways-for-tasks-to-exchange-data

use inkwell::module::Linkage;
use inkwell::values::{BasicValueEnum, FunctionValue, PointerValue};
use inkwell::{AddressSpace, FloatPredicate};

use crate::syntax::{Argument, ExprId, Name, PatternId, StmtId};
use crate::types::{Channel, Type};

use super::bug::Bug;
use super::generator::{Breakable, Built, Generator};

/// The functions the runtime calls for the channels of one type.
#[derive(Clone, Copy)]
pub(super) struct ChannelCode<'ctx> {
    received: FunctionValue<'ctx>,
    ended: FunctionValue<'ctx>,
    unreceived: FunctionValue<'ctx>,
    let_go: Option<FunctionValue<'ctx>>,
}

impl<'ctx> Generator<'ctx, '_> {
    /// Writes `new Channel<T>(args)`, the expression `id`: the handle of
    /// a new channel.
    pub(super) fn channel_made(
        &mut self,
        id: ExprId,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let Type::Channel(channel) = self.types.of(id) else {
            unreachable!("the checker gives a new channel its type");
        };
        let size = self.size_type;
        let capacity = match args.first() {
            Some(capacity) => {
                let number = self.value(capacity.value)?.into_float_value();
                let is_count = self.is_count(number)?;
                let one = self.context.f64_type().const_float(1.0);
                let holds_one = self.builder.build_float_compare(
                    FloatPredicate::OGE,
                    number,
                    one,
                    "holds_one",
                )?;
                let fine = self.builder.build_and(is_count, holds_one, "fine")?;
                let what = "a channel was given a capacity that is not a whole number from 1 up";
                let span = self.tree.expr_span(capacity.value);
                self.guard(fine, Bug::InvalidCount, span, what)?;
                self.builder
                    .build_float_to_unsigned_int(number, size, "capacity")?
            }
            None => size.const_int(1, false),
        };
        let code = self.channel_code(channel)?;
        let sent = self.types.sent(channel);
        let element = self.target.get_abi_size(&self.llvm_type(sent));
        let pointer = self.context.ptr_type(AddressSpace::default());
        let let_go = match code.let_go {
            Some(let_go) => let_go.as_global_value().as_pointer_value(),
            None => pointer.const_null(),
        };
        let made = self.builder.build_call(
            self.runtime.channel_new,
            &[
                capacity.into(),
                size.const_int(element, false).into(),
                code.received.as_global_value().as_pointer_value().into(),
                code.ended.as_global_value().as_pointer_value().into(),
                code.unreceived.as_global_value().as_pointer_value().into(),
                let_go.into(),
            ],
            "channel",
        )?;
        Ok(made.try_as_basic_value().expect_basic("a channel is made"))
    }

    /// Writes the call `id` of `object.name(args)`, where `object` is a
    /// channel: `send`, `receive` or `close`.
    pub(super) fn channel_method(
        &mut self,
        id: ExprId,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let ty = self.types.of(object);
        let Type::Channel(channel) = ty else {
            unreachable!("the checker accepts these methods on a channel only");
        };
        let handle = self.value(object)?;
        let given = match self.tree.text(name.symbol) {
            "send" => {
                let closed = self.builder.build_call(
                    self.runtime.channel_closed,
                    &[handle.into()],
                    "closed",
                )?;
                let closed = closed
                    .try_as_basic_value()
                    .expect_basic("the runtime answers with a byte")
                    .into_int_value();
                let open = self.builder.build_int_compare(
                    inkwell::IntPredicate::EQ,
                    closed,
                    self.context.i8_type().const_zero(),
                    "open",
                )?;
                let what = "the channel is closed, and nothing more is sent on it";
                self.guard(open, Bug::ClosedChannel, self.tree.expr_span(id), what)?;
                // The value moves into the channel.
                let sent = self.value(args[0].value)?;
                let place = self.room(self.types.sent(channel))?;
                self.builder.build_store(place, sent)?;
                let task = self.builder.build_call(
                    self.runtime.channel_send,
                    &[handle.into(), place.into()],
                    "sending",
                )?;
                task.try_as_basic_value().basic()
            }
            "receive" => {
                let given = self.types.received(channel);
                let size = self.target.get_abi_size(&self.llvm_type(given));
                let size = self.size_type.const_int(size, false);
                let task = self.builder.build_call(
                    self.runtime.channel_receive,
                    &[handle.into(), size.into()],
                    "receiving",
                )?;
                task.try_as_basic_value().basic()
            }
            "close" => {
                self.builder
                    .build_call(self.runtime.channel_close, &[handle.into()], "")?;
                None
            }
            _ => unreachable!("the checker accepts only the methods a channel has"),
        };
        self.release(handle, ty)?;
        Ok(given)
    }

    /// The functions the runtime calls for a channel of the type
    /// `channel`.
    fn channel_code(&mut self, channel: Channel) -> Built<ChannelCode<'ctx>> {
        if let Some(&code) = self.channels.get(&channel) {
            return Ok(code);
        }
        let outside = self.builder.get_insert_block();
        let pointer = self.context.ptr_type(AddressSpace::default());
        let nothing = self.context.void_type();
        let byte = self.context.i8_type();
        let sent = self.types.sent(channel);
        let given = self.types.received(channel);
        let (sent_type, given_type) = (self.llvm_type(sent), self.llvm_type(given));
        let two = nothing.fn_type(&[pointer.into(), pointer.into()], false);
        let one = nothing.fn_type(&[pointer.into()], false);
        let begin = |generator: &Self, name: &str, ty| {
            let code = generator
                .module
                .add_function(name, ty, Some(Linkage::Internal));
            let entry = generator.context.append_basic_block(code, "entry");
            generator.builder.position_at_end(entry);
            code
        };
        let address = |code: FunctionValue<'ctx>, at: u32| -> PointerValue<'ctx> {
            let param = code.get_nth_param(at).expect("declared with it");
            param.into_pointer_value()
        };

        let received = begin(self, "jolt.channel.received", two);
        let value = self
            .builder
            .build_load(sent_type, address(received, 0), "sent")?;
        let some = self.some(value, given)?;
        self.builder.build_store(address(received, 1), some)?;
        self.builder.build_return(None)?;

        let ended = begin(self, "jolt.channel.ended", one);
        self.builder
            .build_store(address(ended, 0), self.null(given))?;
        self.builder.build_return(None)?;

        let back = byte.fn_type(&[pointer.into(), pointer.into()], false);
        let unreceived = begin(self, "jolt.channel.unreceived", back);
        let held = self
            .builder
            .build_load(given_type, address(unreceived, 0), "given")?;
        let present = self.is_present(held, given)?;
        let has = self.context.append_basic_block(unreceived, "has");
        let end = self.context.append_basic_block(unreceived, "end");
        self.builder.build_conditional_branch(present, has, end)?;
        self.builder.position_at_end(has);
        let inside = self.unwrapped(held, given)?;
        self.builder.build_store(address(unreceived, 1), inside)?;
        self.builder.build_unconditional_branch(end)?;
        self.builder.position_at_end(end);
        let present = self.builder.build_int_z_extend(present, byte, "present")?;
        self.builder.build_return(Some(&present))?;

        let let_go = match self.is_held(sent) {
            true => {
                let let_go = begin(self, "jolt.channel.let_go", one);
                let value = self
                    .builder
                    .build_load(sent_type, address(let_go, 0), "sent")?;
                self.end(value, sent)?;
                self.builder.build_return(None)?;
                Some(let_go)
            }
            false => None,
        };
        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        let code = ChannelCode {
            received,
            ended,
            unreceived,
            let_go,
        };
        self.channels.insert(channel, code);
        Ok(code)
    }

    /// Writes `for await (pattern of iterable) body`: each round waits
    /// for the next value of the channel, which is the round's own, and
    /// the loop ends once the channel is closed and empty.
    pub(super) fn for_await(
        &mut self,
        pattern: PatternId,
        iterable: ExprId,
        body: StmtId,
    ) -> Built<()> {
        let ty = self.types.of(iterable);
        let Type::Channel(channel) = ty else {
            unreachable!("the checker accepts `for await` through a channel only");
        };
        let sent = self.types.sent(channel);
        let given = self.types.received(channel);
        let variable = self.names.binding(pattern);
        let variable = variable.expect("the checker accepts only a named loop variable");
        // The loop holds the channel while it runs.
        self.enter();
        let handle = self.value(iterable)?;
        let held = self.room(ty)?;
        self.builder.build_store(held, handle)?;
        self.own(held, ty);
        let function = self.function();
        let round = self.context.append_basic_block(function, "round");
        let run = self.context.append_basic_block(function, "run");
        let end = self.context.append_basic_block(function, "end");
        self.builder.build_unconditional_branch(round)?;

        self.builder.position_at_end(round);
        let size = self.target.get_abi_size(&self.llvm_type(given));
        let size = self.size_type.const_int(size, false);
        let task = self.builder.build_call(
            self.runtime.channel_receive,
            &[handle.into(), size.into()],
            "receiving",
        )?;
        let task = task
            .try_as_basic_value()
            .expect_basic("a receive is a task");
        let next = self.waited_for(task.into_pointer_value(), given)?;
        let next = next.expect("a receive gives a value or `null`");
        let present = self.is_present(next, given)?;
        self.builder.build_conditional_branch(present, run, end)?;

        self.builder.position_at_end(run);
        self.breakables.push(Breakable {
            next: Some(round),
            end,
            depth: self.scopes.len(),
        });
        self.enter();
        let place = self.room(sent)?;
        let value = self.unwrapped(next, given)?;
        self.builder.build_store(place, value)?;
        self.variables.insert(variable, place);
        self.own(place, sent);
        self.stmt(body)?;
        self.leave()?;
        self.breakables.pop();
        if !self.ended() {
            self.builder.build_unconditional_branch(round)?;
        }

        self.builder.position_at_end(end);
        self.leave()
    }
}
