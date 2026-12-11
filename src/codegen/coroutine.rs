//! The instructions LLVM gives for a coroutine: a function whose
//! variables are kept in a block of memory, so that it can stop where it
//! waits, return to its caller, and go on later from the same place.
//! An `async` function is compiled as one.
//!
//! Several of them take or give a value LLVM calls a token, which the
//! builder of the `inkwell` crate has no type for. Those calls are made
//! through the C interface of LLVM, here and nowhere else.
// concurrency #starting-tasks

use std::ffi::CString;

use inkwell::intrinsics::Intrinsic;
use inkwell::llvm_sys::core::{
    LLVMBuildCall2, LLVMConstNull, LLVMGlobalGetValueType, LLVMTokenTypeInContext,
};
use inkwell::llvm_sys::prelude::LLVMValueRef;
use inkwell::types::BasicTypeEnum;
use inkwell::values::{AsValueRef, FunctionValue, IntValue, PointerValue};

use super::generator::Generator;

/// A token: what one coroutine instruction gives for another to take.
#[derive(Debug, Clone, Copy)]
pub(super) struct Token(LLVMValueRef);

impl<'ctx> Generator<'ctx, '_> {
    /// The instruction of LLVM called `name`, for the types in `over`
    /// where it is written for more than one.
    fn coroutine_instruction(&self, name: &str, over: &[BasicTypeEnum]) -> FunctionValue<'ctx> {
        let found = Intrinsic::find(name);
        let declared = found.and_then(|found| found.get_declaration(&self.module, over));
        declared.expect("LLVM has the coroutine instructions")
    }

    /// Calls `function` with `args` where a token is among them or is
    /// what the call gives.
    fn call_with_token(
        &self,
        function: FunctionValue<'ctx>,
        args: &[LLVMValueRef],
    ) -> LLVMValueRef {
        let mut args = args.to_vec();
        let name = CString::default();
        // SAFETY: the builder stands in a block, the function is one of
        // this module, and the arguments are values of it with the types
        // the function takes: each caller below passes what its
        // instruction is declared with.
        unsafe {
            LLVMBuildCall2(
                self.builder.as_mut_ptr(),
                LLVMGlobalGetValueType(function.as_value_ref()),
                function.as_value_ref(),
                args.as_mut_ptr(),
                args.len() as u32,
                name.as_ptr(),
            )
        }
    }

    /// The token that stands for no token.
    fn no_token(&self) -> LLVMValueRef {
        // SAFETY: the context is live, and a null value of the token type
        // is the token LLVM calls `none`.
        unsafe { LLVMConstNull(LLVMTokenTypeInContext(self.context.raw())) }
    }

    /// Starts the description of the coroutine being written, whose
    /// caller reaches what is kept at `kept` from the address of its
    /// block.
    pub(super) fn coroutine_id(&self, kept: PointerValue<'ctx>) -> Token {
        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
        let align = self.context.i32_type().const_int(16, false);
        let none = pointer.const_null();
        let args = [
            align.as_value_ref(),
            kept.as_value_ref(),
            none.as_value_ref(),
            none.as_value_ref(),
        ];
        let id = self.coroutine_instruction("llvm.coro.id", &[]);
        Token(self.call_with_token(id, &args))
    }

    /// Whether the coroutine needs a block made for it.
    pub(super) fn coroutine_needs_room(&self, id: Token) -> IntValue<'ctx> {
        let alloc = self.coroutine_instruction("llvm.coro.alloc", &[]);
        let needs = self.call_with_token(alloc, &[id.0]);
        // SAFETY: the instruction gives a bit.
        unsafe { IntValue::new(needs) }
    }

    /// How many bytes the block of the coroutine has.
    pub(super) fn coroutine_size(&self) -> IntValue<'ctx> {
        let size = self.coroutine_instruction("llvm.coro.size", &[self.size_type.into()]);
        let call = self.builder.build_call(size, &[], "size");
        let call = call.expect("the builder stands in a block");
        call.try_as_basic_value()
            .expect_basic("the instruction gives a size")
            .into_int_value()
    }

    /// Begins the coroutine in the block at `room`, and gives the
    /// address a caller knows it by.
    pub(super) fn coroutine_begin(
        &self,
        id: Token,
        room: PointerValue<'ctx>,
    ) -> PointerValue<'ctx> {
        let begin = self.coroutine_instruction("llvm.coro.begin", &[]);
        let handle = self.call_with_token(begin, &[id.0, room.as_value_ref()]);
        // SAFETY: the instruction gives an address.
        unsafe { PointerValue::new(handle) }
    }

    /// Notes where the coroutine at `handle` goes on from, ahead of the
    /// stop that comes next: from here on another piece of code may go
    /// on with it or end it.
    pub(super) fn coroutine_save(&self, handle: PointerValue<'ctx>) -> Token {
        let save = self.coroutine_instruction("llvm.coro.save", &[]);
        Token(self.call_with_token(save, &[handle.as_value_ref()]))
    }

    /// Stops the coroutine here. What it gives says how the code got
    /// past the stop: 0 when the coroutine goes on, 1 when it is ended
    /// early, and any other number when it only returns to its caller.
    /// The last stop of a coroutine is `last`: it does not go on from
    /// there.
    pub(super) fn coroutine_suspend(&self, save: Token, last: bool) -> IntValue<'ctx> {
        let last = self.context.bool_type().const_int(u64::from(last), false);
        let suspend = self.coroutine_instruction("llvm.coro.suspend", &[]);
        let how = self.call_with_token(suspend, &[save.0, last.as_value_ref()]);
        // SAFETY: the instruction gives a byte.
        unsafe { IntValue::new(how) }
    }

    /// The block of memory to free for the coroutine at `handle`.
    pub(super) fn coroutine_room(
        &self,
        id: Token,
        handle: PointerValue<'ctx>,
    ) -> PointerValue<'ctx> {
        let free = self.coroutine_instruction("llvm.coro.free", &[]);
        let room = self.call_with_token(free, &[id.0, handle.as_value_ref()]);
        // SAFETY: the instruction gives an address.
        unsafe { PointerValue::new(room) }
    }

    /// Marks the end of the code of the coroutine at `handle`: what
    /// follows is what returns to the caller.
    pub(super) fn coroutine_end(&self, handle: PointerValue<'ctx>) {
        let unwinds = self.context.bool_type().const_zero();
        let end = self.coroutine_instruction("llvm.coro.end", &[]);
        let args = [
            handle.as_value_ref(),
            unwinds.as_value_ref(),
            self.no_token(),
        ];
        self.call_with_token(end, &args);
    }

    /// Marks `function` as a coroutine for LLVM to split into the code
    /// that starts it, the code that goes on with it and the code that
    /// ends it early.
    pub(super) fn mark_coroutine(&self, function: FunctionValue<'ctx>) {
        let kind = inkwell::attributes::Attribute::get_named_enum_kind_id("presplitcoroutine");
        let attribute = self.context.create_enum_attribute(kind, 0);
        function.add_attribute(inkwell::attributes::AttributeLoc::Function, attribute);
    }
}
