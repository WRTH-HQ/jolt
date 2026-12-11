//! Shared objects: making one, reaching it with `read` and `update`
//! while its lock is held, and the weak handles that do not keep it.
//!
//! A handle is the address of a block that the runtime counts. The
//! object is kept inside the block, and the function that `read` or
//! `update` is passed is lent it there, as any function is lent an
//! object.
// concurrency #two-ways-for-tasks-to-exchange-data

use inkwell::module::Linkage;
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, PointerValue};
use inkwell::{AddressSpace, IntPredicate};

use crate::syntax::{Argument, Expr, ExprId, Name};
use crate::types::Type;

use super::bug::Bug;
use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    /// Writes `new Shared(args)`, the expression `id`: a handle to a
    /// new block that holds the object.
    pub(super) fn shared_made(
        &mut self,
        id: ExprId,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let Type::Shared(shared) = self.types.of(id) else {
            unreachable!("the checker gives a new shared object its type");
        };
        let held = self.types.shared(shared);
        // The object moves into the block.
        let object = self.value(args[0].value)?;
        let size = self.target.get_abi_size(&self.llvm_type(held));
        let size = self.size_type.const_int(size, false);
        let let_go = self.shared_let_go(held)?;
        let block = self.builder.build_call(
            self.runtime.shared_new,
            &[size.into(), let_go.into()],
            "shared",
        )?;
        let block = block.try_as_basic_value().expect_basic("a block is made");
        let inside = self.shared_inside(block)?;
        self.builder.build_store(inside, object)?;
        Ok(block)
    }

    /// Where the object of the shared block `block` is kept.
    fn shared_inside(&mut self, block: BasicValueEnum<'ctx>) -> Built<PointerValue<'ctx>> {
        let inside =
            self.builder
                .build_call(self.runtime.shared_inside, &[block.into()], "inside")?;
        let inside = inside
            .try_as_basic_value()
            .expect_basic("a block has its object");
        Ok(inside.into_pointer_value())
    }

    /// The address of the code that lets go of what a shared object of
    /// the type `held` holds, which the runtime calls with the last
    /// handle. Null when it holds nothing.
    fn shared_let_go(&mut self, held: Type) -> Built<PointerValue<'ctx>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        if !self.is_held(held) {
            return Ok(pointer.const_null());
        }
        if let Some(code) = self.shared_dropped.get(&held) {
            return Ok(code.as_global_value().as_pointer_value());
        }
        let outside = self.builder.get_insert_block();
        let ty = self.context.void_type().fn_type(&[pointer.into()], false);
        let code = self
            .module
            .add_function("jolt.shared.let_go", ty, Some(Linkage::Internal));
        self.shared_dropped.insert(held, code);
        let entry = self.context.append_basic_block(code, "entry");
        self.builder.position_at_end(entry);
        let inside = code.get_first_param().expect("declared with it");
        let object =
            self.builder
                .build_load(self.llvm_type(held), inside.into_pointer_value(), "object")?;
        self.end(object, held)?;
        self.builder.build_return(None)?;
        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        Ok(code.as_global_value().as_pointer_value())
    }

    /// Writes the call `id` of `object.name(args)`, where `object` is a
    /// handle to a shared object or a weak one: `read`, `update`, `weak`
    /// or `deref`.
    pub(super) fn shared_method(
        &mut self,
        id: ExprId,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let ty = self.types.of(object);
        let handle = self.value(object)?;
        let text = self.tree.text(name.symbol);
        let given = match text {
            "read" | "update" => self.shared_reached(id, handle, text == "update", args)?,
            "weak" => {
                let weak =
                    self.builder
                        .build_call(self.runtime.shared_weak, &[handle.into()], "weak")?;
                weak.try_as_basic_value().basic()
            }
            "deref" => {
                let kept =
                    self.builder
                        .build_call(self.runtime.weak_deref, &[handle.into()], "kept")?;
                let kept = kept.try_as_basic_value().expect_basic("a handle or none");
                let or_null = self.types.of(id);
                let is_kept = self
                    .builder
                    .build_is_not_null(kept.into_pointer_value(), "is_kept")?;
                let some = self.some(kept, or_null)?;
                let found =
                    self.builder
                        .build_select(is_kept, some, self.null(or_null), "found")?;
                Some(found)
            }
            _ => unreachable!("the checker accepts only the methods a handle has"),
        };
        self.release(handle, ty)?;
        Ok(given)
    }

    /// Writes `read` or `update` of the shared block at `handle`, the
    /// call `id`: the function written in the call is run with the
    /// object, while the lock of the block is held, and what it returns
    /// is the value.
    fn shared_reached(
        &mut self,
        id: ExprId,
        handle: BasicValueEnum<'ctx>,
        changes: bool,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let byte = self.context.i8_type();
        let changes_flag = byte.const_int(u64::from(changes), false);
        let locked = self.builder.build_call(
            self.runtime.shared_lock,
            &[handle.into(), changes_flag.into()],
            "locked",
        )?;
        let locked = locked
            .try_as_basic_value()
            .expect_basic("the runtime answers with a byte")
            .into_int_value();
        let is_locked = self.builder.build_int_compare(
            IntPredicate::NE,
            locked,
            byte.const_zero(),
            "is_locked",
        )?;
        let what = match changes {
            true => "the shared object is being read or changed, and `update` changes it",
            false => "the shared object is being changed, and `read` reads it",
        };
        self.guard(is_locked, Bug::SharedInUse, self.tree.expr_span(id), what)?;
        let inside = self.shared_inside(handle)?;
        let Expr::Function(function) = self.tree.expr(args[0].value) else {
            unreachable!("the checker accepts only a function written in the call");
        };
        let mut values: Vec<BasicMetadataValueEnum> = vec![inside.into()];
        for &variable in self.names.captures(*function) {
            values.push(self.variables[&variable].into());
        }
        let call = self
            .builder
            .build_call(self.functions[function], &values, "")?;
        self.builder.build_call(
            self.runtime.shared_unlock,
            &[handle.into(), changes_flag.into()],
            "",
        )?;
        Ok(call.try_as_basic_value().basic())
    }
}
