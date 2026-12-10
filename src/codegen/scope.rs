//! The variables that hold a counted value, and the points where each
//! stops holding it: the end of its block, and every jump out of that
//! block.

use inkwell::values::{BasicValueEnum, PointerValue};

use crate::types::Type;

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn enter(&mut self) {
        self.scopes.push(Vec::new());
    }

    /// Ends the innermost scope. Code that runs off its end lets go of
    /// what its variables hold.
    pub(super) fn leave(&mut self) -> Built<()> {
        if !self.ended() {
            self.release_scopes_from(self.scopes.len() - 1)?;
        }
        self.scopes.pop();
        Ok(())
    }

    /// Records that the innermost scope has a new variable, kept at
    /// `place`, which holds the value it was given.
    pub(super) fn own(&mut self, place: PointerValue<'ctx>, ty: Type) {
        if self.holds_counted(ty) {
            let scope = self.scopes.last_mut();
            scope.expect("inside a function").push((place, ty));
        }
    }

    /// Lets go of what the variables of every scope from `depth` inwards
    /// hold, which is what a jump out of those scopes has to do first.
    pub(super) fn release_scopes_from(&mut self, depth: usize) -> Built<()> {
        self.release_scopes(depth, None)
    }

    /// Lets go of what the variables of every scope from `depth` inwards
    /// hold, apart from the variable kept at `moved`, whose value goes
    /// somewhere else.
    pub(super) fn release_scopes(
        &mut self,
        depth: usize,
        moved: Option<PointerValue<'ctx>>,
    ) -> Built<()> {
        let held: Vec<(PointerValue, Type)> =
            self.scopes[depth..].iter().flatten().copied().collect();
        for (place, ty) in held.into_iter().rev() {
            if Some(place) == moved {
                continue;
            }
            // ownership #3
            if let Some(&flag) = self.made.get(&place) {
                self.release_made(place, ty, flag)?;
                continue;
            }
            let value = self.builder.build_load(self.llvm_type(ty), place, "held")?;
            self.release(value, ty)?;
        }
        Ok(())
    }

    /// Keeps an object that was made for a call, at `place`, until the
    /// innermost scope ends: the result of the call can be a part of it.
    /// The code may get to the end of the scope without having made it.
    // ownership #3
    pub(super) fn own_once_made(&mut self, place: PointerValue<'ctx>, ty: Type) -> Built<()> {
        if !self.holds_counted(ty) {
            return Ok(());
        }
        let flag_type = self.context.bool_type();
        let flag = self.room_of(flag_type)?;
        let entry = self.function().get_first_basic_block();
        let entry = entry.expect("the function has its first block");
        let at_start = self.context.create_builder();
        let after_room = flag
            .as_instruction()
            .and_then(|room| room.get_next_instruction());
        match after_room {
            Some(next) => at_start.position_before(&next),
            None => at_start.position_at_end(entry),
        }
        at_start.build_store(flag, flag_type.const_zero())?;
        self.builder.build_store(flag, flag_type.const_all_ones())?;
        self.made.insert(place, flag);
        let scope = self.scopes.last_mut();
        scope.expect("inside a function").push((place, ty));
        Ok(())
    }

    fn release_made(
        &mut self,
        place: PointerValue<'ctx>,
        ty: Type,
        flag: PointerValue<'ctx>,
    ) -> Built<()> {
        let function = self.function();
        let held = self.context.append_basic_block(function, "made");
        let after = self.context.append_basic_block(function, "after");
        let flag_type = self.context.bool_type();
        let is_made = self.builder.build_load(flag_type, flag, "is_made")?;
        self.builder
            .build_conditional_branch(is_made.into_int_value(), held, after)?;
        self.builder.position_at_end(held);
        let value = self.builder.build_load(self.llvm_type(ty), place, "held")?;
        self.release(value, ty)?;
        self.builder.build_store(flag, flag_type.const_zero())?;
        self.builder.build_unconditional_branch(after)?;
        self.builder.position_at_end(after);
        Ok(())
    }

    /// Gives a variable that already has a value a new one, and lets go of
    /// the one from before.
    pub(super) fn replace(
        &mut self,
        place: PointerValue<'ctx>,
        new: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        if !self.holds_counted(ty) {
            self.builder.build_store(place, new)?;
            return Ok(());
        }
        let old = self.builder.build_load(self.llvm_type(ty), place, "old")?;
        self.builder.build_store(place, new)?;
        self.release(old, ty)
    }
}
