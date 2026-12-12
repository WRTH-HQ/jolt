//! The variables that hold a counted value, and the points where each
//! stops holding it: the end of its block, and every jump out of that
//! block.

use inkwell::values::{BasicValue, BasicValueEnum, PointerValue};

use jolt_sema::names::Definition;
use jolt_sema::types::Type;
use jolt_syntax::syntax::ExprId;

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn enter(&mut self) {
        self.scopes.push(Vec::new());
    }

    pub(super) fn leave(&mut self) -> Built<()> {
        if !self.ended() {
            self.release_scopes_from(self.scopes.len() - 1)?;
        }
        self.scopes.pop();
        Ok(())
    }

    pub(super) fn own(&mut self, place: PointerValue<'ctx>, ty: Type) {
        if self.is_held(ty) {
            let scope = self.scopes.last_mut();
            scope.expect("inside a function").push((place, ty));
        }
    }

    pub(super) fn release_scopes_from(&mut self, depth: usize) -> Built<()> {
        self.release_scopes(depth, None)
    }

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
            self.end_of(place, value, ty)?;
        }
        Ok(())
    }

    // objects #classes
    pub(super) fn arm(&mut self, place: PointerValue<'ctx>, ty: Type) -> Built<()> {
        if !self.types.has_cleanup(ty) {
            return Ok(());
        }
        let flag_type = self.context.bool_type();
        let flag = match self.armed.get(&place) {
            Some(&flag) => flag,
            None => self.room_of(flag_type)?,
        };
        self.builder.build_store(flag, flag_type.const_all_ones())?;
        self.armed.insert(place, flag);
        Ok(())
    }

    pub(super) fn handed_on(&mut self, id: ExprId) -> Built<()> {
        if !self.ownership.hands_on(id) {
            return Ok(());
        }
        let Some(Definition::Variable(variable)) = self.names.definition(id) else {
            return Ok(());
        };
        let flag = self
            .variables
            .get(&variable)
            .and_then(|place| self.armed.get(place));
        if let Some(&flag) = flag {
            let gone = self.context.bool_type().const_zero();
            self.builder.build_store(flag, gone)?;
        }
        Ok(())
    }

    fn end_of(
        &mut self,
        place: PointerValue<'ctx>,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        let Some(&flag) = self.armed.get(&place) else {
            return self.end(value, ty);
        };
        let function = self.function();
        let mine = self.context.append_basic_block(function, "mine");
        let moved = self.context.append_basic_block(function, "moved");
        let after = self.context.append_basic_block(function, "after");
        let is_mine = self
            .builder
            .build_load(self.context.bool_type(), flag, "is_mine")?;
        self.builder
            .build_conditional_branch(is_mine.into_int_value(), mine, moved)?;
        self.builder.position_at_end(mine);
        self.end(value, ty)?;
        self.builder.build_unconditional_branch(after)?;
        self.builder.position_at_end(moved);
        self.release(value, ty)?;
        self.builder.build_unconditional_branch(after)?;
        self.builder.position_at_end(after);
        Ok(())
    }

    pub(super) fn own_once_made(&mut self, place: PointerValue<'ctx>, ty: Type) -> Built<()> {
        if !self.is_held(ty) {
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
        self.end_of(place, value, ty)?;
        self.builder.build_store(flag, flag_type.const_zero())?;
        self.builder.build_unconditional_branch(after)?;
        self.builder.position_at_end(after);
        Ok(())
    }

    pub(super) fn replace(
        &mut self,
        place: PointerValue<'ctx>,
        new: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        if !self.is_held(ty) {
            let store = self.builder.build_store(place, new)?;
            self.tag_data(store);
            return Ok(());
        }
        let old = self.builder.build_load(self.llvm_type(ty), place, "old")?;
        let store = self.builder.build_store(place, new)?;
        self.tag_data(store);
        self.end_of(place, old, ty)?;
        // The variable has an object of its own again.
        if self.armed.contains_key(&place) {
            self.arm(place, ty)?;
        }
        Ok(())
    }

    pub(super) fn replace_packed(
        &mut self,
        place: PointerValue<'ctx>,
        new: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        if !self.is_held(ty) {
            let store = self.builder.build_store(place, new)?;
            let _ = store.set_alignment(1);
            return Ok(());
        }
        let old = self.builder.build_load(self.llvm_type(ty), place, "old")?;
        if let Some(instruction) = old.as_instruction_value() {
            let _ = instruction.set_alignment(1);
        }
        let store = self.builder.build_store(place, new)?;
        let _ = store.set_alignment(1);
        self.end_of(place, old, ty)?;
        if self.armed.contains_key(&place) {
            self.arm(place, ty)?;
        }
        Ok(())
    }
}
