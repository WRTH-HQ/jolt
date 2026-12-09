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
            let value = self.builder.build_load(self.llvm_type(ty), place, "held")?;
            self.release(value, ty)?;
        }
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
