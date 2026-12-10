//! A borrow that may be `null`: what a function gives when its result is
//! a `T?` and it returns a borrow. It is the address of the object where
//! it is kept, or no address for `null`, so an element of an array is
//! lent as it is, with no room for a `null` beside it.
// ownership #3

use inkwell::AddressSpace;
use inkwell::values::{BasicValueEnum, IntValue, PointerValue};

use crate::names::Definition;
use crate::syntax::{BinaryOp, Expr, ExprId};
use crate::types::Type;

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    /// Whether `id` gives a borrow that may be `null`: a call of a
    /// function that lends one, or a name declared with such a call.
    pub(super) fn is_lent_or_null(&self, id: ExprId) -> bool {
        match self.tree.expr(id) {
            Expr::Name(_) => match self.names.definition(id) {
                Some(Definition::Variable(variable)) => self.ownership.borrows_or_null(variable),
                _ => false,
            },
            Expr::Call { callee, .. } => self
                .lender(*callee)
                .is_some_and(|function| self.types.lends_or_null(function)),
            _ => false,
        }
    }

    /// The address that `id` gives, where [`Self::is_lent_or_null`]: of
    /// the object it borrows, or none for `null`. A call is made here.
    pub(super) fn lent_address(&mut self, id: ExprId) -> Built<PointerValue<'ctx>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        match self.tree.expr(id) {
            Expr::Call { callee, args, .. } => {
                let function = self.lender(*callee);
                let function = function.expect("the call lends its result");
                let receiver = match self.tree.expr(*callee) {
                    Expr::Member { object, .. } => Some(*object),
                    _ => None,
                };
                let address = self.called_on(function, args, receiver)?;
                let address = address.expect("a borrowed result is an address");
                Ok(address.into_pointer_value())
            }
            _ => {
                let (slot, _) = self.variable_place(id);
                let address = self.builder.build_load(pointer, slot, "lent")?;
                Ok(address.into_pointer_value())
            }
        }
    }

    /// Whether `address`, a borrow that may be `null`, is of an object.
    pub(super) fn has_object(&self, address: PointerValue<'ctx>) -> Built<IntValue<'ctx>> {
        self.builder.build_is_not_null(address, "is_lent")
    }

    /// The value that `address`, a borrow that may be `null`, stands
    /// for, as a `ty`: a copy of the object that holds its own strings,
    /// or `null`.
    pub(super) fn lent_value(
        &mut self,
        address: PointerValue<'ctx>,
        ty: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        let inner = self.inner(ty);
        let function = self.function();
        let there = self.context.append_basic_block(function, "lent");
        let after = self.context.append_basic_block(function, "after");
        let present = self.has_object(address)?;
        let start = self.builder.get_insert_block().expect("inside a function");
        self.builder
            .build_conditional_branch(present, there, after)?;

        self.builder.position_at_end(there);
        let held = self
            .builder
            .build_load(self.llvm_type(inner), address, "held")?;
        self.retain(held, inner)?;
        let some = self.some(held, ty)?;
        let there_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let value = self.builder.build_phi(self.llvm_type(ty), "value")?;
        value.add_incoming(&[(&some, there_end), (&self.null(ty), start)]);
        Ok(value.as_basic_value())
    }

    /// The address of the object that `id` gives, or none where it gives
    /// `null`, for a function to return as a borrow of the type `result`,
    /// which may be `null`.
    pub(super) fn lent_or_null(&mut self, id: ExprId, result: Type) -> Built<PointerValue<'ctx>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let ty = self.types.of(id);
        if ty == Type::Null {
            self.value(id)?;
            return Ok(pointer.const_null());
        }
        if matches!(
            self.tree.expr(id),
            Expr::Conditional { .. }
                | Expr::Binary {
                    op: BinaryOp::NullishOr,
                    ..
                }
        ) {
            return self.picked_place(id, Some(result));
        }
        if self.is_lent_or_null(id) && matches!(ty, Type::Optional(_)) {
            return self.lent_address(id);
        }
        if let Type::Optional(_) = ty {
            // The object is kept with room for a `null` beside it.
            let place = self.declared_place(id)?;
            let (place, declared, _) = place.expect("the checker accepts only a place here");
            let held = self
                .builder
                .build_load(self.llvm_type(declared), place, "held")?;
            let present = self.is_present(held, declared)?;
            let inside = self.narrowed_place(place, declared, self.inner(declared))?;
            let address =
                self.builder
                    .build_select(present, inside, pointer.const_null(), "lent")?;
            return Ok(address.into_pointer_value());
        }
        Ok(self.object_place(id)?.0)
    }
}
