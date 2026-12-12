//! LLVM code for `parse<T>` and `stringify` from `std/json`.
// projects #the-standard-library

use inkwell::module::Linkage;
use inkwell::types::FunctionType;
use inkwell::values::{BasicValueEnum, FunctionValue, IntValue, PointerValue};
use inkwell::{AddressSpace, FloatPredicate, IntPredicate};

use jolt_sema::types::{JsonCall, Object, Type};
use jolt_syntax::syntax::{Argument, ExprId};

use super::generator::{Built, Generator};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn json_called(
        &mut self,
        id: ExprId,
        call: JsonCall,
        args: &[Argument],
    ) -> Built<BasicValueEnum<'ctx>> {
        match call {
            JsonCall::Stringify { value } => self.json_stringify(args[0].value, value),
            JsonCall::Parse { target, error } => self.json_parse(id, args[0].value, target, error),
        }
    }

    fn json_fn(&self, name: &str, sig: FunctionType<'ctx>) -> FunctionValue<'ctx> {
        self.module
            .get_function(name)
            .unwrap_or_else(|| self.module.add_function(name, sig, None))
    }

    fn is_json_value_object(&self, object: Object) -> bool {
        self.names.json_value().is_some() && self.types.class_of(object) == self.names.json_value()
    }

    fn json_write_raw_literal(&mut self, writer: IntValue<'ctx>, text: &str) -> Built<()> {
        let constant = self.string_constant(text)?;
        let [start, length] = self.string_parts(constant)?;
        let ptr = self.context.ptr_type(AddressSpace::default());
        let func = self.json_fn(
            "jolt_json_write_raw",
            self.context.void_type().fn_type(
                &[self.size_type.into(), ptr.into(), self.size_type.into()],
                false,
            ),
        );
        self.builder
            .build_call(func, &[writer.into(), start, length], "")?;
        Ok(())
    }

    fn json_write_string_value(
        &mut self,
        writer: IntValue<'ctx>,
        text: BasicValueEnum<'ctx>,
    ) -> Built<()> {
        let [start, length] = self.string_parts(text)?;
        let ptr = self.context.ptr_type(AddressSpace::default());
        let func = self.json_fn(
            "jolt_json_write_string",
            self.context.void_type().fn_type(
                &[self.size_type.into(), ptr.into(), self.size_type.into()],
                false,
            ),
        );
        self.builder
            .build_call(func, &[writer.into(), start, length], "")?;
        Ok(())
    }

    fn json_set_error_literal(&mut self, reader: IntValue<'ctx>, message: &str) -> Built<()> {
        let constant = self.string_constant(message)?;
        let [start, length] = self.string_parts(constant)?;
        let ptr = self.context.ptr_type(AddressSpace::default());
        let func = self.json_fn(
            "jolt_json_set_error",
            self.context.void_type().fn_type(
                &[self.size_type.into(), ptr.into(), self.size_type.into()],
                false,
            ),
        );
        self.builder
            .build_call(func, &[reader.into(), start, length], "")?;
        Ok(())
    }

    fn json_stringify(&mut self, arg: ExprId, ty: Type) -> Built<BasicValueEnum<'ctx>> {
        let value = if ty == Type::Null {
            None
        } else {
            Some(self.value(arg)?)
        };
        let writer_new = self.json_fn("jolt_json_writer_new", self.size_type.fn_type(&[], false));
        let writer = self
            .builder
            .build_call(writer_new, &[], "writer")?
            .try_as_basic_value()
            .expect_basic("writer_new returns a handle")
            .into_int_value();

        if let Some(val) = value {
            self.emit_json_write(writer, val, ty)?;
            self.release(val, ty)?;
        } else {
            let write_null = self.json_fn(
                "jolt_json_write_null",
                self.context
                    .void_type()
                    .fn_type(&[self.size_type.into()], false),
            );
            self.builder.build_call(write_null, &[writer.into()], "")?;
        }

        let ptr = self.context.ptr_type(AddressSpace::default());
        let finish = self.json_fn(
            "jolt_json_writer_finish",
            self.context
                .void_type()
                .fn_type(&[self.size_type.into(), ptr.into()], false),
        );
        let out = self.room_of(self.string_type)?;
        self.builder
            .build_call(finish, &[writer.into(), out.into()], "")?;
        self.builder.build_load(self.string_type, out, "json")
    }

    fn emit_json_write(
        &mut self,
        writer: IntValue<'ctx>,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        let helper = self.json_writer_for(ty)?;
        let place = self.room(ty)?;
        self.builder.build_store(place, value)?;
        self.builder
            .build_call(helper, &[writer.into(), place.into()], "")?;
        Ok(())
    }

    fn json_writer_for(&mut self, ty: Type) -> Built<FunctionValue<'ctx>> {
        if let Some(&func) = self.json_writers.get(&ty) {
            return Ok(func);
        }
        let ptr = self.context.ptr_type(AddressSpace::default());
        let sig = self
            .context
            .void_type()
            .fn_type(&[self.size_type.into(), ptr.into()], false);
        let func = self
            .module
            .add_function("jolt.json.write", sig, Some(Linkage::Internal));
        self.json_writers.insert(ty, func);

        let outside = self.builder.get_insert_block();
        let entry = self.context.append_basic_block(func, "entry");
        self.builder.position_at_end(entry);
        let writer = func
            .get_nth_param(0)
            .expect("declared with writer")
            .into_int_value();
        let place = func
            .get_nth_param(1)
            .expect("declared with value pointer")
            .into_pointer_value();
        let value = self.builder.build_load(self.llvm_type(ty), place, "val")?;
        self.write_json_body(writer, place, value, ty)?;
        self.builder.build_return(None)?;
        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        Ok(func)
    }

    fn write_json_body(
        &mut self,
        writer: IntValue<'ctx>,
        place: PointerValue<'ctx>,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        let void = self.context.void_type();
        let byte = self.context.i8_type();
        match ty {
            Type::Null => {
                let func = self.json_fn(
                    "jolt_json_write_null",
                    void.fn_type(&[self.size_type.into()], false),
                );
                self.builder.build_call(func, &[writer.into()], "")?;
            }
            Type::Boolean => {
                let b = self
                    .builder
                    .build_int_z_extend(value.into_int_value(), byte, "b")?;
                let func = self.json_fn(
                    "jolt_json_write_bool",
                    void.fn_type(&[self.size_type.into(), byte.into()], false),
                );
                self.builder
                    .build_call(func, &[writer.into(), b.into()], "")?;
            }
            Type::Number => {
                let func = self.json_fn(
                    "jolt_json_write_number",
                    void.fn_type(
                        &[self.size_type.into(), self.context.f64_type().into()],
                        false,
                    ),
                );
                self.builder
                    .build_call(func, &[writer.into(), value.into()], "")?;
            }
            Type::F32 => {
                let wide = self.builder.build_float_ext(
                    value.into_float_value(),
                    self.context.f64_type(),
                    "wide",
                )?;
                let func = self.json_fn(
                    "jolt_json_write_number",
                    void.fn_type(
                        &[self.size_type.into(), self.context.f64_type().into()],
                        false,
                    ),
                );
                self.builder
                    .build_call(func, &[writer.into(), wide.into()], "")?;
            }
            Type::Integer(integer) => {
                let i64_ty = self.context.i64_type();
                let int_val = value.into_int_value();
                if integer.is_signed() {
                    let wide = self.builder.build_int_s_extend(int_val, i64_ty, "wide")?;
                    let func = self.json_fn(
                        "jolt_json_write_i64",
                        void.fn_type(&[self.size_type.into(), i64_ty.into()], false),
                    );
                    self.builder
                        .build_call(func, &[writer.into(), wide.into()], "")?;
                } else {
                    let wide = self.builder.build_int_z_extend(int_val, i64_ty, "wide")?;
                    let func = self.json_fn(
                        "jolt_json_write_u64",
                        void.fn_type(&[self.size_type.into(), i64_ty.into()], false),
                    );
                    self.builder
                        .build_call(func, &[writer.into(), wide.into()], "")?;
                }
            }
            Type::String => {
                self.json_write_string_value(writer, value)?;
            }
            Type::StringSet(_) => {
                let text = self.string_of_set(value)?;
                self.json_write_string_value(writer, text)?;
            }
            Type::Enum(kind) => {
                let kept = self.types.kept_as(kind);
                self.emit_json_write(writer, value, kept)?;
            }
            Type::Optional(_) => {
                let write_null = self.json_fn(
                    "jolt_json_write_null",
                    void.fn_type(&[self.size_type.into()], false),
                );
                self.by_presence(
                    value,
                    ty,
                    |generator, inside, inner_ty| {
                        generator.emit_json_write(writer, inside, inner_ty)
                    },
                    |generator| {
                        generator
                            .builder
                            .build_call(write_null, &[writer.into()], "")?;
                        Ok(())
                    },
                )?;
            }
            Type::Array(_) => {
                let (_, elem_ty) = self.element(ty);
                let (elements, len) = self.run_of(value, ty)?;
                self.json_write_raw_literal(writer, "[")?;
                let size = self.size_type;
                let idx_place = self.room_of(size)?;
                self.builder.build_store(idx_place, size.const_zero())?;
                self.over_elements(elements, len, elem_ty, |generator, elem_ptr| {
                    let idx = generator
                        .builder
                        .build_load(size, idx_place, "idx")?
                        .into_int_value();
                    let next_idx = generator.builder.build_int_add(
                        idx,
                        size.const_int(1, false),
                        "next_idx",
                    )?;
                    generator.builder.build_store(idx_place, next_idx)?;

                    let current = generator.function();
                    let comma = generator.context.append_basic_block(current, "comma");
                    let body_bb = generator.context.append_basic_block(current, "elem");
                    let need_comma = generator.builder.build_int_compare(
                        IntPredicate::NE,
                        idx,
                        size.const_zero(),
                        "need_comma",
                    )?;
                    generator
                        .builder
                        .build_conditional_branch(need_comma, comma, body_bb)?;
                    generator.builder.position_at_end(comma);
                    generator.json_write_raw_literal(writer, ",")?;
                    generator.builder.build_unconditional_branch(body_bb)?;
                    generator.builder.position_at_end(body_bb);

                    let elem = generator.builder.build_load(
                        generator.llvm_type(elem_ty),
                        elem_ptr,
                        "elem",
                    )?;
                    generator.emit_json_write(writer, elem, elem_ty)
                })?;
                self.json_write_raw_literal(writer, "]")?;
            }
            Type::FixedArray(fixed) => {
                let elem_ty = self.types.fixed_element(fixed);
                let count = self.types.fixed_length(fixed);
                let elem_llvm = self.llvm_type(elem_ty);
                self.json_write_raw_literal(writer, "[")?;
                let size = self.size_type;
                let idx_place = self.room_of(size)?;
                self.builder.build_store(idx_place, size.const_zero())?;
                let current = self.function();
                let cond_bb = self.context.append_basic_block(current, "fixed.cond");
                let body_bb = self.context.append_basic_block(current, "fixed.body");
                let comma_bb = self.context.append_basic_block(current, "fixed.comma");
                let write_bb = self.context.append_basic_block(current, "fixed.write");
                let end_bb = self.context.append_basic_block(current, "fixed.end");
                self.builder.build_unconditional_branch(cond_bb)?;

                self.builder.position_at_end(cond_bb);
                let idx = self
                    .builder
                    .build_load(size, idx_place, "idx")?
                    .into_int_value();
                let more = self.builder.build_int_compare(
                    IntPredicate::ULT,
                    idx,
                    size.const_int(count as u64, false),
                    "more",
                )?;
                self.builder
                    .build_conditional_branch(more, body_bb, end_bb)?;

                self.builder.position_at_end(body_bb);
                let need_comma = self.builder.build_int_compare(
                    IntPredicate::NE,
                    idx,
                    size.const_zero(),
                    "need_comma",
                )?;
                self.builder
                    .build_conditional_branch(need_comma, comma_bb, write_bb)?;

                self.builder.position_at_end(comma_bb);
                self.json_write_raw_literal(writer, ",")?;
                self.builder.build_unconditional_branch(write_bb)?;

                self.builder.position_at_end(write_bb);
                // SAFETY: `idx < count` and `place` holds `[count x elem_llvm]`.
                let elem_ptr = unsafe {
                    self.builder.build_in_bounds_gep(
                        self.llvm_type(ty),
                        place,
                        &[size.const_zero(), idx],
                        "elem_ptr",
                    )?
                };
                let elem = self.builder.build_load(elem_llvm, elem_ptr, "elem")?;
                self.emit_json_write(writer, elem, elem_ty)?;
                let next_idx = self
                    .builder
                    .build_int_add(idx, size.const_int(1, false), "next")?;
                self.builder.build_store(idx_place, next_idx)?;
                self.builder.build_unconditional_branch(cond_bb)?;

                self.builder.position_at_end(end_bb);
                self.json_write_raw_literal(writer, "]")?;
            }
            Type::Object(object) if self.is_json_value_object(object) => {
                let helper_id = self
                    .names
                    .json_write_value()
                    .expect("`std/json` defines `writeJsonValue`");
                let helper = self.functions[&helper_id];
                self.builder
                    .build_call(helper, &[writer.into(), place.into()], "")?;
            }
            Type::Object(object) if self.types.is_tuple(object) => {
                let fields = self.types.fields(object).to_vec();
                let struct_val = value.into_struct_value();
                self.json_write_raw_literal(writer, "[")?;
                for (index, field) in fields.into_iter().enumerate() {
                    if index > 0 {
                        self.json_write_raw_literal(writer, ",")?;
                    }
                    let elem =
                        self.builder
                            .build_extract_value(struct_val, index as u32, "elem")?;
                    self.emit_json_write(writer, elem, field.ty)?;
                }
                self.json_write_raw_literal(writer, "]")?;
            }
            Type::Object(object) => {
                let fields = self.types.fields(object).to_vec();
                let struct_val = value.into_struct_value();
                self.json_write_raw_literal(writer, "{")?;
                for (index, field) in fields.into_iter().enumerate() {
                    if index > 0 {
                        self.json_write_raw_literal(writer, ",")?;
                    }
                    let key_name = self.tree.text(field.name).to_owned();
                    let key_const = self.string_constant(&key_name)?;
                    self.json_write_string_value(writer, key_const)?;
                    self.json_write_raw_literal(writer, ":")?;
                    let fval =
                        self.builder
                            .build_extract_value(struct_val, index as u32, "field")?;
                    self.emit_json_write(writer, fval, field.ty)?;
                }
                self.json_write_raw_literal(writer, "}")?;
            }
            _ => unreachable!("the checker rejects unsupported JSON types"),
        }
        Ok(())
    }

    fn json_parse(
        &mut self,
        id: ExprId,
        arg: ExprId,
        target: Type,
        error: Type,
    ) -> Built<BasicValueEnum<'ctx>> {
        let result_ty = self.types.of(id);
        let outcome = self
            .types
            .outcome(result_ty)
            .expect("`parse` returns a `Result`");
        let raw = self.value(arg)?;
        let [start, length] = self.string_parts(raw)?;

        let ptr = self.context.ptr_type(AddressSpace::default());
        let byte = self.context.i8_type();
        let reader_new = self.json_fn(
            "jolt_json_reader_new",
            self.size_type
                .fn_type(&[ptr.into(), self.size_type.into()], false),
        );
        let reader = self
            .builder
            .build_call(reader_new, &[start, length], "reader")?
            .try_as_basic_value()
            .expect_basic("reader_new returns handle")
            .into_int_value();
        self.release(raw, Type::String)?;

        let out_place = self.room(target)?;
        self.builder
            .build_store(out_place, self.llvm_type(target).const_zero())?;

        let read_ok = self.emit_json_read(reader, target, out_place)?;
        let current = self.function();
        let check_eof_bb = self.context.append_basic_block(current, "json.eof");
        let eof_fail_bb = self.context.append_basic_block(current, "json.eof_fail");
        let ok_bb = self.context.append_basic_block(current, "json.ok");
        let err_bb = self.context.append_basic_block(current, "json.err");
        let done_bb = self.context.append_basic_block(current, "json.done");
        self.builder
            .build_conditional_branch(read_ok, check_eof_bb, err_bb)?;

        self.builder.position_at_end(check_eof_bb);
        let reader_eof = self.json_fn(
            "jolt_json_reader_eof",
            byte.fn_type(&[self.size_type.into()], false),
        );
        let eof_byte = self
            .builder
            .build_call(reader_eof, &[reader.into()], "eof")?
            .try_as_basic_value()
            .expect_basic("reader_eof returns byte")
            .into_int_value();
        let is_eof = self.builder.build_int_compare(
            IntPredicate::NE,
            eof_byte,
            byte.const_zero(),
            "is_eof",
        )?;
        self.builder
            .build_conditional_branch(is_eof, ok_bb, eof_fail_bb)?;

        self.builder.position_at_end(eof_fail_bb);
        let parsed_discard =
            self.builder
                .build_load(self.llvm_type(target), out_place, "discard")?;
        self.end(parsed_discard, target)?;
        self.builder.build_unconditional_branch(err_bb)?;

        let reader_free = self.json_fn(
            "jolt_json_reader_free",
            self.context
                .void_type()
                .fn_type(&[self.size_type.into()], false),
        );

        self.builder.position_at_end(ok_bb);
        self.builder.build_call(reader_free, &[reader.into()], "")?;
        let parsed = self
            .builder
            .build_load(self.llvm_type(target), out_place, "parsed")?;
        let ok_obj = self.outcome_object(outcome.ok, true, Some(parsed))?;
        let ok_res = self.widen(ok_obj, outcome.ok, result_ty)?;
        let ok_end = self.builder.get_insert_block().expect("positioned in ok");
        self.builder.build_unconditional_branch(done_bb)?;

        self.builder.position_at_end(err_bb);
        let err_msg_fn = self.json_fn(
            "jolt_json_reader_error",
            self.context
                .void_type()
                .fn_type(&[self.size_type.into(), ptr.into()], false),
        );
        let err_off_fn = self.json_fn(
            "jolt_json_reader_error_offset",
            self.context
                .f64_type()
                .fn_type(&[self.size_type.into()], false),
        );
        let msg_place = self.room_of(self.string_type)?;
        self.builder
            .build_call(err_msg_fn, &[reader.into(), msg_place.into()], "")?;
        let message = self
            .builder
            .build_load(self.string_type, msg_place, "msg")?;
        let offset = self
            .builder
            .build_call(err_off_fn, &[reader.into()], "offset")?
            .try_as_basic_value()
            .expect_basic("offset returns f64");
        self.builder.build_call(reader_free, &[reader.into()], "")?;

        let Type::Object(err_obj_id) = error else {
            unreachable!("JsonError is a class object");
        };
        let mut err_struct = self.object_type(err_obj_id).get_undef();
        for (idx, field) in self.types.fields(err_obj_id).iter().enumerate() {
            let fval = match self.tree.text(field.name) {
                "message" => message,
                "offset" => offset,
                _ => unreachable!("JsonError has only `message` and `offset`"),
            };
            err_struct = self
                .builder
                .build_insert_value(err_struct, fval, idx as u32, "err")?
                .into_struct_value();
        }
        let err_obj = self.outcome_object(outcome.err, false, Some(err_struct.into()))?;
        let err_res = self.widen(err_obj, outcome.err, result_ty)?;
        let err_end = self.builder.get_insert_block().expect("positioned in err");
        self.builder.build_unconditional_branch(done_bb)?;

        self.builder.position_at_end(done_bb);
        let phi = self
            .builder
            .build_phi(self.llvm_type(result_ty), "parsed_result")?;
        phi.add_incoming(&[(&ok_res, ok_end), (&err_res, err_end)]);
        Ok(phi.as_basic_value())
    }

    fn emit_json_read(
        &mut self,
        reader: IntValue<'ctx>,
        ty: Type,
        out_place: PointerValue<'ctx>,
    ) -> Built<IntValue<'ctx>> {
        let helper = self.json_reader_for(ty)?;
        let call =
            self.builder
                .build_call(helper, &[reader.into(), out_place.into()], "read_ok")?;
        Ok(call
            .try_as_basic_value()
            .expect_basic("json reader helper returns i1")
            .into_int_value())
    }

    fn json_reader_for(&mut self, ty: Type) -> Built<FunctionValue<'ctx>> {
        if let Some(&func) = self.json_readers.get(&ty) {
            return Ok(func);
        }
        let ptr = self.context.ptr_type(AddressSpace::default());
        let sig = self
            .context
            .bool_type()
            .fn_type(&[self.size_type.into(), ptr.into()], false);
        let func = self
            .module
            .add_function("jolt.json.read", sig, Some(Linkage::Internal));
        self.json_readers.insert(ty, func);

        let outside = self.builder.get_insert_block();
        let entry = self.context.append_basic_block(func, "entry");
        self.builder.position_at_end(entry);
        let reader = func
            .get_nth_param(0)
            .expect("declared with reader")
            .into_int_value();
        let out = func
            .get_nth_param(1)
            .expect("declared with out pointer")
            .into_pointer_value();
        self.read_json_body(reader, out, ty)?;
        if let Some(outside) = outside {
            self.builder.position_at_end(outside);
        }
        Ok(func)
    }

    fn read_json_body(
        &mut self,
        reader: IntValue<'ctx>,
        out: PointerValue<'ctx>,
        ty: Type,
    ) -> Built<()> {
        let ptr = self.context.ptr_type(AddressSpace::default());
        let byte = self.context.i8_type();
        let bool_ty = self.context.bool_type();
        let f64_ty = self.context.f64_type();
        let size = self.size_type;
        let current = self.function();

        match ty {
            Type::Boolean => {
                let tmp = self.room_of(byte)?;
                let func = self.json_fn(
                    "jolt_json_read_bool",
                    byte.fn_type(&[size.into(), ptr.into()], false),
                );
                let ok_byte = self
                    .builder
                    .build_call(func, &[reader.into(), tmp.into()], "ok")?
                    .try_as_basic_value()
                    .expect_basic("returns byte")
                    .into_int_value();
                let ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    ok_byte,
                    byte.const_zero(),
                    "ok",
                )?;
                let ok_bb = self.context.append_basic_block(current, "bool.ok");
                let fail_bb = self.context.append_basic_block(current, "bool.fail");
                self.builder.build_conditional_branch(ok, ok_bb, fail_bb)?;
                self.builder.position_at_end(ok_bb);
                let loaded = self.builder.build_load(byte, tmp, "b")?.into_int_value();
                let as_bool = self.builder.build_int_compare(
                    IntPredicate::NE,
                    loaded,
                    byte.const_zero(),
                    "flag",
                )?;
                self.builder.build_store(out, as_bool)?;
                self.builder.build_return(Some(&bool_ty.const_all_ones()))?;
                self.builder.position_at_end(fail_bb);
                self.builder.build_return(Some(&bool_ty.const_zero()))?;
            }
            Type::Number => {
                let func = self.json_fn(
                    "jolt_json_read_number",
                    byte.fn_type(&[size.into(), ptr.into()], false),
                );
                let ok_byte = self
                    .builder
                    .build_call(func, &[reader.into(), out.into()], "ok")?
                    .try_as_basic_value()
                    .expect_basic("returns byte")
                    .into_int_value();
                let ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    ok_byte,
                    byte.const_zero(),
                    "ok",
                )?;
                self.builder.build_return(Some(&ok))?;
            }
            Type::F32 => {
                let tmp = self.room_of(f64_ty)?;
                let func = self.json_fn(
                    "jolt_json_read_number",
                    byte.fn_type(&[size.into(), ptr.into()], false),
                );
                let ok_byte = self
                    .builder
                    .build_call(func, &[reader.into(), tmp.into()], "ok")?
                    .try_as_basic_value()
                    .expect_basic("returns byte")
                    .into_int_value();
                let ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    ok_byte,
                    byte.const_zero(),
                    "ok",
                )?;
                let ok_bb = self.context.append_basic_block(current, "f32.ok");
                let fail_bb = self.context.append_basic_block(current, "f32.fail");
                self.builder.build_conditional_branch(ok, ok_bb, fail_bb)?;
                self.builder.position_at_end(ok_bb);
                let wide = self
                    .builder
                    .build_load(f64_ty, tmp, "n")?
                    .into_float_value();
                let narrow = self
                    .builder
                    .build_float_trunc(wide, self.context.f32_type(), "f")?;
                self.builder.build_store(out, narrow)?;
                self.builder.build_return(Some(&bool_ty.const_all_ones()))?;
                self.builder.position_at_end(fail_bb);
                self.builder.build_return(Some(&bool_ty.const_zero()))?;
            }
            Type::Integer(integer) => {
                let i64_ty = self.context.i64_type();
                let tmp = self.room_of(i64_ty)?;
                let name = if integer.is_signed() {
                    "jolt_json_read_i64"
                } else {
                    "jolt_json_read_u64"
                };
                let func = self.json_fn(name, byte.fn_type(&[size.into(), ptr.into()], false));
                let ok_byte = self
                    .builder
                    .build_call(func, &[reader.into(), tmp.into()], "ok")?
                    .try_as_basic_value()
                    .expect_basic("returns byte")
                    .into_int_value();
                let ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    ok_byte,
                    byte.const_zero(),
                    "ok",
                )?;
                let check_bb = self.context.append_basic_block(current, "int.check");
                let ok_bb = self.context.append_basic_block(current, "int.ok");
                let range_err_bb = self.context.append_basic_block(current, "int.range_err");
                let fail_bb = self.context.append_basic_block(current, "int.fail");
                self.builder
                    .build_conditional_branch(ok, check_bb, fail_bb)?;

                self.builder.position_at_end(check_bb);
                let raw_val = self
                    .builder
                    .build_load(i64_ty, tmp, "raw")?
                    .into_int_value();
                let bits = integer.bits();
                if bits < 64 {
                    let in_range = if integer.is_signed() {
                        let min = -(1i64 << (bits - 1));
                        let max = (1i64 << (bits - 1)) - 1;
                        let ge = self.builder.build_int_compare(
                            IntPredicate::SGE,
                            raw_val,
                            i64_ty.const_int(min as u64, true),
                            "ge",
                        )?;
                        let le = self.builder.build_int_compare(
                            IntPredicate::SLE,
                            raw_val,
                            i64_ty.const_int(max as u64, true),
                            "le",
                        )?;
                        self.builder.build_and(ge, le, "in_range")?
                    } else {
                        let max = (1u64 << bits) - 1;
                        self.builder.build_int_compare(
                            IntPredicate::ULE,
                            raw_val,
                            i64_ty.const_int(max, false),
                            "in_range",
                        )?
                    };
                    self.builder
                        .build_conditional_branch(in_range, ok_bb, range_err_bb)?;
                } else {
                    self.builder.build_unconditional_branch(ok_bb)?;
                }

                self.builder.position_at_end(range_err_bb);
                self.json_set_error_literal(reader, "integer value out of range for target type")?;
                self.builder.build_unconditional_branch(fail_bb)?;

                self.builder.position_at_end(ok_bb);
                let target_int = self.integer_type(integer);
                let narrowed = self
                    .builder
                    .build_int_truncate_or_bit_cast(raw_val, target_int, "int")?;
                self.builder.build_store(out, narrowed)?;
                self.builder.build_return(Some(&bool_ty.const_all_ones()))?;

                self.builder.position_at_end(fail_bb);
                self.builder.build_return(Some(&bool_ty.const_zero()))?;
            }
            Type::String => {
                let func = self.json_fn(
                    "jolt_json_read_string",
                    byte.fn_type(&[size.into(), ptr.into()], false),
                );
                let ok_byte = self
                    .builder
                    .build_call(func, &[reader.into(), out.into()], "ok")?
                    .try_as_basic_value()
                    .expect_basic("returns byte")
                    .into_int_value();
                let ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    ok_byte,
                    byte.const_zero(),
                    "ok",
                )?;
                self.builder.build_return(Some(&ok))?;
            }
            Type::StringSet(set) => {
                let tmp = self.room_of(self.string_type)?;
                let func = self.json_fn(
                    "jolt_json_read_string",
                    byte.fn_type(&[size.into(), ptr.into()], false),
                );
                let ok_byte = self
                    .builder
                    .build_call(func, &[reader.into(), tmp.into()], "ok")?
                    .try_as_basic_value()
                    .expect_basic("returns byte")
                    .into_int_value();
                let ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    ok_byte,
                    byte.const_zero(),
                    "ok",
                )?;
                let match_bb = self.context.append_basic_block(current, "set.match");
                let fail_bb = self.context.append_basic_block(current, "set.fail");
                self.builder
                    .build_conditional_branch(ok, match_bb, fail_bb)?;

                self.builder.position_at_end(match_bb);
                let read_str = self.builder.build_load(self.string_type, tmp, "s")?;
                let members: Vec<(u32, String)> = self
                    .types
                    .string_set_members(set)
                    .iter()
                    .map(|&num| (num, self.types.set_strings()[num as usize].clone()))
                    .collect();
                for (num, text) in members {
                    let eq = self.string_equals_literal(read_str, &text)?;
                    let hit_bb = self.context.append_basic_block(current, "set.hit");
                    let next_bb = self.context.append_basic_block(current, "set.next");
                    self.builder.build_conditional_branch(eq, hit_bb, next_bb)?;
                    self.builder.position_at_end(hit_bb);
                    self.release(read_str, Type::String)?;
                    self.builder.build_store(
                        out,
                        self.context.i32_type().const_int(u64::from(num), false),
                    )?;
                    self.builder.build_return(Some(&bool_ty.const_all_ones()))?;
                    self.builder.position_at_end(next_bb);
                }
                self.release(read_str, Type::String)?;
                self.json_set_error_literal(reader, "string does not match any allowed value")?;
                self.builder.build_unconditional_branch(fail_bb)?;

                self.builder.position_at_end(fail_bb);
                self.builder.build_return(Some(&bool_ty.const_zero()))?;
            }
            Type::Enum(kind) => {
                let kept = self.types.kept_as(kind);
                let ok = self.emit_json_read(reader, kept, out)?;
                self.builder.build_return(Some(&ok))?;
            }
            Type::Optional(optional) => {
                let inner_ty = self.types.inner(optional);
                let peek_fn =
                    self.json_fn("jolt_json_peek_kind", f64_ty.fn_type(&[size.into()], false));
                let kind = self
                    .builder
                    .build_call(peek_fn, &[reader.into()], "kind")?
                    .try_as_basic_value()
                    .expect_basic("peek_kind returns f64")
                    .into_float_value();
                let is_null = self.builder.build_float_compare(
                    FloatPredicate::OEQ,
                    kind,
                    f64_ty.const_float(0.0),
                    "is_null",
                )?;
                let null_bb = self.context.append_basic_block(current, "opt.null");
                let some_bb = self.context.append_basic_block(current, "opt.some");
                let some_ok_bb = self.context.append_basic_block(current, "opt.some_ok");
                let fail_bb = self.context.append_basic_block(current, "opt.fail");
                self.builder
                    .build_conditional_branch(is_null, null_bb, some_bb)?;

                self.builder.position_at_end(null_bb);
                let read_null =
                    self.json_fn("jolt_json_read_null", byte.fn_type(&[size.into()], false));
                let null_ok = self
                    .builder
                    .build_call(read_null, &[reader.into()], "null_ok")?
                    .try_as_basic_value()
                    .expect_basic("read_null returns byte")
                    .into_int_value();
                let ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    null_ok,
                    byte.const_zero(),
                    "ok",
                )?;
                self.builder.build_store(out, self.null(ty))?;
                self.builder.build_return(Some(&ok))?;

                self.builder.position_at_end(some_bb);
                let inner_place = self.room(inner_ty)?;
                self.builder
                    .build_store(inner_place, self.llvm_type(inner_ty).const_zero())?;
                let inner_ok = self.emit_json_read(reader, inner_ty, inner_place)?;
                self.builder
                    .build_conditional_branch(inner_ok, some_ok_bb, fail_bb)?;

                self.builder.position_at_end(some_ok_bb);
                let inner_val =
                    self.builder
                        .build_load(self.llvm_type(inner_ty), inner_place, "inner")?;
                let wrapped = self.some(inner_val, ty)?;
                self.builder.build_store(out, wrapped)?;
                self.builder.build_return(Some(&bool_ty.const_all_ones()))?;

                self.builder.position_at_end(fail_bb);
                self.builder.build_return(Some(&bool_ty.const_zero()))?;
            }
            Type::Array(_) => {
                let (_, elem_ty) = self.element(ty);
                let arr_place = self.room_of(ptr)?;
                self.builder.build_store(arr_place, ptr.const_null())?;
                let first_place = self.room_of(byte)?;
                self.builder
                    .build_store(first_place, byte.const_int(1, false))?;
                let elem_place = self.room(elem_ty)?;

                let begin_fn =
                    self.json_fn("jolt_json_begin_array", byte.fn_type(&[size.into()], false));
                let began = self
                    .builder
                    .build_call(begin_fn, &[reader.into()], "began")?
                    .try_as_basic_value()
                    .expect_basic("begin_array returns byte")
                    .into_int_value();
                let ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    began,
                    byte.const_zero(),
                    "ok",
                )?;
                let loop_bb = self.context.append_basic_block(current, "arr.loop");
                let check_end_bb = self.context.append_basic_block(current, "arr.check_end");
                let read_elem_bb = self.context.append_basic_block(current, "arr.elem");
                let push_bb = self.context.append_basic_block(current, "arr.push");
                let done_bb = self.context.append_basic_block(current, "arr.done");
                let cleanup_bb = self.context.append_basic_block(current, "arr.cleanup");
                let fail_bb = self.context.append_basic_block(current, "arr.fail");
                self.builder
                    .build_conditional_branch(ok, loop_bb, fail_bb)?;

                self.builder.position_at_end(loop_bb);
                let first = self
                    .builder
                    .build_load(byte, first_place, "first")?
                    .into_int_value();
                self.builder.build_store(first_place, byte.const_zero())?;
                let next_fn = self.json_fn(
                    "jolt_json_next_element",
                    f64_ty.fn_type(&[size.into(), byte.into()], false),
                );
                let next = self
                    .builder
                    .build_call(next_fn, &[reader.into(), first.into()], "next")?
                    .try_as_basic_value()
                    .expect_basic("next_element returns f64")
                    .into_float_value();
                let is_more = self.builder.build_float_compare(
                    FloatPredicate::OGT,
                    next,
                    f64_ty.const_float(0.0),
                    "more",
                )?;
                self.builder
                    .build_conditional_branch(is_more, read_elem_bb, check_end_bb)?;

                self.builder.position_at_end(check_end_bb);
                let is_end = self.builder.build_float_compare(
                    FloatPredicate::OEQ,
                    next,
                    f64_ty.const_float(0.0),
                    "end",
                )?;
                self.builder
                    .build_conditional_branch(is_end, done_bb, cleanup_bb)?;

                self.builder.position_at_end(read_elem_bb);
                self.builder
                    .build_store(elem_place, self.llvm_type(elem_ty).const_zero())?;
                let elem_ok = self.emit_json_read(reader, elem_ty, elem_place)?;
                self.builder
                    .build_conditional_branch(elem_ok, push_bb, cleanup_bb)?;

                self.builder.position_at_end(push_bb);
                let elem_val =
                    self.builder
                        .build_load(self.llvm_type(elem_ty), elem_place, "elem")?;
                self.push(arr_place, ty, elem_val)?;
                self.builder.build_unconditional_branch(loop_bb)?;

                self.builder.position_at_end(done_bb);
                let arr_val = self.builder.build_load(ptr, arr_place, "arr")?;
                self.builder.build_store(out, arr_val)?;
                self.builder.build_return(Some(&bool_ty.const_all_ones()))?;

                self.builder.position_at_end(cleanup_bb);
                let partial = self.builder.build_load(ptr, arr_place, "partial")?;
                self.end(partial, ty)?;
                self.builder.build_unconditional_branch(fail_bb)?;

                self.builder.position_at_end(fail_bb);
                self.builder.build_return(Some(&bool_ty.const_zero()))?;
            }
            Type::FixedArray(fixed) => {
                let elem_ty = self.types.fixed_element(fixed);
                let count = self.types.fixed_length(fixed);
                let elem_llvm = self.llvm_type(elem_ty);
                let arr_llvm = self.llvm_type(ty);
                let arr_place = self.room(ty)?;
                self.builder.build_store(arr_place, arr_llvm.const_zero())?;
                let idx_place = self.room_of(size)?;
                self.builder.build_store(idx_place, size.const_zero())?;
                let elem_place = self.room(elem_ty)?;

                let begin_fn =
                    self.json_fn("jolt_json_begin_array", byte.fn_type(&[size.into()], false));
                let began = self
                    .builder
                    .build_call(begin_fn, &[reader.into()], "began")?
                    .try_as_basic_value()
                    .expect_basic("begin_array returns byte")
                    .into_int_value();
                let ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    began,
                    byte.const_zero(),
                    "ok",
                )?;
                let cond_bb = self.context.append_basic_block(current, "fix.cond");
                let step_bb = self.context.append_basic_block(current, "fix.step");
                let short_bb = self.context.append_basic_block(current, "fix.short");
                let read_bb = self.context.append_basic_block(current, "fix.read");
                let store_bb = self.context.append_basic_block(current, "fix.store");
                let close_bb = self.context.append_basic_block(current, "fix.close");
                let long_bb = self.context.append_basic_block(current, "fix.long");
                let done_bb = self.context.append_basic_block(current, "fix.done");
                let cleanup_bb = self.context.append_basic_block(current, "fix.cleanup");
                let fail_bb = self.context.append_basic_block(current, "fix.fail");
                self.builder
                    .build_conditional_branch(ok, cond_bb, fail_bb)?;

                let next_fn = self.json_fn(
                    "jolt_json_next_element",
                    f64_ty.fn_type(&[size.into(), byte.into()], false),
                );

                self.builder.position_at_end(cond_bb);
                let idx = self
                    .builder
                    .build_load(size, idx_place, "idx")?
                    .into_int_value();
                let more = self.builder.build_int_compare(
                    IntPredicate::ULT,
                    idx,
                    size.const_int(count as u64, false),
                    "more",
                )?;
                self.builder
                    .build_conditional_branch(more, step_bb, close_bb)?;

                self.builder.position_at_end(step_bb);
                let is_first = self.builder.build_int_compare(
                    IntPredicate::EQ,
                    idx,
                    size.const_zero(),
                    "is_first",
                )?;
                let first_byte = self.builder.build_int_z_extend(is_first, byte, "first")?;
                let next = self
                    .builder
                    .build_call(next_fn, &[reader.into(), first_byte.into()], "next")?
                    .try_as_basic_value()
                    .expect_basic("next_element returns f64")
                    .into_float_value();
                let has_elem = self.builder.build_float_compare(
                    FloatPredicate::OGT,
                    next,
                    f64_ty.const_float(0.0),
                    "has_elem",
                )?;
                self.builder
                    .build_conditional_branch(has_elem, read_bb, short_bb)?;

                self.builder.position_at_end(short_bb);
                let ended_early = self.builder.build_float_compare(
                    FloatPredicate::OEQ,
                    next,
                    f64_ty.const_float(0.0),
                    "ended_early",
                )?;
                let set_short_bb = self.context.append_basic_block(current, "fix.set_short");
                self.builder
                    .build_conditional_branch(ended_early, set_short_bb, cleanup_bb)?;
                self.builder.position_at_end(set_short_bb);
                self.json_set_error_literal(reader, "JSON array has too few elements")?;
                self.builder.build_unconditional_branch(cleanup_bb)?;

                self.builder.position_at_end(read_bb);
                self.builder
                    .build_store(elem_place, elem_llvm.const_zero())?;
                let elem_ok = self.emit_json_read(reader, elem_ty, elem_place)?;
                self.builder
                    .build_conditional_branch(elem_ok, store_bb, cleanup_bb)?;

                self.builder.position_at_end(store_bb);
                let elem_val = self.builder.build_load(elem_llvm, elem_place, "elem")?;
                // SAFETY: `idx < count` and `arr_place` holds `[count x elem_llvm]`.
                let slot = unsafe {
                    self.builder.build_in_bounds_gep(
                        arr_llvm,
                        arr_place,
                        &[size.const_zero(), idx],
                        "slot",
                    )?
                };
                self.builder.build_store(slot, elem_val)?;
                let next_idx =
                    self.builder
                        .build_int_add(idx, size.const_int(1, false), "next_idx")?;
                self.builder.build_store(idx_place, next_idx)?;
                self.builder.build_unconditional_branch(cond_bb)?;

                self.builder.position_at_end(close_bb);
                let first_close = byte.const_int(u64::from(count == 0), false);
                let close_status = self
                    .builder
                    .build_call(next_fn, &[reader.into(), first_close.into()], "close")?
                    .try_as_basic_value()
                    .expect_basic("next_element returns f64")
                    .into_float_value();
                let closed = self.builder.build_float_compare(
                    FloatPredicate::OEQ,
                    close_status,
                    f64_ty.const_float(0.0),
                    "closed",
                )?;
                self.builder
                    .build_conditional_branch(closed, done_bb, long_bb)?;

                self.builder.position_at_end(long_bb);
                let too_many = self.builder.build_float_compare(
                    FloatPredicate::OGT,
                    close_status,
                    f64_ty.const_float(0.0),
                    "too_many",
                )?;
                let set_long_bb = self.context.append_basic_block(current, "fix.set_long");
                self.builder
                    .build_conditional_branch(too_many, set_long_bb, cleanup_bb)?;
                self.builder.position_at_end(set_long_bb);
                self.json_set_error_literal(reader, "JSON array has too many elements")?;
                self.builder.build_unconditional_branch(cleanup_bb)?;

                self.builder.position_at_end(done_bb);
                let finished = self.builder.build_load(arr_llvm, arr_place, "fixed")?;
                self.builder.build_store(out, finished)?;
                self.builder.build_return(Some(&bool_ty.const_all_ones()))?;

                self.builder.position_at_end(cleanup_bb);
                let filled = self
                    .builder
                    .build_load(size, idx_place, "filled")?
                    .into_int_value();
                self.over_elements(arr_place, filled, elem_ty, |generator, slot_ptr| {
                    let v = generator
                        .builder
                        .build_load(elem_llvm, slot_ptr, "clean_elem")?;
                    generator.end(v, elem_ty)
                })?;
                self.builder.build_unconditional_branch(fail_bb)?;

                self.builder.position_at_end(fail_bb);
                self.builder.build_return(Some(&bool_ty.const_zero()))?;
            }
            Type::Object(object) if self.is_json_value_object(object) => {
                let helper_id = self
                    .names
                    .json_read_value()
                    .expect("`std/json` defines `readJsonValue`");
                let helper = self.functions[&helper_id];
                let opt_ty = self.types.result(helper_id);
                let opt_val = self
                    .builder
                    .build_call(helper, &[reader.into()], "val_opt")?
                    .try_as_basic_value()
                    .expect_basic("readJsonValue returns JsonValue?");
                let present = self.is_present(opt_val, opt_ty)?;
                let ok_bb = self.context.append_basic_block(current, "jv.ok");
                let fail_bb = self.context.append_basic_block(current, "jv.fail");
                self.builder
                    .build_conditional_branch(present, ok_bb, fail_bb)?;
                self.builder.position_at_end(ok_bb);
                let unwrapped = self.unwrapped(opt_val, opt_ty)?;
                if self.is_boxed_optional(opt_ty) {
                    self.retain(unwrapped, ty)?;
                    self.release(opt_val, opt_ty)?;
                }
                self.builder.build_store(out, unwrapped)?;
                self.builder.build_return(Some(&bool_ty.const_all_ones()))?;
                self.builder.position_at_end(fail_bb);
                self.builder.build_return(Some(&bool_ty.const_zero()))?;
            }
            Type::Object(object) if self.types.is_tuple(object) => {
                let fields = self.types.fields(object).to_vec();
                let struct_ty = self.object_type(object);
                let tuple_place = self.room(ty)?;
                self.builder
                    .build_store(tuple_place, struct_ty.const_zero())?;
                let mut seen_places = Vec::with_capacity(fields.len());
                for _ in &fields {
                    let flag = self.room_of(bool_ty)?;
                    self.builder.build_store(flag, bool_ty.const_zero())?;
                    seen_places.push(flag);
                }

                let begin_fn =
                    self.json_fn("jolt_json_begin_array", byte.fn_type(&[size.into()], false));
                let began = self
                    .builder
                    .build_call(begin_fn, &[reader.into()], "began")?
                    .try_as_basic_value()
                    .expect_basic("begin_array returns byte")
                    .into_int_value();
                let ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    began,
                    byte.const_zero(),
                    "ok",
                )?;
                let body_bb = self.context.append_basic_block(current, "tup.body");
                let cleanup_bb = self.context.append_basic_block(current, "tup.cleanup");
                let fail_bb = self.context.append_basic_block(current, "tup.fail");
                self.builder
                    .build_conditional_branch(ok, body_bb, fail_bb)?;

                let next_fn = self.json_fn(
                    "jolt_json_next_element",
                    f64_ty.fn_type(&[size.into(), byte.into()], false),
                );
                self.builder.position_at_end(body_bb);
                for (index, field) in fields.iter().enumerate() {
                    let first = byte.const_int(u64::from(index == 0), false);
                    let next = self
                        .builder
                        .build_call(next_fn, &[reader.into(), first.into()], "next")?
                        .try_as_basic_value()
                        .expect_basic("next_element returns f64")
                        .into_float_value();
                    let has_elem = self.builder.build_float_compare(
                        FloatPredicate::OGT,
                        next,
                        f64_ty.const_float(0.0),
                        "has",
                    )?;
                    let elem_bb = self.context.append_basic_block(current, "tup.elem");
                    let miss_bb = self.context.append_basic_block(current, "tup.miss");
                    let cont_bb = self.context.append_basic_block(current, "tup.cont");
                    self.builder
                        .build_conditional_branch(has_elem, elem_bb, miss_bb)?;

                    self.builder.position_at_end(miss_bb);
                    let ended = self.builder.build_float_compare(
                        FloatPredicate::OEQ,
                        next,
                        f64_ty.const_float(0.0),
                        "ended",
                    )?;
                    let set_err_bb = self.context.append_basic_block(current, "tup.short");
                    self.builder
                        .build_conditional_branch(ended, set_err_bb, cleanup_bb)?;
                    self.builder.position_at_end(set_err_bb);
                    self.json_set_error_literal(
                        reader,
                        "JSON array has too few elements for tuple",
                    )?;
                    self.builder.build_unconditional_branch(cleanup_bb)?;

                    self.builder.position_at_end(elem_bb);
                    let fptr = self.builder.build_struct_gep(
                        struct_ty,
                        tuple_place,
                        index as u32,
                        "fptr",
                    )?;
                    let elem_ok = self.emit_json_read(reader, field.ty, fptr)?;
                    self.builder
                        .build_conditional_branch(elem_ok, cont_bb, cleanup_bb)?;

                    self.builder.position_at_end(cont_bb);
                    self.builder
                        .build_store(seen_places[index], bool_ty.const_all_ones())?;
                }
                let first_close = byte.const_int(u64::from(fields.is_empty()), false);
                let close = self
                    .builder
                    .build_call(next_fn, &[reader.into(), first_close.into()], "close")?
                    .try_as_basic_value()
                    .expect_basic("next_element returns f64")
                    .into_float_value();
                let closed = self.builder.build_float_compare(
                    FloatPredicate::OEQ,
                    close,
                    f64_ty.const_float(0.0),
                    "closed",
                )?;
                let done_bb = self.context.append_basic_block(current, "tup.done");
                let extra_bb = self.context.append_basic_block(current, "tup.extra");
                self.builder
                    .build_conditional_branch(closed, done_bb, extra_bb)?;

                self.builder.position_at_end(extra_bb);
                let too_many = self.builder.build_float_compare(
                    FloatPredicate::OGT,
                    close,
                    f64_ty.const_float(0.0),
                    "too_many",
                )?;
                let set_long_bb = self.context.append_basic_block(current, "tup.long");
                self.builder
                    .build_conditional_branch(too_many, set_long_bb, cleanup_bb)?;
                self.builder.position_at_end(set_long_bb);
                self.json_set_error_literal(reader, "JSON array has too many elements for tuple")?;
                self.builder.build_unconditional_branch(cleanup_bb)?;

                self.builder.position_at_end(done_bb);
                let loaded = self.builder.build_load(struct_ty, tuple_place, "tup")?;
                self.builder.build_store(out, loaded)?;
                self.builder.build_return(Some(&bool_ty.const_all_ones()))?;

                self.builder.position_at_end(cleanup_bb);
                self.cleanup_seen_fields(struct_ty, tuple_place, &fields, &seen_places)?;
                self.builder.build_unconditional_branch(fail_bb)?;

                self.builder.position_at_end(fail_bb);
                self.builder.build_return(Some(&bool_ty.const_zero()))?;
            }
            Type::Object(object) => {
                let fields = self.types.fields(object).to_vec();
                let struct_ty = self.object_type(object);
                let obj_place = self.room(ty)?;
                self.builder
                    .build_store(obj_place, struct_ty.const_zero())?;
                let first_place = self.room_of(byte)?;
                self.builder
                    .build_store(first_place, byte.const_int(1, false))?;
                let key_place = self.room_of(self.string_type)?;
                let mut seen_places = Vec::with_capacity(fields.len());
                for _ in &fields {
                    let flag = self.room_of(bool_ty)?;
                    self.builder.build_store(flag, bool_ty.const_zero())?;
                    seen_places.push(flag);
                }

                let begin_fn = self.json_fn(
                    "jolt_json_begin_object",
                    byte.fn_type(&[size.into()], false),
                );
                let began = self
                    .builder
                    .build_call(begin_fn, &[reader.into()], "began")?
                    .try_as_basic_value()
                    .expect_basic("begin_object returns byte")
                    .into_int_value();
                let ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    began,
                    byte.const_zero(),
                    "ok",
                )?;
                let loop_bb = self.context.append_basic_block(current, "obj.loop");
                let check_end_bb = self.context.append_basic_block(current, "obj.check_end");
                let dispatch_bb = self.context.append_basic_block(current, "obj.dispatch");
                let check_req_bb = self.context.append_basic_block(current, "obj.check_req");
                let cleanup_bb = self.context.append_basic_block(current, "obj.cleanup");
                let fail_bb = self.context.append_basic_block(current, "obj.fail");
                self.builder
                    .build_conditional_branch(ok, loop_bb, fail_bb)?;

                self.builder.position_at_end(loop_bb);
                let first = self
                    .builder
                    .build_load(byte, first_place, "first")?
                    .into_int_value();
                self.builder.build_store(first_place, byte.const_zero())?;
                let next_key_fn = self.json_fn(
                    "jolt_json_next_key",
                    f64_ty.fn_type(&[size.into(), byte.into(), ptr.into()], false),
                );
                let status = self
                    .builder
                    .build_call(
                        next_key_fn,
                        &[reader.into(), first.into(), key_place.into()],
                        "status",
                    )?
                    .try_as_basic_value()
                    .expect_basic("next_key returns f64")
                    .into_float_value();
                let has_key = self.builder.build_float_compare(
                    FloatPredicate::OGT,
                    status,
                    f64_ty.const_float(0.0),
                    "has_key",
                )?;
                self.builder
                    .build_conditional_branch(has_key, dispatch_bb, check_end_bb)?;

                self.builder.position_at_end(check_end_bb);
                let ended = self.builder.build_float_compare(
                    FloatPredicate::OEQ,
                    status,
                    f64_ty.const_float(0.0),
                    "ended",
                )?;
                self.builder
                    .build_conditional_branch(ended, check_req_bb, cleanup_bb)?;

                self.builder.position_at_end(dispatch_bb);
                let key_val = self
                    .builder
                    .build_load(self.string_type, key_place, "key")?;
                for (index, field) in fields.iter().enumerate() {
                    let field_name = self.tree.text(field.name).to_owned();
                    let eq = self.string_equals_literal(key_val, &field_name)?;
                    let hit_bb = self.context.append_basic_block(current, "obj.hit");
                    let next_bb = self.context.append_basic_block(current, "obj.next");
                    self.builder.build_conditional_branch(eq, hit_bb, next_bb)?;

                    self.builder.position_at_end(hit_bb);
                    self.release(key_val, Type::String)?;
                    let already = self
                        .builder
                        .build_load(bool_ty, seen_places[index], "already")?
                        .into_int_value();
                    let drop_old_bb = self.context.append_basic_block(current, "obj.drop_old");
                    let read_f_bb = self.context.append_basic_block(current, "obj.read_f");
                    let mark_f_bb = self.context.append_basic_block(current, "obj.mark_f");
                    self.builder
                        .build_conditional_branch(already, drop_old_bb, read_f_bb)?;

                    self.builder.position_at_end(drop_old_bb);
                    let fptr_old = self.builder.build_struct_gep(
                        struct_ty,
                        obj_place,
                        index as u32,
                        "fptr_old",
                    )?;
                    let old_val =
                        self.builder
                            .build_load(self.llvm_type(field.ty), fptr_old, "old_val")?;
                    self.end(old_val, field.ty)?;
                    self.builder
                        .build_store(seen_places[index], bool_ty.const_zero())?;
                    self.builder.build_unconditional_branch(read_f_bb)?;

                    self.builder.position_at_end(read_f_bb);
                    let fptr = self.builder.build_struct_gep(
                        struct_ty,
                        obj_place,
                        index as u32,
                        "fptr",
                    )?;
                    self.builder
                        .build_store(fptr, self.llvm_type(field.ty).const_zero())?;
                    let f_ok = self.emit_json_read(reader, field.ty, fptr)?;
                    self.builder
                        .build_conditional_branch(f_ok, mark_f_bb, cleanup_bb)?;

                    self.builder.position_at_end(mark_f_bb);
                    self.builder
                        .build_store(seen_places[index], bool_ty.const_all_ones())?;
                    self.builder.build_unconditional_branch(loop_bb)?;

                    self.builder.position_at_end(next_bb);
                }

                // Unknown key: release key string and skip its JSON value.
                self.release(key_val, Type::String)?;
                let skip_fn =
                    self.json_fn("jolt_json_skip_value", byte.fn_type(&[size.into()], false));
                let skipped = self
                    .builder
                    .build_call(skip_fn, &[reader.into()], "skipped")?
                    .try_as_basic_value()
                    .expect_basic("skip_value returns byte")
                    .into_int_value();
                let skip_ok = self.builder.build_int_compare(
                    IntPredicate::NE,
                    skipped,
                    byte.const_zero(),
                    "skip_ok",
                )?;
                self.builder
                    .build_conditional_branch(skip_ok, loop_bb, cleanup_bb)?;

                self.builder.position_at_end(check_req_bb);
                for (index, field) in fields.iter().enumerate() {
                    let seen = self
                        .builder
                        .build_load(bool_ty, seen_places[index], "seen")?
                        .into_int_value();
                    let miss_bb = self.context.append_basic_block(current, "obj.miss");
                    let ok_f_bb = self.context.append_basic_block(current, "obj.ok_f");
                    self.builder
                        .build_conditional_branch(seen, ok_f_bb, miss_bb)?;

                    self.builder.position_at_end(miss_bb);
                    if matches!(field.ty, Type::Optional(_)) {
                        let fptr = self.builder.build_struct_gep(
                            struct_ty,
                            obj_place,
                            index as u32,
                            "fptr_null",
                        )?;
                        self.builder.build_store(fptr, self.null(field.ty))?;
                        self.builder.build_unconditional_branch(ok_f_bb)?;
                    } else {
                        let name = self.tree.text(field.name).to_owned();
                        self.json_set_error_literal(
                            reader,
                            &format!("missing required field `{name}`"),
                        )?;
                        self.builder.build_unconditional_branch(cleanup_bb)?;
                    }
                    self.builder.position_at_end(ok_f_bb);
                }
                let loaded = self.builder.build_load(struct_ty, obj_place, "obj")?;
                self.builder.build_store(out, loaded)?;
                self.builder.build_return(Some(&bool_ty.const_all_ones()))?;

                self.builder.position_at_end(cleanup_bb);
                self.cleanup_seen_fields(struct_ty, obj_place, &fields, &seen_places)?;
                self.builder.build_unconditional_branch(fail_bb)?;

                self.builder.position_at_end(fail_bb);
                self.builder.build_return(Some(&bool_ty.const_zero()))?;
            }
            _ => unreachable!("the checker rejects unsupported JSON types"),
        }
        Ok(())
    }

    fn cleanup_seen_fields(
        &mut self,
        struct_ty: inkwell::types::StructType<'ctx>,
        obj_place: PointerValue<'ctx>,
        fields: &[jolt_sema::types::Field],
        seen_places: &[PointerValue<'ctx>],
    ) -> Built<()> {
        let bool_ty = self.context.bool_type();
        let current = self.function();
        for (index, field) in fields.iter().enumerate() {
            if !self.is_held(field.ty) {
                continue;
            }
            let seen = self
                .builder
                .build_load(bool_ty, seen_places[index], "seen")?
                .into_int_value();
            let drop_bb = self.context.append_basic_block(current, "clean.drop");
            let next_bb = self.context.append_basic_block(current, "clean.next");
            self.builder
                .build_conditional_branch(seen, drop_bb, next_bb)?;
            self.builder.position_at_end(drop_bb);
            let fptr = self
                .builder
                .build_struct_gep(struct_ty, obj_place, index as u32, "fptr")?;
            let val = self
                .builder
                .build_load(self.llvm_type(field.ty), fptr, "val")?;
            self.end(val, field.ty)?;
            self.builder.build_unconditional_branch(next_bb)?;
            self.builder.position_at_end(next_bb);
        }
        Ok(())
    }

    fn string_equals_literal(
        &mut self,
        value: BasicValueEnum<'ctx>,
        literal: &str,
    ) -> Built<IntValue<'ctx>> {
        let [a_start, a_len] = self.string_parts(value)?;
        let constant = self.string_constant(literal)?;
        let [b_start, b_len] = self.string_parts(constant)?;
        let byte = self.context.i8_type();
        let eq_byte = self
            .builder
            .build_call(
                self.runtime.string_equal,
                &[a_start, a_len, b_start, b_len],
                "eq",
            )?
            .try_as_basic_value()
            .expect_basic("string_equal returns byte")
            .into_int_value();
        self.builder
            .build_int_compare(IntPredicate::NE, eq_byte, byte.const_zero(), "same")
    }
}
