//! LLVM code for inline lock-free `Atomic<T>` values from `"std/mem"`.
// low-level #atomics

use inkwell::types::IntType;
use inkwell::values::{BasicValue, BasicValueEnum, IntValue};
use inkwell::{AtomicOrdering, AtomicRMWBinOp, IntPredicate};

use jolt_sema::types::{Atomic, Type};
use jolt_syntax::syntax::{Argument, ExprId, Name};

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn atomic_storage_type(&self, atomic: Atomic) -> IntType<'ctx> {
        match self.types.atomic_inner(atomic) {
            Type::Integer(integer) => self.integer_type(integer),
            Type::Boolean => self.context.i8_type(),
            _ => unreachable!("the checker allows only integer and boolean Atomic<T>"),
        }
    }

    fn atomic_encode(&mut self, value: BasicValueEnum<'ctx>, inner: Type) -> Built<IntValue<'ctx>> {
        let int = value.into_int_value();
        match inner {
            Type::Integer(_) => Ok(int),
            Type::Boolean => {
                self.builder
                    .build_int_z_extend(int, self.context.i8_type(), "atomic_bool")
            }
            _ => unreachable!("the checker allows only integer and boolean Atomic<T>"),
        }
    }

    fn atomic_decode(&mut self, raw: IntValue<'ctx>, inner: Type) -> Built<BasicValueEnum<'ctx>> {
        match inner {
            Type::Integer(_) => Ok(raw.into()),
            Type::Boolean => {
                let zero = self.context.i8_type().const_zero();
                let flag =
                    self.builder
                        .build_int_compare(IntPredicate::NE, raw, zero, "atomic_flag")?;
                Ok(flag.into())
            }
            _ => unreachable!("the checker allows only integer and boolean Atomic<T>"),
        }
    }

    pub(super) fn atomic_made(
        &mut self,
        id: ExprId,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let Type::Atomic(atomic) = self.types.of(id) else {
            unreachable!("the checker types `new Atomic` as Atomic<T>");
        };
        let inner = self.types.atomic_inner(atomic);
        let initial = self.value(args[0].value)?;
        Ok(self.atomic_encode(initial, inner)?.into())
    }

    pub(super) fn atomic_method(
        &mut self,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let Type::Atomic(atomic) = self.types.of(object) else {
            unreachable!("the checker allows atomic methods only on Atomic<T>");
        };
        let inner = self.types.atomic_inner(atomic);
        let storage = self.atomic_storage_type(atomic);
        let align = self.types.align_of(inner) as u32;
        let (ptr, temporary) = self.object_place(object)?;
        let order = AtomicOrdering::SequentiallyConsistent;
        let result = match self.tree.text(name.symbol) {
            "load" => {
                let loaded = self.builder.build_load(storage, ptr, "atomic_load")?;
                if let Some(inst) = loaded.as_instruction_value() {
                    let _ = inst.set_alignment(align);
                    let _ = inst.set_atomic_ordering(order);
                }
                Some(self.atomic_decode(loaded.into_int_value(), inner)?)
            }
            "store" => {
                let val = self.value(args[0].value)?;
                let encoded = self.atomic_encode(val, inner)?;
                let store = self.builder.build_store(ptr, encoded)?;
                let _ = store.set_alignment(align);
                let _ = store.set_atomic_ordering(order);
                None
            }
            "exchange" => {
                let val = self.value(args[0].value)?;
                let encoded = self.atomic_encode(val, inner)?;
                let prev =
                    self.builder
                        .build_atomicrmw(AtomicRMWBinOp::Xchg, ptr, encoded, order)?;
                Some(self.atomic_decode(prev, inner)?)
            }
            "compareExchange" => {
                let expected = self.value(args[0].value)?;
                let replacement = self.value(args[1].value)?;
                let expected = self.atomic_encode(expected, inner)?;
                let replacement = self.atomic_encode(replacement, inner)?;
                let pair = self
                    .builder
                    .build_cmpxchg(ptr, expected, replacement, order, order)?;
                let swapped = self.builder.build_extract_value(pair, 1, "swapped")?;
                Some(swapped)
            }
            op @ ("add" | "sub" | "and" | "or" | "xor") => {
                let val = self.value(args[0].value)?;
                let encoded = self.atomic_encode(val, inner)?;
                let rmw_op = match op {
                    "add" => AtomicRMWBinOp::Add,
                    "sub" => AtomicRMWBinOp::Sub,
                    "and" => AtomicRMWBinOp::And,
                    "or" => AtomicRMWBinOp::Or,
                    "xor" => AtomicRMWBinOp::Xor,
                    _ => unreachable!("checked by arm pattern"),
                };
                let prev = self.builder.build_atomicrmw(rmw_op, ptr, encoded, order)?;
                Some(self.atomic_decode(prev, inner)?)
            }
            _ => unreachable!("the checker allows only known Atomic methods"),
        };
        self.release_temporary(temporary)?;
        Ok(result)
    }
}
