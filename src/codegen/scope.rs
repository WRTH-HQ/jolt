//! The variables that hold a string, and the points where each stops
//! holding it: the end of its block, and every jump out of that block.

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
        if ty == Type::String {
            let scope = self.scopes.last_mut();
            scope.expect("inside a function").push(place);
        }
    }

    /// Lets go of what the variables of every scope from `depth` inwards
    /// hold, which is what a jump out of those scopes has to do first.
    pub(super) fn release_scopes_from(&mut self, depth: usize) -> Built<()> {
        let places: Vec<PointerValue> = self.scopes[depth..].iter().flatten().copied().collect();
        for place in places.into_iter().rev() {
            let value = self.builder.build_load(self.string_type, place, "held")?;
            self.release(value, Type::String)?;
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
        if ty != Type::String {
            self.builder.build_store(place, new)?;
            return Ok(());
        }
        let old = self.builder.build_load(self.string_type, place, "old")?;
        self.builder.build_store(place, new)?;
        self.release(old, ty)
    }
}
