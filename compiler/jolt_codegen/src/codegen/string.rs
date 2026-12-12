//! LLVM code for strings: the ones a program is written with, the ones it
//! puts together, and the count of the places that hold each.

use inkwell::module::Linkage;
use inkwell::values::{
    BasicMetadataValueEnum, BasicValueEnum, FloatValue, FunctionValue, IntValue, PointerValue,
};
use inkwell::{AddressSpace, FloatPredicate, IntPredicate};

use jolt_sema::names::Definition;
use jolt_sema::types::Type;
use jolt_syntax::literal;
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{Argument, BinaryOp, Expr, ExprId, Name, PatternId, StmtId};

use super::bug::Bug;
use super::generator::{Breakable, Built, Generator, StringMethods, Writers};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn string_literal(&mut self, literal: &str) -> Built<BasicValueEnum<'ctx>> {
        let text = literal::string(literal).expect("the checker reports a wrong escape");
        self.string_constant(&text)
    }

    pub(super) fn string_constant(&mut self, text: &str) -> Built<BasicValueEnum<'ctx>> {
        Ok(self.string_constant_value(text))
    }

    pub(super) fn string_constant_value(&self, text: &str) -> BasicValueEnum<'ctx> {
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
        let zero = self.context.i32_type().const_zero();
        let two = self.context.i32_type().const_int(2, false);
        // SAFETY: field 2 is the byte array inside the 3-field `counted` struct global.
        let start = unsafe {
            global
                .as_pointer_value()
                .const_in_bounds_gep(counted.get_type(), &[zero, two])
        };
        // The string is all of its buffer.
        let fields = [start.into(), length.into(), start.into()];
        self.string_type.const_named_struct(&fields).into()
    }

    // types #union-types
    pub(super) fn string_in_set(&self, literal: &str) -> IntValue<'ctx> {
        let text = literal::string(literal).expect("the checker reports a wrong escape");
        let number = self.types.string_number(&text);
        let number = number.expect("the checker found the string in the set");
        self.context.i32_type().const_int(u64::from(number), false)
    }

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

    pub(super) fn string_of_set(&self, value: BasicValueEnum<'ctx>) -> Built<BasicValueEnum<'ctx>> {
        let function = self.string_of_set;
        let function = function.expect("written for a program with such a type");
        let call = self.builder.build_call(function, &[value.into()], "text")?;
        Ok(call
            .try_as_basic_value()
            .expect_basic("the function returns a string"))
    }

    pub(super) fn string_length(&mut self, string: BasicValueEnum<'ctx>) -> Built<IntValue<'ctx>> {
        let struct_val = string.into_struct_value();
        let heap_len = self
            .builder
            .build_extract_value(struct_val, 1, "length")?
            .into_int_value();
        if struct_val.is_const() {
            return Ok(heap_len);
        }
        let buf = self
            .builder
            .build_extract_value(struct_val, 2, "buffer")?
            .into_pointer_value();
        let buf_int = self
            .builder
            .build_ptr_to_int(buf, self.size_type, "buf_int")?;
        let is_sso = self.builder.build_int_compare(
            IntPredicate::SLT,
            buf_int,
            self.size_type.const_zero(),
            "is_sso",
        )?;
        let shift = self
            .size_type
            .const_int(u64::from(self.size_type.get_bit_width() - 8), false);
        let tag = self
            .builder
            .build_right_shift(buf_int, shift, false, "tag")?;
        let sso_len =
            self.builder
                .build_and(tag, self.size_type.const_int(0x7f, false), "sso_len")?;
        let chosen = self
            .builder
            .build_select(is_sso, sso_len, heap_len, "str_len")?;
        Ok(chosen.into_int_value())
    }

    pub(super) fn string_parts(
        &mut self,
        string: BasicValueEnum<'ctx>,
    ) -> Built<[BasicMetadataValueEnum<'ctx>; 2]> {
        let struct_val = string.into_struct_value();
        let heap_start = self
            .builder
            .build_extract_value(struct_val, 0, "start")?
            .into_pointer_value();
        let heap_len = self
            .builder
            .build_extract_value(struct_val, 1, "length")?
            .into_int_value();
        if struct_val.is_const() {
            return Ok([heap_start.into(), heap_len.into()]);
        }
        let buf = self
            .builder
            .build_extract_value(struct_val, 2, "buffer")?
            .into_pointer_value();
        let buf_int = self
            .builder
            .build_ptr_to_int(buf, self.size_type, "buf_int")?;
        let is_sso = self.builder.build_int_compare(
            IntPredicate::SLT,
            buf_int,
            self.size_type.const_zero(),
            "is_sso",
        )?;
        let shift = self
            .size_type
            .const_int(u64::from(self.size_type.get_bit_width() - 8), false);
        let tag = self
            .builder
            .build_right_shift(buf_int, shift, false, "tag")?;
        let sso_len =
            self.builder
                .build_and(tag, self.size_type.const_int(0x7f, false), "sso_len")?;
        let slot = self.room(Type::String)?;
        let store = self.builder.build_store(slot, struct_val)?;
        self.tag_data(store);
        let start = self
            .builder
            .build_select(is_sso, slot, heap_start, "str_start")?;
        let length = self
            .builder
            .build_select(is_sso, sso_len, heap_len, "str_len")?;
        Ok([start.into(), length.into()])
    }

    pub(super) fn string_buffer(
        &mut self,
        string: BasicValueEnum<'ctx>,
    ) -> Built<BasicMetadataValueEnum<'ctx>> {
        let string = string.into_struct_value();
        let buffer = self.builder.build_extract_value(string, 2, "buffer")?;
        Ok(buffer.into())
    }

    pub(super) fn string_owned(
        &mut self,
        string: BasicValueEnum<'ctx>,
    ) -> Built<BasicValueEnum<'ctx>> {
        let [start, length] = self.string_parts(string)?;
        let buffer = self.string_buffer(string)?;
        let own = self.runtime.string_methods.own;
        let owned = self.string_given(own, &[start, length, buffer])?;
        self.release(string, Type::String)?;
        Ok(owned)
    }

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

    pub(super) fn joined(&mut self, id: ExprId) -> Built<BasicValueEnum<'ctx>> {
        let text = self.new_text()?;
        let so_far = self.held_so_far();
        self.hold_text(text);
        self.add(text, id)?;
        self.used(so_far);
        self.finish(text)
    }

    pub(super) fn joined_onto(
        &mut self,
        old: BasicValueEnum<'ctx>,
        value: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let text = self.new_text()?;
        self.write(self.runtime.text_add, &[text.into()], old, Type::String)?;
        let so_far = self.held_so_far();
        self.hold_text(text);
        self.add(text, value)?;
        self.used(so_far);
        self.finish(text)
    }

    /// Loads a local string without retaining when it cannot be mutated before use.
    /// Returns `(value, owned)`; the caller releases `value` only when `owned` is true.
    pub(super) fn borrowed_string(
        &mut self,
        id: ExprId,
        require_const: bool,
    ) -> Built<(BasicValueEnum<'ctx>, bool)> {
        if matches!(self.tree.expr(id), Expr::Name(_))
            && self.types.of(id) == Type::String
            && self.types.used_as(id) == Type::String
            && let Some(Definition::Variable(var)) = self.names.definition(id)
            && let Some(&place) = self.variables.get(&var)
            && self.types.variable(var) == Type::String
            && (!require_const || self.names.variable(var).is_const)
        {
            let value = self
                .builder
                .build_load(self.string_type, place, "borrowed")?;
            return Ok((value, false));
        }
        Ok((self.value(id)?, true))
    }

    pub(super) fn string_equal_inline(
        &mut self,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let [left_start, left_len] = self.string_parts(left)?;
        let [right_start, right_len] = self.string_parts(right)?;
        let left_start = left_start.into_pointer_value();
        let left_len = left_len.into_int_value();
        let right_start = right_start.into_pointer_value();
        let right_len = right_len.into_int_value();
        let bool_ty = self.context.bool_type();
        let function = self.function();
        let entry = self.builder.get_insert_block().expect("inside a function");
        let same_len =
            self.builder
                .build_int_compare(IntPredicate::EQ, left_len, right_len, "same_len")?;
        let check_quick = self.context.append_basic_block(function, "str.eq.quick");
        let cmp_bytes = self.context.append_basic_block(function, "str.eq.bytes");
        let done = self.context.append_basic_block(function, "str.eq.done");
        self.builder
            .build_conditional_branch(same_len, check_quick, done)?;

        self.builder.position_at_end(check_quick);
        let is_empty = self.builder.build_int_compare(
            IntPredicate::EQ,
            left_len,
            self.size_type.const_zero(),
            "empty",
        )?;
        let same_ptr = self.builder.build_int_compare(
            IntPredicate::EQ,
            left_start,
            right_start,
            "same_ptr",
        )?;
        let quick_eq = self.builder.build_or(is_empty, same_ptr, "quick_eq")?;
        self.builder
            .build_conditional_branch(quick_eq, done, cmp_bytes)?;

        self.builder.position_at_end(cmp_bytes);
        let call = self.builder.build_call(
            self.memcmp,
            &[left_start.into(), right_start.into(), left_len.into()],
            "cmp",
        )?;
        let cmp = call
            .try_as_basic_value()
            .expect_basic("memcmp returns i32")
            .into_int_value();
        let bytes_eq = self.builder.build_int_compare(
            IntPredicate::EQ,
            cmp,
            self.context.i32_type().const_zero(),
            "bytes_eq",
        )?;
        self.builder.build_unconditional_branch(done)?;

        self.builder.position_at_end(done);
        let phi = self.builder.build_phi(bool_ty, "str_eq")?;
        let no = bool_ty.const_zero();
        let yes = bool_ty.const_all_ones();
        phi.add_incoming(&[(&no, entry), (&yes, check_quick), (&bytes_eq, cmp_bytes)]);
        Ok(phi.as_basic_value().into_int_value())
    }

    pub(super) fn string_member(
        &mut self,
        object: ExprId,
        name: Name,
    ) -> Built<BasicValueEnum<'ctx>> {
        let (string, owned) = self.borrowed_string(object, false)?;
        let result = self.string_member_of(string, name)?;
        if owned {
            self.release(string, Type::String)?;
        }
        Ok(result)
    }

    pub(super) fn string_member_of(
        &mut self,
        string: BasicValueEnum<'ctx>,
        name: Name,
    ) -> Built<BasicValueEnum<'ctx>> {
        let length = self.string_length(string)?;
        match self.tree.text(name.symbol) {
            "start" => Ok(self.size_type.const_zero().into()),
            "end" => Ok(length.into()),
            _ => {
                let number = self.context.f64_type();
                let length = self
                    .builder
                    .build_unsigned_int_to_float(length, number, "length")?;
                Ok(length.into())
            }
        }
    }

    /// Stops the program when `at` is no position in the string with
    /// these `parts`. `method` is the method that takes it, in the call
    /// at `span`.
    fn checked_position(
        &mut self,
        parts: [BasicMetadataValueEnum<'ctx>; 2],
        at: BasicValueEnum<'ctx>,
        method: &str,
        span: Span,
    ) -> Built<()> {
        let is_position = self.runtime.string_methods.is_position;
        let args = [parts[0], parts[1], at.into()];
        let call = self.builder.build_call(is_position, &args, "is_position")?;
        let answer = call
            .try_as_basic_value()
            .expect_basic("`jolt_string_is_position` returns a byte");
        let zero = self.context.i8_type().const_zero();
        let fine = self.builder.build_int_compare(
            IntPredicate::NE,
            answer.into_int_value(),
            zero,
            "fine",
        )?;
        let what = format!("`{method}` was given a position that is not one of this string");
        self.guard(fine, Bug::InvalidPosition, span, &what)
    }

    fn position_given(
        &mut self,
        function: FunctionValue<'ctx>,
        args: &[BasicMetadataValueEnum<'ctx>],
    ) -> Built<IntValue<'ctx>> {
        let call = self.builder.build_call(function, args, "position")?;
        let position = call
            .try_as_basic_value()
            .expect_basic("the runtime gives a position");
        Ok(position.into_int_value())
    }

    pub(super) fn string_method(
        &mut self,
        id: ExprId,
        object: ExprId,
        name: Name,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let (string, owned) = self.borrowed_string(object, !args.is_empty())?;
        self.string_method_with_ownership(id, string, owned, name, args)
    }

    pub(super) fn string_method_on(
        &mut self,
        id: ExprId,
        string: BasicValueEnum<'ctx>,
        name: Name,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        self.string_method_with_ownership(id, string, true, name, args)
    }

    fn string_method_with_ownership(
        &mut self,
        id: ExprId,
        string: BasicValueEnum<'ctx>,
        owned_receiver: bool,
        name: Name,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        let span = self.tree.expr_span(id);
        let so_far = self.held_so_far();
        if owned_receiver {
            self.hold(string, Type::String);
        }
        let mut given = Vec::new();
        let mut owned_args = Vec::new();
        for argument in args {
            let arg_ty = self.types.used_as(argument.value);
            let (value, owned) = if arg_ty == Type::String {
                self.borrowed_string(argument.value, true)?
            } else {
                (self.value(argument.value)?, true)
            };
            if owned {
                self.hold(value, arg_ty);
            }
            given.push(value);
            owned_args.push(owned);
        }
        self.used(so_far);
        let [start, length] = self.string_parts(string)?;
        let buffer = self.string_buffer(string)?;
        let byte = self.context.i8_type();
        let flag = |value: u64| BasicMetadataValueEnum::from(byte.const_int(value, false));
        let StringMethods {
            includes,
            starts_with,
            ends_with,
            trim,
            cased,
            repeat,
            first,
            pad,
            replace,
            index_of,
            last_index_of,
            slice,
            char_at,
            step,
            ..
        } = self.runtime.string_methods;
        let method = self.tree.text(name.symbol);
        let result = match (method, given.as_slice()) {
            ("includes" | "startsWith" | "endsWith", &[searched]) => {
                let asked = match method {
                    "includes" => includes,
                    "startsWith" => starts_with,
                    _ => ends_with,
                };
                let [searched, searched_length] = self.string_parts(searched)?;
                let args = [start, length, searched, searched_length];
                let call = self.builder.build_call(asked, &args, "answer")?;
                let answer = call
                    .try_as_basic_value()
                    .expect_basic("the runtime answers with a byte");
                // The runtime answers 1 for yes and 0 for no.
                let answer = self.builder.build_int_compare(
                    IntPredicate::NE,
                    answer.into_int_value(),
                    byte.const_zero(),
                    "answer",
                )?;
                answer.into()
            }
            ("trim", []) => self.string_given(trim, &[start, length, buffer, flag(0)])?,
            ("trimStart", []) => self.string_given(trim, &[start, length, buffer, flag(1)])?,
            ("trimEnd", []) => self.string_given(trim, &[start, length, buffer, flag(2)])?,
            ("toLowerCase", []) => self.string_given(cased, &[start, length, flag(0)])?,
            ("toUpperCase", []) => self.string_given(cased, &[start, length, flag(1)])?,
            ("repeat", &[count]) => {
                self.count_given(count.into_float_value(), method, "count", span)?;
                self.string_given(repeat, &[start, length, buffer, count.into()])?
            }
            ("first" | "last", &[count]) => {
                self.count_given(count.into_float_value(), method, "count", span)?;
                let from_end = flag(u64::from(method == "last"));
                self.string_given(first, &[start, length, buffer, count.into(), from_end])?
            }
            ("padStart" | "padEnd", &[target, ..]) => {
                self.count_given(target.into_float_value(), method, "length", span)?;
                let fill = match given.get(1) {
                    Some(&fill) => fill,
                    None => self.string_constant(" ")?,
                };
                let [fill, fill_length] = self.string_parts(fill)?;
                let at_end = flag(u64::from(method == "padEnd"));
                let args = [
                    start,
                    length,
                    buffer,
                    target.into(),
                    fill,
                    fill_length,
                    at_end,
                ];
                self.string_given(pad, &args)?
            }
            ("replace" | "replaceAll", &[from, to]) => {
                let [from, from_length] = self.string_parts(from)?;
                let [to, to_length] = self.string_parts(to)?;
                let every = flag(u64::from(method == "replaceAll"));
                let args = [start, length, from, from_length, to, to_length, every];
                self.string_given(replace, &args)?
            }
            ("split", &[separator]) => {
                let ty = match self.types.of(id) {
                    Type::Optional(optional) => self.types.inner(optional),
                    ty => ty,
                };
                let pointer = self.context.ptr_type(AddressSpace::default());
                let made = self.room_of(pointer)?;
                self.builder.build_store(made, pointer.const_null())?;
                self.pieces_into(made, ty, string, separator)?;
                self.builder.build_load(pointer, made, "pieces")?
            }
            ("indexOf" | "lastIndexOf", &[searched, ..]) => {
                let [searched, searched_length] = self.string_parts(searched)?;
                let found = match (method, given.get(1)) {
                    ("lastIndexOf", _) => {
                        let args = [start, length, searched, searched_length];
                        self.position_given(last_index_of, &args)?
                    }
                    (_, from) => {
                        let from = match from {
                            Some(&from) => {
                                self.checked_position([start, length], from, method, span)?;
                                from
                            }
                            None => self.size_type.const_zero().into(),
                        };
                        let args = [start, length, searched, searched_length, from.into()];
                        self.position_given(index_of, &args)?
                    }
                };
                // The runtime gives the highest number there is when it
                // finds nothing.
                let optional = self.types.of(id);
                let none = self.size_type.const_all_ones();
                let is_found =
                    self.builder
                        .build_int_compare(IntPredicate::NE, found, none, "is_found")?;
                let some = self.some(found.into(), optional)?;
                self.builder
                    .build_select(is_found, some, self.null(optional), "found")?
            }
            ("slice", &[from, ..]) => {
                self.checked_position([start, length], from, method, span)?;
                let to = match given.get(1) {
                    Some(&to) => {
                        self.checked_position([start, length], to, method, span)?;
                        to.into()
                    }
                    None => length,
                };
                self.string_given(slice, &[start, length, buffer, from.into(), to])?
            }
            ("charAt", &[at]) => {
                self.checked_position([start, length], at, method, span)?;
                self.string_given(char_at, &[start, length, buffer, at.into()])?
            }
            ("next" | "prev", &[at]) => {
                self.checked_position([start, length], at, method, span)?;
                let back = flag(u64::from(method == "prev"));
                let args = [start, length, at.into(), back];
                self.position_given(step, &args)?.into()
            }
            _ => unreachable!("the checker accepts only the methods that are built"),
        };
        if owned_receiver {
            self.release(string, Type::String)?;
        }
        for ((argument, value), owned) in args.iter().zip(given).zip(owned_args) {
            if owned {
                self.release(value, self.types.used_as(argument.value))?;
            }
        }
        Ok(result)
    }

    pub(super) fn is_count(&mut self, number: FloatValue<'ctx>) -> Built<IntValue<'ctx>> {
        let zero = self.context.f64_type().const_zero();
        let infinity = self.context.f64_type().const_float(f64::INFINITY);
        let whole = self.math_instruction("llvm.trunc", &[number])?;
        // A `NaN` fails each of the three.
        let checks = [
            (FloatPredicate::OGE, zero, "not_below"),
            (FloatPredicate::OLT, infinity, "ends"),
            (FloatPredicate::OEQ, whole, "is_whole"),
        ];
        let mut fine = self.context.bool_type().const_all_ones();
        for (predicate, with, name) in checks {
            let holds = self
                .builder
                .build_float_compare(predicate, number, with, name)?;
            fine = self.builder.build_and(fine, holds, "is_count")?;
        }
        Ok(fine)
    }

    fn count_given(
        &mut self,
        number: FloatValue<'ctx>,
        method: &str,
        named: &str,
        span: Span,
    ) -> Built<()> {
        let fine = self.is_count(number)?;
        let what =
            format!("`{method}` was given a {named} that is not a whole number from zero up");
        self.guard(fine, Bug::InvalidCount, span, &what)
    }

    fn string_given(
        &mut self,
        function: FunctionValue<'ctx>,
        args: &[BasicMetadataValueEnum<'ctx>],
    ) -> Built<BasicValueEnum<'ctx>> {
        let result = self.room(Type::String)?;
        let args = [args, &[result.into()]].concat();
        self.builder.build_call(function, &args, "")?;
        self.builder.build_load(self.string_type, result, "given")
    }

    fn pieces(
        &mut self,
        string: BasicValueEnum<'ctx>,
        separator: BasicValueEnum<'ctx>,
    ) -> Built<Pieces<'ctx>> {
        let [start, length] = self.string_parts(string)?;
        let buffer = self.string_buffer(string)?;
        let [separator, separator_length] = self.string_parts(separator)?;
        let at = self.room_of(self.size_type)?;
        self.builder.build_store(at, self.size_type.const_zero())?;
        let piece = self.room(Type::String)?;
        Ok(Pieces {
            args: [
                start,
                length,
                buffer,
                separator,
                separator_length,
                at.into(),
                piece.into(),
            ],
            piece,
        })
    }

    fn next_piece(&mut self, pieces: &Pieces<'ctx>) -> Built<IntValue<'ctx>> {
        let split_next = self.runtime.string_methods.split_next;
        let call = self.builder.build_call(split_next, &pieces.args, "more")?;
        let more = call
            .try_as_basic_value()
            .expect_basic("`jolt_string_split_next` returns a byte");
        let zero = self.context.i8_type().const_zero();
        self.builder
            .build_int_compare(IntPredicate::NE, more.into_int_value(), zero, "more")
    }

    pub(super) fn pieces_into(
        &mut self,
        made: PointerValue<'ctx>,
        ty: Type,
        string: BasicValueEnum<'ctx>,
        separator: BasicValueEnum<'ctx>,
    ) -> Built<()> {
        let pieces = self.pieces(string, separator)?;
        let function = self.function();
        let test = self.context.append_basic_block(function, "test");
        let piece = self.context.append_basic_block(function, "piece");
        let end = self.context.append_basic_block(function, "end");
        self.builder.build_unconditional_branch(test)?;
        self.builder.position_at_end(test);
        let next = self.next_piece(&pieces)?;
        self.builder.build_conditional_branch(next, piece, end)?;
        self.builder.position_at_end(piece);
        let found = self
            .builder
            .build_load(self.string_type, pieces.piece, "piece")?;
        self.push(made, ty, found)?;
        self.builder.build_unconditional_branch(test)?;
        self.builder.position_at_end(end);
        Ok(())
    }

    pub(super) fn for_of_string(
        &mut self,
        pattern: PatternId,
        iterable: ExprId,
        body: StmtId,
    ) -> Built<()> {
        let variable = self.names.binding(pattern);
        let variable = variable.expect("the checker accepts only a named loop variable");
        // The loop holds the string it goes through, which the variable
        // it came from may stop holding in the body.
        self.enter();
        let string = self.value(iterable)?;
        let held = self.room(Type::String)?;
        self.builder.build_store(held, string)?;
        self.own(held, Type::String);
        let every_character = self.string_constant("")?;
        let pieces = self.pieces(string, every_character)?;
        let function = self.function();
        let test = self.context.append_basic_block(function, "test");
        let round = self.context.append_basic_block(function, "round");
        let end = self.context.append_basic_block(function, "end");
        self.builder.build_unconditional_branch(test)?;

        self.builder.position_at_end(test);
        let next = self.next_piece(&pieces)?;
        self.builder.build_conditional_branch(next, round, end)?;

        self.builder.position_at_end(round);
        self.breakables.push(Breakable {
            next: Some(test),
            end,
            depth: self.scopes.len(),
        });
        self.enter();
        self.variables.insert(variable, pieces.piece);
        self.own(pieces.piece, Type::String);
        self.stmt(body)?;
        self.leave()?;
        self.breakables.pop();
        if !self.ended() {
            self.builder.build_unconditional_branch(test)?;
        }

        self.builder.position_at_end(end);
        self.leave()
    }

    pub(super) fn new_text(&mut self) -> Built<PointerValue<'ctx>> {
        let call = self
            .builder
            .build_call(self.runtime.text_new, &[], "text")?;
        let text = call.try_as_basic_value();
        Ok(text
            .expect_basic("`jolt_text_new` returns a text")
            .into_pointer_value())
    }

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
                if ty == Type::String {
                    let (value, owned) = self.borrowed_string(id, false)?;
                    self.write(self.runtime.text_add, &[text.into()], value, ty)?;
                    if owned {
                        self.release(value, ty)?;
                    }
                    return Ok(());
                }
                let value = self.value(id)?;
                self.write(self.runtime.text_add, &[text.into()], value, ty)?;
                self.release(value, ty)
            }
        }
    }

    pub(super) fn finish(&mut self, text: PointerValue<'ctx>) -> Built<BasicValueEnum<'ctx>> {
        let result = self.room(Type::String)?;
        let finish = self.runtime.text_finish;
        self.builder
            .build_call(finish, &[text.into(), result.into()], "")?;
        self.builder.build_load(self.string_type, result, "joined")
    }

    // types #optional
    fn write_optional(
        &mut self,
        writers: Writers<'ctx>,
        before: &[BasicMetadataValueEnum<'ctx>],
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        self.by_presence(
            value,
            ty,
            |generator, inside, inner| generator.write(writers, before, inside, inner),
            |generator| generator.write(writers, before, value, Type::Null),
        )
    }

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
            // A position inside a printed object is the number of bytes
            // in front of it.
            Type::StringPos => {
                let widest = self.context.i64_type();
                let value = value.into_int_value();
                let value = self.builder.build_int_z_extend(value, widest, "wide")?;
                (writers.unsigned, vec![value.into()])
            }
            Type::Pointer(_) => {
                let widest = self.context.i64_type();
                let addr =
                    self.builder
                        .build_ptr_to_int(value.into_pointer_value(), widest, "addr")?;
                (writers.unsigned, vec![addr.into()])
            }
            Type::StringSet(_) => {
                let text = self.string_of_set(value)?;
                return self.write(writers, before, text, Type::String);
            }
            Type::Null => {
                let null = self.string_constant("null")?;
                return self.write(writers, before, null, Type::String);
            }
            // types #enums
            Type::Enum(of) => return self.write(writers, before, value, self.types.kept_as(of)),
            Type::Optional(_) => return self.write_optional(writers, before, value, ty),
            Type::Union(_) => {
                return self.write_union(value, ty, |generator, inside, member| {
                    generator.write(writers, before, inside, member)
                });
            }
            Type::Object(_)
            | Type::Array(_)
            | Type::FixedArray(_)
            | Type::View(..)
            | Type::Function(_)
            | Type::Promise(_)
            | Type::Channel(_)
            | Type::Shared(_)
            | Type::Weak(_)
            | Type::TaskGroup
            | Type::Atomic(_)
            | Type::Arena
            | Type::Void
            | Type::Error
            | Type::Undecided(_) => {
                unreachable!("the checker accepts only a value that has a text here")
            }
        };
        let args = [before, &value].concat();
        self.builder.build_call(writer, &args, "")?;
        Ok(())
    }
}

struct Pieces<'ctx> {
    args: [BasicMetadataValueEnum<'ctx>; 7],
    piece: PointerValue<'ctx>,
}
