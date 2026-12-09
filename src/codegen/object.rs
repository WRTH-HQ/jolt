//! LLVM code for objects: an object is its fields side by side, and a
//! function is lent the object it is passed, as a pointer to where it is.

use inkwell::types::StructType;
use inkwell::values::{BasicValueEnum, IntValue, PointerValue};

use crate::names::Definition;
use crate::syntax::{Expr, ExprId, Name, Placed, Property, PropertyName};
use crate::types::{Object, Type};

use super::generator::{Built, Generator};

/// An object made for one use, to let go of after it.
pub(super) type Temporary<'ctx> = Option<(BasicValueEnum<'ctx>, Type)>;

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn object_type(&self, object: Object) -> StructType<'ctx> {
        let fields: Vec<_> = self
            .types
            .fields(object)
            .iter()
            .map(|field| self.llvm_type(field.ty))
            .collect();
        self.context.struct_type(&fields, false)
    }

    /// Where the field `name` sits in an object of type `ty`, and its type.
    fn field(&self, ty: Type, name: Name) -> (StructType<'ctx>, u32, Type) {
        let Type::Object(object) = ty else {
            unreachable!("the checker accepts a field only of an object");
        };
        let fields = self.types.fields(object);
        let index = fields.iter().position(|field| field.name == name.symbol);
        let index = index.expect("the checker accepts only a field the type has");
        (self.object_type(object), index as u32, fields[index].ty)
    }

    /// Writes `{ name: value, ... }`. The values are worked out in the
    /// order they are written.
    // objects #objects
    pub(super) fn object_literal(
        &mut self,
        id: ExprId,
        properties: &[Placed<Property>],
    ) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.of(id);
        let Type::Object(object) = ty else {
            unreachable!("the checker gives an object literal an object type");
        };
        let mut made = self.object_type(object).get_undef();
        for property in properties {
            let (name, value) = match &property.node {
                Property::Field {
                    name: PropertyName::Name(name),
                    value,
                }
                | Property::Shorthand { name, value } => (name, value),
                _ => unreachable!("the checker accepts only fields with a plain name"),
            };
            let (_, index, _) = self.field(ty, *name);
            let value = self.value(*value)?;
            let with_field = self
                .builder
                .build_insert_value(made, value, index, "made")?;
            made = with_field.into_struct_value();
        }
        Ok(made.into())
    }

    /// Where the object an expression gives is kept. An object that has no
    /// place yet is put in one, and is returned for the caller to let go
    /// of when it is done.
    pub(super) fn object_place(
        &mut self,
        id: ExprId,
    ) -> Built<(PointerValue<'ctx>, Temporary<'ctx>)> {
        match self.tree.expr(id) {
            Expr::Name(_) => Ok((self.variable_place(id).0, None)),
            Expr::Member { object, name, .. } => {
                let (place, temporary) = self.object_place(*object)?;
                let (object_type, index, _) = self.field(self.types.of(*object), *name);
                let field = self
                    .builder
                    .build_struct_gep(object_type, place, index, "field")?;
                Ok((field, temporary))
            }
            // The object is the one the target now holds, not a copy of it.
            Expr::Assign { op, target, value } => {
                self.assign(*op, *target, *value, self.tree.expr_span(id))?;
                Ok((self.place(*target)?.0, None))
            }
            _ => {
                let ty = self.types.of(id);
                let value = self.value(id)?;
                let place = self.room(ty)?;
                self.builder.build_store(place, value)?;
                Ok((place, Some((value, ty))))
            }
        }
    }

    pub(super) fn release_temporary(&mut self, temporary: Temporary<'ctx>) -> Built<()> {
        match temporary {
            Some((value, ty)) => self.release(value, ty),
            None => Ok(()),
        }
    }

    /// Where the variable named by `id` is kept, and its type.
    pub(super) fn variable_place(&self, id: ExprId) -> (PointerValue<'ctx>, Type) {
        let Some(Definition::Variable(variable)) = self.names.definition(id) else {
            unreachable!("the checker accepts only a variable here");
        };
        (self.variables[&variable], self.types.variable(variable))
    }

    /// Where the target of an assignment is kept, and its type: a
    /// variable, or a field of an object that has a place.
    pub(super) fn place(&mut self, id: ExprId) -> Built<(PointerValue<'ctx>, Type)> {
        let Expr::Member { object, name, .. } = self.tree.expr(id) else {
            return Ok(self.variable_place(id));
        };
        let (place, _) = self.object_place(*object)?;
        let (object_type, index, ty) = self.field(self.types.of(*object), *name);
        let field = self
            .builder
            .build_struct_gep(object_type, place, index, "field")?;
        Ok((field, ty))
    }

    /// Writes `object.name`: the value of the field, held by the caller.
    // objects #objects
    pub(super) fn member(&mut self, object: ExprId, name: Name) -> Built<BasicValueEnum<'ctx>> {
        let (place, temporary) = self.object_place(object)?;
        let (object_type, index, ty) = self.field(self.types.of(object), name);
        let field = self
            .builder
            .build_struct_gep(object_type, place, index, "field")?;
        let value = self
            .builder
            .build_load(self.llvm_type(ty), field, "value")?;
        self.retain(value, ty)?;
        self.release_temporary(temporary)?;
        Ok(value)
    }

    /// Whether two objects of one type hold equal fields.
    // objects #equality
    pub(super) fn objects_equal(
        &mut self,
        object: Object,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let (left, right) = (left.into_struct_value(), right.into_struct_value());
        let mut all = self.context.bool_type().const_all_ones();
        let fields = self.types.fields(object).to_vec();
        for (index, field) in fields.into_iter().enumerate() {
            let index = index as u32;
            let left = self.builder.build_extract_value(left, index, "left")?;
            let right = self.builder.build_extract_value(right, index, "right")?;
            let same = self.equal(field.ty, left, right, true)?;
            all = self.builder.build_and(all, same, "all")?;
        }
        Ok(all)
    }
}
