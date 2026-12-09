//! LLVM code for strings: the ones a program is written with, the ones it
//! puts together, and the count of the places that hold each.

use inkwell::IntPredicate;
use inkwell::module::Linkage;
use inkwell::values::{
    BasicMetadataValueEnum, BasicValueEnum, FunctionValue, IntValue, PointerValue,
};

use crate::literal;
use crate::syntax::{BinaryOp, Expr, ExprId};
use crate::types::Type;

use super::generator::{Built, Generator, Writers};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn string_literal(&mut self, literal: &str) -> Built<BasicValueEnum<'ctx>> {
        let text = literal::string(literal).expect("the checker reports a wrong escape");
        self.string_constant(&text)
    }

    /// A string that is part of the program.
    pub(super) fn string_constant(&mut self, text: &str) -> Built<BasicValueEnum<'ctx>> {
        let length = self.size_type.const_int(text.len() as u64, false);
        // The runtime looks for a count and a size in front of the bytes of
        // every string. A count of zero marks one that is never freed.
        let count = self.size_type.const_zero();
        let bytes = self.context.const_string(text.as_bytes(), false);
        let counted = self
            .context
            .const_struct(&[count.into(), length.into(), bytes.into()], false);
        let global = self.module.add_global(counted.get_type(), None, "string");
        global.set_initializer(&counted);
        global.set_constant(true);
        global.set_linkage(Linkage::Private);
        global.set_unnamed_addr(true);
        let start = self.builder.build_struct_gep(
            counted.get_type(),
            global.as_pointer_value(),
            2,
            "start",
        )?;
        let fields = [start.into(), length.into()];
        Ok(self.string_type.const_named_struct(&fields).into())
    }

    /// The value of a string literal whose type is a fixed set of strings.
    // types #union-types
    pub(super) fn string_in_set(&self, literal: &str) -> IntValue<'ctx> {
        let text = literal::string(literal).expect("the checker reports a wrong escape");
        let number = self.types.string_number(&text);
        let number = number.expect("the checker found the string in the set");
        self.context.i32_type().const_int(u64::from(number), false)
    }

    /// Writes the function that gives the text of a value whose type is a
    /// fixed set of strings, when the program has such a type.
    // types #union-types
    pub(super) fn define_string_of_set(&mut self) -> Built<()> {
        let strings = self.types.set_strings();
        if strings.is_empty() {
            return Ok(());
        }
        let number = self.context.i32_type();
        let ty = self.string_type.fn_type(&[number.into()], false);
        // No function of the program can have this name.
        let name = "jolt:string_of_set";
        let function = self.module.add_function(name, ty, Some(Linkage::Internal));
        let entry = self.context.append_basic_block(function, "entry");
        let mut cases = Vec::new();
        for (index, text) in strings.iter().enumerate() {
            let block = self.context.append_basic_block(function, "string");
            self.builder.position_at_end(block);
            let string = self.string_constant(text)?;
            self.builder.build_return(Some(&string))?;
            cases.push((number.const_int(index as u64, false), block));
        }
        let unknown = self.context.append_basic_block(function, "unknown");
        self.builder.position_at_end(unknown);
        self.builder.build_unreachable()?;

        self.builder.position_at_end(entry);
        let value = function.get_nth_param(0).expect("declared with it");
        self.builder
            .build_switch(value.into_int_value(), unknown, &cases)?;
        self.string_of_set = Some(function);
        Ok(())
    }

    /// The text of `value`, whose type is a fixed set of strings.
    pub(super) fn string_of_set(&self, value: BasicValueEnum<'ctx>) -> Built<BasicValueEnum<'ctx>> {
        let function = self.string_of_set;
        let function = function.expect("written for a program with such a type");
        let call = self.builder.build_call(function, &[value.into()], "text")?;
        Ok(call
            .try_as_basic_value()
            .expect_basic("the function returns a string"))
    }

    /// The two parts of a string, as the runtime's functions take them.
    pub(super) fn string_parts(
        &mut self,
        string: BasicValueEnum<'ctx>,
    ) -> Built<[BasicMetadataValueEnum<'ctx>; 2]> {
        let string = string.into_struct_value();
        let start = self.builder.build_extract_value(string, 0, "start")?;
        let length = self.builder.build_extract_value(string, 1, "length")?;
        Ok([start.into(), length.into()])
    }

    /// Writes `<`, `>`, `<=` or `>=` between two strings.
    // types #strings
    pub(super) fn ordered(
        &mut self,
        op: BinaryOp,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let [left_start, left_length] = self.string_parts(left)?;
        let [right_start, right_length] = self.string_parts(right)?;
        let args = [left_start, left_length, right_start, right_length];
        let compare = self.runtime.string_compare;
        let call = self.builder.build_call(compare, &args, "order")?;
        let order = call
            .try_as_basic_value()
            .expect_basic("`jolt_string_compare` returns an integer");
        // The runtime answers below zero when the left string comes first,
        // and above zero when the right one does.
        let predicate = match op {
            BinaryOp::Less => IntPredicate::SLT,
            BinaryOp::Greater => IntPredicate::SGT,
            BinaryOp::LessEqual => IntPredicate::SLE,
            BinaryOp::GreaterEqual => IntPredicate::SGE,
            _ => unreachable!("the checker reports this operator on strings"),
        };
        let zero = self.context.i32_type().const_zero();
        self.builder
            .build_int_compare(predicate, order.into_int_value(), zero, "ordered")
    }

    /// Whether a value of the type is a string or has one inside it.
    pub(super) fn holds_string(&self, ty: Type) -> bool {
        match ty {
            Type::String => true,
            Type::Object(object) => {
                let mut fields = self.types.fields(object).iter();
                fields.any(|field| self.holds_string(field.ty))
            }
            Type::Optional(optional) => self.holds_string(self.types.inner(optional)),
            Type::Union(union) => {
                let mut members = self.types.members(union).iter();
                members.any(|&member| self.holds_string(member))
            }
            _ => false,
        }
    }

    /// Records one more place that holds `value`. Only a string is
    /// counted, on its own, inside an object or as an optional.
    pub(super) fn retain(&mut self, value: BasicValueEnum<'ctx>, ty: Type) -> Built<()> {
        self.count(self.runtime.string_retain, value, ty)
    }

    /// Records one place fewer that holds `value`, which frees it when
    /// that was the last. Only a string is counted, on its own, inside an
    /// object or as an optional.
    pub(super) fn release(&mut self, value: BasicValueEnum<'ctx>, ty: Type) -> Built<()> {
        self.count(self.runtime.string_release, value, ty)
    }

    fn count(
        &mut self,
        change: FunctionValue<'ctx>,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        if let Type::Object(object) = ty {
            let fields = self.types.fields(object).to_vec();
            for (index, field) in fields.into_iter().enumerate() {
                if !self.holds_string(field.ty) {
                    continue;
                }
                let object = value.into_struct_value();
                let inside = self
                    .builder
                    .build_extract_value(object, index as u32, "inside")?;
                self.count(change, inside, field.ty)?;
            }
            return Ok(());
        }
        if let Type::Optional(_) = ty {
            if !self.holds_string(ty) || value.into_struct_value().is_const() {
                return Ok(());
            }
            return self.when_present(value, ty, |generator, inside, inner| {
                generator.count(change, inside, inner)
            });
        }
        if let Type::Union(_) = ty {
            if !self.holds_string(ty) {
                return Ok(());
            }
            return self.count_in_union(value, ty, |generator, inside, member| {
                generator.count(change, inside, member)
            });
        }
        if ty != Type::String {
            return Ok(());
        }
        let string = value.into_struct_value();
        // A string that is part of the program has no count to change.
        if string.is_const() {
            return Ok(());
        }
        let start = self.builder.build_extract_value(string, 0, "start")?;
        self.builder.build_call(change, &[start.into()], "")?;
        Ok(())
    }

    /// Writes a `+` that joins, or a template string. The result is held
    /// by one place.
    // types #strings
    pub(super) fn joined(&mut self, id: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let text = self.new_text()?;
        self.add(text, id)?;
        self.finish(text)
    }

    /// Writes the new value of a string after `+= value`. `old` is the
    /// value from before, which is read here and not held on to.
    // types #strings
    pub(super) fn joined_onto(
        &mut self,
        old: BasicValueEnum<'ctx>,
        value: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let text = self.new_text()?;
        self.write(self.runtime.text_add, &[text.into()], old, Type::String)?;
        self.add(text, value)?;
        self.finish(text)
    }

    fn new_text(&mut self) -> Built<PointerValue<'ctx>> {
        let call = self
            .builder
            .build_call(self.runtime.text_new, &[], "text")?;
        let text = call.try_as_basic_value();
        Ok(text
            .expect_basic("`jolt_text_new` returns a text")
            .into_pointer_value())
    }

    /// Adds an expression to a text. The sides of a `+` that joins and the
    /// parts of a template string go in one by one, each as soon as it is
    /// worked out, so no string is made for a part of the whole.
    fn add(&mut self, text: PointerValue<'ctx>, id: ExprId) -> Built<()> {
        let tree = self.tree;
        match tree.expr(id) {
            Expr::Binary {
                op: BinaryOp::Add,
                left,
                right,
            } if self.types.of(id) == Type::String => {
                self.add(text, *left)?;
                self.add(text, *right)
            }
            Expr::Template { strings, values } => {
                for (index, piece) in strings.iter().enumerate() {
                    let piece = literal::template_piece(tree.text(piece.symbol))
                        .expect("the checker reports a wrong escape");
                    if !piece.is_empty() {
                        let piece = self.string_constant(&piece)?;
                        self.write(self.runtime.text_add, &[text.into()], piece, Type::String)?;
                    }
                    if let Some(&value) = values.get(index) {
                        self.add(text, value)?;
                    }
                }
                Ok(())
            }
            _ => {
                let ty = self.types.used_as(id);
                let value = self.value(id)?;
                self.write(self.runtime.text_add, &[text.into()], value, ty)?;
                self.release(value, ty)
            }
        }
    }

    fn finish(&mut self, text: PointerValue<'ctx>) -> Built<BasicValueEnum<'ctx>> {
        let result = self.room(Type::String)?;
        let finish = self.runtime.text_finish;
        self.builder
            .build_call(finish, &[text.into(), result.into()], "")?;
        self.builder.build_load(self.string_type, result, "joined")
    }

    /// Hands the value inside an optional to the one of `writers` that
    /// takes it, or the text `null` when there is none.
    // types #optional
    fn write_optional(
        &mut self,
        writers: Writers<'ctx>,
        before: &[BasicMetadataValueEnum<'ctx>],
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        let function = self.function();
        let absent = self.context.append_basic_block(function, "absent");
        let after = self.context.append_basic_block(function, "after");
        let present = self.is_present(value, ty)?;
        let there = self.context.append_basic_block(function, "there");
        self.builder
            .build_conditional_branch(present, there, absent)?;

        self.builder.position_at_end(there);
        let inside = self.unwrapped(value, ty)?;
        let Type::Optional(optional) = ty else {
            unreachable!("called with an optional type");
        };
        self.write(writers, before, inside, self.types.inner(optional))?;
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(absent);
        self.write(writers, before, value, Type::Null)?;
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        Ok(())
    }

    /// Hands `value` to the one of `writers` that takes a value of its
    /// type, after the arguments in `before`.
    pub(super) fn write(
        &mut self,
        writers: Writers<'ctx>,
        before: &[BasicMetadataValueEnum<'ctx>],
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        let (writer, value) = match ty {
            Type::Number => (writers.number, vec![value.into()]),
            Type::F32 => (writers.f32, vec![value.into()]),
            Type::Integer(integer) => {
                let widest = self.context.i64_type();
                let value = value.into_int_value();
                if integer.is_signed() {
                    let value = self.builder.build_int_s_extend(value, widest, "wide")?;
                    (writers.integer, vec![value.into()])
                } else {
                    let value = self.builder.build_int_z_extend(value, widest, "wide")?;
                    (writers.unsigned, vec![value.into()])
                }
            }
            Type::Boolean => {
                let byte = self.context.i8_type();
                let value: IntValue =
                    self.builder
                        .build_int_z_extend(value.into_int_value(), byte, "byte")?;
                (writers.boolean, vec![value.into()])
            }
            Type::String => (writers.string, self.string_parts(value)?.to_vec()),
            Type::StringSet(_) => {
                let text = self.string_of_set(value)?;
                return self.write(writers, before, text, Type::String);
            }
            Type::Null => {
                let null = self.string_constant("null")?;
                return self.write(writers, before, null, Type::String);
            }
            Type::Optional(_) => return self.write_optional(writers, before, value, ty),
            Type::Union(_) => {
                return self.write_union(value, ty, |generator, inside, member| {
                    generator.write(writers, before, inside, member)
                });
            }
            Type::Object(_) | Type::Void | Type::Error | Type::Undecided(_) => {
                unreachable!("the checker accepts only a value that has a text here")
            }
        };
        let args = [before, &value].concat();
        self.builder.build_call(writer, &args, "")?;
        Ok(())
    }
}
