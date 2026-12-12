//! LLVM code for expressions.

use inkwell::values::{
    BasicMetadataValueEnum, BasicValue, BasicValueEnum, FloatValue, IntValue, PointerValue,
};
use inkwell::{FloatPredicate, IntPredicate};

use jolt_sema::evaluate::Value;
use jolt_sema::names::{Builtin, Definition, Global, VariableId};
use jolt_sema::types::{self, EnumValue, Integer, Start, Type};
use jolt_syntax::literal;
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{
    Argument, AssignOp, BinaryOp, Expr, ExprId, FunctionBody, FunctionId, PostfixOp, UnaryOp,
};

use super::generator::{Built, Generator};
use super::object::Lent;
use super::task::Held;

/// What a call gives a function, and the loans to end once the call is
/// over, each with the parameter index and source expression when direct.
pub(super) type Passed<'ctx> = (
    Vec<BasicMetadataValueEnum<'ctx>>,
    Vec<(usize, Lent<'ctx>, Option<ExprId>)>,
);

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn expr(&mut self, id: ExprId) -> Built<Option<BasicValueEnum<'ctx>>> {
        // types #a-part-of-an-array-is-a-view
        if let (Type::Array(_) | Type::FixedArray(_), Type::View(..)) =
            (self.types.of(id), self.types.used_as(id))
        {
            return Ok(Some(self.view_of_all(id)?));
        }
        let Some(value) = self.own_value(id)? else {
            return Ok(None);
        };
        let value = self.widen(value, self.types.of(id), self.types.used_as(id))?;
        Ok(Some(value))
    }

    pub(super) fn own_value(&mut self, id: ExprId) -> Built<Option<BasicValueEnum<'ctx>>> {
        let span = self.tree.expr_span(id);
        self.set_debug_location(span.start);
        let ty = self.types.of(id);
        let value: BasicValueEnum = match self.tree.expr(id) {
            Expr::Number(symbol) => match (ty, self.types.literal(id)) {
                (Type::Integer(integer), Some(value)) => {
                    self.integer_constant(integer, value).into()
                }
                _ => {
                    let value = literal::number(self.tree.text(*symbol));
                    let ty = self.llvm_type(ty).into_float_type();
                    ty.const_float(value).into()
                }
            },
            Expr::Bool(value) => {
                let value = u64::from(*value);
                self.context.bool_type().const_int(value, false).into()
            }
            Expr::String(symbol) => match ty {
                Type::StringSet(_) => self.string_in_set(self.tree.text(*symbol)).into(),
                _ => self.string_literal(self.tree.text(*symbol))?,
            },
            Expr::Null => self.null(Type::Null),
            // objects #classes
            // concurrency #two-ways-for-tasks-to-exchange-data
            Expr::New { args, .. } if matches!(self.types.of(id), Type::Channel(_)) => {
                self.channel_made(id, args)?
            }
            Expr::New { args, .. } if matches!(self.types.of(id), Type::Shared(_)) => {
                self.shared_made(id, args)?
            }
            Expr::New { .. } if self.types.of(id) == Type::TaskGroup => self.task_group_made()?,
            Expr::New { args, .. } if matches!(self.types.of(id), Type::Atomic(_)) => {
                self.atomic_made(id, args)?
            }
            Expr::New { args, .. } if self.types.of(id) == Type::Arena => self.arena_made(args)?,
            Expr::New { args, .. } => self.new_object(id, args)?,
            Expr::Member { .. } if self.types.static_value(id).is_some() => {
                let constant = self.types.static_value(id);
                let constant = constant.expect("the arm is for a constant");
                let value = self.value(constant)?;
                self.narrowed(value, self.types.used_as(constant), ty)?
            }
            Expr::Member { .. } if self.constant_value(id).is_some() => {
                let constant = self.constant_value(id).expect("the arm is for a constant");
                let value = match self.worked_out(id, constant)? {
                    Some(value) => value,
                    None => self.value(constant)?,
                };
                self.narrowed(value, self.types.used_as(constant), ty)?
            }
            Expr::Name(_) | Expr::This => match self.constant_value(id) {
                // projects #modules
                Some(constant) => {
                    let value = match self.worked_out(id, constant)? {
                        Some(value) => value,
                        None => self.value(constant)?,
                    };
                    self.narrowed(value, self.types.used_as(constant), ty)?
                }
                // ownership #3
                None if self.is_lent_or_null(id) => {
                    let address = self.lent_address(id)?;
                    match ty {
                        Type::Optional(_) => self.lent_value(address, ty)?,
                        _ => {
                            let held =
                                self.builder
                                    .build_load(self.llvm_type(ty), address, "value")?;
                            self.retain(held, ty)?;
                            held
                        }
                    }
                }
                None => {
                    let (place, declared) = self.variable_place(id);
                    let held = self
                        .builder
                        .build_load(self.llvm_type(declared), place, "value")?;
                    let value = self.narrowed(held, declared, ty)?;
                    // ownership #1
                    // A variable whose object moves on holds nothing
                    // from here, so the object is never held twice.
                    // concurrency #tasks-cannot-outlive-their-owner
                    // A promise has one owner: what reads it out of a
                    // variable takes it.
                    let takes = self.ownership.empties(id) || matches!(ty, Type::Promise(_));
                    let nothing = match takes {
                        true => self.nothing_held(declared)?,
                        false => None,
                    };
                    match nothing {
                        Some(nothing) => {
                            if self.is_boxed_optional(declared) && declared != ty {
                                self.retain(value, ty)?;
                                self.release(held, declared)?;
                            }
                            self.builder.build_store(place, nothing)?;
                        }
                        None => self.retain(value, ty)?,
                    }
                    self.handed_on(id)?;
                    value
                }
            },
            Expr::Unary { op, operand } => match op {
                UnaryOp::Mut => match self.types.of(*operand) {
                    Type::Array(_) | Type::FixedArray(_) => self.view_of_all(*operand)?,
                    _ => self.value(*operand)?,
                },
                UnaryOp::Not => {
                    let operand = self.boolean(*operand)?;
                    self.builder.build_not(operand, "not")?.into()
                }
                UnaryOp::Negate => match (ty, self.types.literal(id)) {
                    (Type::Integer(integer), Some(value)) => {
                        self.integer_constant(integer, value).into()
                    }
                    (Type::Integer(integer), None) => {
                        let zero = self.integer_type(integer).const_zero();
                        let operand = self.value(*operand)?.into_int_value();
                        self.checked("sub", "-", integer, zero, operand, span)?
                            .into()
                    }
                    _ => {
                        let operand = self.value(*operand)?.into_float_value();
                        self.builder.build_float_neg(operand, "negated")?.into()
                    }
                },
                UnaryOp::Plus => self.value(*operand)?,
                UnaryOp::Increment => self.step(*operand, "++", span)?.1,
                UnaryOp::Decrement => self.step(*operand, "--", span)?.1,
                UnaryOp::BitNot => {
                    let operand = self.value(*operand)?.into_int_value();
                    self.builder.build_not(operand, "flipped")?.into()
                }
                UnaryOp::Typeof => self.type_of(*operand)?,
                // errors #try-pass-the-error-up
                UnaryOp::Try => return self.tried(id, *operand),
                // concurrency #starting-tasks
                UnaryOp::Await => return self.awaited(id, *operand),
                UnaryOp::Unsafe => {
                    let Some(value) = self.expr(*operand)? else {
                        return Ok(None);
                    };
                    value
                }
            },
            Expr::Postfix { op, operand } => match op {
                PostfixOp::Increment => self.step(*operand, "++", span)?.0,
                PostfixOp::Decrement => self.step(*operand, "--", span)?.0,
                PostfixOp::NonNull => self.non_null(id, *operand)?,
            },
            Expr::Binary { op, left, right } => match op {
                BinaryOp::Instanceof => self.instance_of(id, *left)?.into(),
                BinaryOp::And | BinaryOp::Or => {
                    let left = self.boolean(*left)?;
                    self.logical(*op, left, *right)?.into()
                }
                BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::ShiftRightUnsigned => {
                    let left = self.value(*left)?;
                    self.shifted(*op, op.text(), ty, left, *right, span)?
                }
                BinaryOp::Add if ty == Type::String => self.joined(id)?,
                BinaryOp::NullishOr => self.nullish_or(id, *left, *right)?,
                BinaryOp::Equal | BinaryOp::NotEqual
                    if self.compared_with_null(*left, *right).is_some() =>
                {
                    let value = self.compared_with_null(*left, *right);
                    self.is_null(*op, value.expect("checked above"))?.into()
                }
                // types #numbers
                BinaryOp::Divide if ty != Type::F32 => {
                    let left = self.as_number(*left)?;
                    let right = self.as_number(*right)?;
                    self.builder
                        .build_float_div(left, right, "quotient")?
                        .into()
                }
                _ => {
                    let ty = self.types.used_as(*left);
                    if ty == Type::String {
                        let require_const = !matches!(self.tree.expr(*right), Expr::String(_));
                        let (left_val, left_owned) = self.borrowed_string(*left, require_const)?;
                        let so_far = self.held_so_far();
                        if left_owned {
                            self.hold(left_val, ty);
                        }
                        let (right_val, right_owned) = self.borrowed_string(*right, false)?;
                        self.used(so_far);
                        let result =
                            self.operator(*op, op.text(), ty, left_val, right_val, span)?;
                        if left_owned {
                            self.release(left_val, ty)?;
                        }
                        if right_owned {
                            self.release(right_val, ty)?;
                        }
                        result
                    } else {
                        let left = self.value(*left)?;
                        let so_far = self.held_so_far();
                        self.hold(left, ty);
                        let right = self.value(*right)?;
                        self.used(so_far);
                        let result = self.operator(*op, op.text(), ty, left, right, span)?;
                        self.release(left, ty)?;
                        self.release(right, ty)?;
                        result
                    }
                }
            },
            Expr::Assign { op, target, value } => {
                let new = self.assign(id, *op, *target, *value)?;
                self.retain(new, ty)?;
                new
            }
            Expr::Template { .. } => self.joined(id)?,
            Expr::Object(properties) => self.object_literal(id, properties)?,
            // types #enums
            Expr::Member { .. } if self.types.enum_member(id).is_some() => self.enum_member(id),
            Expr::Member { .. } if self.names.library_member(self.tree, id).is_some() => {
                let member = self.names.library_member(self.tree, id);
                let (object, name) = member.expect("the arm is for a part of the library");
                self.library_number(object, name)
            }
            Expr::Member {
                object,
                name,
                optional: true,
            } => self.optional_member(id, *object, *name)?,
            // A `.` after a `?.` goes on only where the chain has not
            // stopped.
            // types #optional
            Expr::Member { object, name, .. } if self.stops_at_null(*object) => {
                self.optional_member(id, *object, *name)?
            }
            Expr::Member { object, .. } if self.types.methods_called().contains_key(&id) => {
                let getter = self.types.methods_called()[&id];
                return self.value_called(id, getter, &[], Some(*object));
            }
            // types #arrays-map-and-set
            Expr::Member { object, .. } if matches!(self.types.of(*object), Type::Array(_)) => {
                self.array_length(*object)?
            }
            Expr::Member { object, .. }
                if matches!(self.types.of(*object), Type::FixedArray(_)) =>
            {
                let Type::FixedArray(fixed) = self.types.of(*object) else {
                    unreachable!();
                };
                let len = self.types.fixed_length(fixed) as f64;
                let (_, temporary) = self.object_place(*object)?;
                self.release_temporary(temporary)?;
                self.context.f64_type().const_float(len).into()
            }
            Expr::Member { object, .. } if matches!(self.types.of(*object), Type::View(..)) => {
                self.view_length(*object)?
            }
            Expr::Member { object, name, .. }
                if matches!(self.types.of(*object), Type::Object(tuple) if self.types.is_tuple(tuple))
                    && self.tree.text(name.symbol) == "length" =>
            {
                let Type::Object(tuple) = self.types.of(*object) else {
                    unreachable!();
                };
                let len = self.types.fields(tuple).len() as f64;
                let (_, temporary) = self.object_place(*object)?;
                self.release_temporary(temporary)?;
                self.context.f64_type().const_float(len).into()
            }
            // types #strings
            Expr::Member { object, name, .. } if self.types.used_as(*object) == Type::String => {
                self.string_member(*object, *name)?
            }
            Expr::Member { object, name, .. } if self.types.of(*object) == Type::Arena => {
                self.arena_member(*object, *name)?
            }
            Expr::Array(elements) => self.array_written(id, elements)?,
            Expr::Index {
                object,
                index,
                optional: true,
            } => self.optional_index(id, *object, *index)?,
            Expr::Index { object, index, .. } if self.stops_at_null(*object) => {
                self.optional_index(id, *object, *index)?
            }
            Expr::Index { object, index, .. }
                if matches!(self.types.of(*object), Type::Pointer(_)) =>
            {
                self.pointer_index(*object, *index)?
            }
            Expr::Index { .. } => {
                let kept = self.declared_place(id)?;
                let (place, element, temporary) = kept.expect("an element has a place");
                let held = self
                    .builder
                    .build_load(self.llvm_type(element), place, "element")?;
                let value = self.narrowed(held, element, ty)?;
                self.retain(value, ty)?;
                self.release_temporary(temporary)?;
                value
            }
            Expr::Member { object, name, .. } => self.member(id, *object, *name)?,
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => self.conditional(id, *condition, *then, *otherwise)?,
            Expr::Call {
                callee,
                args,
                optional,
                ..
            } => return self.call(id, *callee, args, *optional),
            Expr::As { value, .. } => {
                let from = self.types.used_as(*value);
                let value = self.value(*value)?;
                self.convert(value, from, ty, span)?
            }
            // errors #catch-deal-with-it-here
            Expr::Catch { call, handler } => return self.caught(id, *call, handler),
            Expr::Error | Expr::Function(_) => {
                unreachable!("the checker reports this expression")
            }
        };
        Ok(Some(value))
    }

    pub(super) fn discard(&mut self, id: ExprId) -> Built<()> {
        if let Expr::Assign { op, target, value } = self.tree.expr(id) {
            self.assign(id, *op, *target, *value)?;
        } else if let Some(value) = self.expr(id)? {
            self.let_go(id, value, self.types.used_as(id))?;
        }
        Ok(())
    }

    pub(super) fn constant_value(&self, name: ExprId) -> Option<ExprId> {
        match self.names.definition(name) {
            Some(Definition::Variable(variable)) => self.types.constant(variable),
            _ => None,
        }
    }

    fn worked_out(
        &mut self,
        name: ExprId,
        constant: ExprId,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let Some(Definition::Variable(variable)) = self.names.definition(name) else {
            return Ok(None);
        };
        let Some(value) = self.constants.value(variable) else {
            return Ok(None);
        };
        let ty = self.types.variable(variable);
        let ty = if ty == Type::Error {
            self.types.used_as(constant)
        } else {
            ty
        };
        Ok(self.const_llvm_value(value, ty))
    }

    pub(super) fn constant_global_place(
        &mut self,
        name: ExprId,
    ) -> Option<(PointerValue<'ctx>, Type)> {
        let Some(Definition::Variable(variable)) = self.names.definition(name) else {
            return None;
        };
        let ty = self.types.variable(variable);
        if let Some(&global) = self.constant_globals.get(&variable) {
            return Some((global, ty));
        }
        let value = self.constants.value(variable)?;
        let init = self.const_llvm_value(value, ty)?;
        let global = self.module.add_global(init.get_type(), None, "const");
        global.set_initializer(&init);
        if let Type::Atomic(atomic) = ty {
            global.set_constant(false);
            global.set_linkage(inkwell::module::Linkage::Private);
            global.set_unnamed_addr(false);
            let align = self.types.align_of(self.types.atomic_inner(atomic)) as u32;
            global.set_alignment(align);
        } else {
            global.set_constant(true);
            global.set_linkage(inkwell::module::Linkage::Private);
            global.set_unnamed_addr(true);
            if let Type::Object(object) = ty
                && let Some(align) = self.types.layout(object).align
            {
                global.set_alignment(align);
            }
        }
        let ptr = global.as_pointer_value();
        self.constant_globals.insert(variable, ptr);
        Some((ptr, ty))
    }

    pub(super) fn const_llvm_value(&self, value: &Value, ty: Type) -> Option<BasicValueEnum<'ctx>> {
        match (value, ty) {
            (Value::Number(value), Type::Number) => {
                Some(self.context.f64_type().const_float(*value).into())
            }
            (Value::F32(value), Type::F32) => Some(
                self.context
                    .f32_type()
                    .const_float(f64::from(*value))
                    .into(),
            ),
            (Value::Integer(value), Type::Integer(integer)) => {
                Some(self.integer_constant(integer, *value).into())
            }
            (Value::Boolean(value), Type::Boolean) => {
                let value = u64::from(*value);
                Some(self.context.bool_type().const_int(value, false).into())
            }
            (Value::Integer(value), Type::Atomic(atomic)) => {
                let Type::Integer(integer) = self.types.atomic_inner(atomic) else {
                    return None;
                };
                Some(self.integer_constant(integer, *value).into())
            }
            (Value::Boolean(value), Type::Atomic(_)) => Some(
                self.context
                    .i8_type()
                    .const_int(u64::from(*value), false)
                    .into(),
            ),
            (Value::String(text), Type::String) => Some(self.string_constant_value(text)),
            (Value::String(text), Type::StringSet(_)) => {
                let number = self.types.string_number(text)?;
                Some(
                    self.context
                        .i32_type()
                        .const_int(u64::from(number), false)
                        .into(),
                )
            }
            (value, Type::Enum(of)) => self.const_llvm_value(value, self.types.kept_as(of)),
            (Value::Null, Type::Optional(_)) => Some(self.null(ty)),
            (value, Type::Optional(optional)) => {
                let inner = self.types.inner(optional);
                if inner == Type::String {
                    return self.const_llvm_value(value, Type::String);
                }
                let inner_val = self.const_llvm_value(value, inner)?;
                let present = self.context.bool_type().const_all_ones();
                Some(
                    self.context
                        .const_struct(&[present.into(), inner_val], false)
                        .into(),
                )
            }
            (Value::Array(items), Type::FixedArray(fixed)) => {
                let elem_ty = self.types.fixed_element(fixed);
                let llvm_elem = self.llvm_type(elem_ty);
                let mut elems = Vec::with_capacity(items.len());
                for item in items {
                    elems.push(self.const_llvm_value(item, elem_ty)?);
                }
                Some(const_array_of(llvm_elem, &elems))
            }
            (Value::Object(held), Type::Object(object)) => {
                let layout = self.types.layout(object);
                let fields = self.types.fields(object);
                let mut llvm_fields = Vec::with_capacity(fields.len() + 1);
                for field in fields {
                    let val = held
                        .iter()
                        .find(|(sym, _)| *sym == field.name)
                        .map(|(_, v)| v);
                    let llvm_val = match val {
                        Some(v) => self.const_llvm_value(v, field.ty)?,
                        None if matches!(field.ty, Type::Optional(_)) => self.null(field.ty),
                        None => return None,
                    };
                    llvm_fields.push(llvm_val);
                }
                let struct_ty = self.object_type(object);
                if struct_ty.count_fields() as usize > llvm_fields.len() {
                    let pad_ty = struct_ty
                        .get_field_type_at_index(llvm_fields.len() as u32)
                        .expect("padding field exists");
                    llvm_fields.push(pad_ty.const_zero());
                }
                Some(
                    self.context
                        .const_struct(&llvm_fields, layout.packed)
                        .into(),
                )
            }
            _ => None,
        }
    }

    pub(super) fn value(&mut self, id: ExprId) -> Built<BasicValueEnum<'ctx>> {
        // ownership #6
        // A function that a place takes is kept from there.
        let function = self.names.function_passed(self.tree, id);
        if let (Some(function), Type::Function(callable)) = (function, self.types.of(id)) {
            let kept = self.kept_function(function, callable)?;
            return self.widen(kept, self.types.of(id), self.types.used_as(id));
        }
        let value = self.expr(id)?;
        Ok(value.expect("the checker accepts only a value here"))
    }

    fn as_number(&mut self, id: ExprId) -> Built<FloatValue<'ctx>> {
        let value = self.value(id)?;
        let ty = self.types.used_as(id);
        Ok(self.widen(value, ty, Type::Number)?.into_float_value())
    }

    // types #conditions
    pub(super) fn boolean(&mut self, id: ExprId) -> Built<IntValue<'ctx>> {
        if let Type::Optional(_) = self.types.of(id) {
            return self.present(id);
        }
        Ok(self.value(id)?.into_int_value())
    }

    fn step(
        &mut self,
        operand: ExprId,
        op: &str,
        span: Span,
    ) -> Built<(BasicValueEnum<'ctx>, BasicValueEnum<'ctx>)> {
        let (place, declared) = self.place(operand)?;
        let ty = self.types.of(operand);
        let held = self
            .builder
            .build_load(self.llvm_type(declared), place, "before")?;
        let before = self.narrowed(held, declared, ty)?;
        let after: BasicValueEnum = match ty {
            Type::Integer(integer) => {
                let one = self.integer_type(integer).const_int(1, false);
                let instruction = if op == "++" { "add" } else { "sub" };
                self.checked(instruction, op, integer, before.into_int_value(), one, span)?
                    .into()
            }
            _ => {
                let change = if op == "++" { 1.0 } else { -1.0 };
                let before = before.into_float_value();
                let change = before.get_type().const_float(change);
                self.builder
                    .build_float_add(before, change, "after")?
                    .into()
            }
        };
        let stored = self.widen(after, ty, declared)?;
        self.builder.build_store(place, stored)?;
        Ok((before, after))
    }

    /// Writes `&&` or `||` with `left` already worked out. The right side
    /// runs only when the left one does not decide the answer.
    fn logical(
        &mut self,
        op: BinaryOp,
        left: IntValue<'ctx>,
        right: ExprId,
    ) -> Built<IntValue<'ctx>> {
        let function = self.function();
        let left_block = self.builder.get_insert_block().expect("inside a function");
        let right_block = self.context.append_basic_block(function, "right");
        let after = self.context.append_basic_block(function, "after");
        if op == BinaryOp::And {
            self.builder
                .build_conditional_branch(left, right_block, after)?;
        } else {
            self.builder
                .build_conditional_branch(left, after, right_block)?;
        }

        self.builder.position_at_end(right_block);
        let right = self.boolean(right)?;
        let right_end = self.builder.get_insert_block().expect("inside a function");
        self.builder.build_unconditional_branch(after)?;

        self.builder.position_at_end(after);
        let result = self.builder.build_phi(self.context.bool_type(), "result")?;
        result.add_incoming(&[(&left, left_block), (&right, right_end)]);
        Ok(result.as_basic_value().into_int_value())
    }

    fn operator(
        &mut self,
        op: BinaryOp,
        written: &str,
        ty: Type,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
        span: Span,
    ) -> Built<BasicValueEnum<'ctx>> {
        let equality = match op {
            BinaryOp::Equal => Some(true),
            BinaryOp::NotEqual => Some(false),
            _ => None,
        };
        if let Some(equal) = equality {
            return Ok(self.equal(ty, left, right, equal)?.into());
        }
        if let Type::Integer(integer) = ty {
            let (left, right) = (left.into_int_value(), right.into_int_value());
            return self.integer_operator(op, written, integer, left, right, span);
        }
        if ty == Type::StringPos {
            let predicate = match op {
                BinaryOp::Less => IntPredicate::ULT,
                BinaryOp::Greater => IntPredicate::UGT,
                BinaryOp::LessEqual => IntPredicate::ULE,
                BinaryOp::GreaterEqual => IntPredicate::UGE,
                _ => unreachable!("the checker reports this operator on positions"),
            };
            let (left, right) = (left.into_int_value(), right.into_int_value());
            let compared = self
                .builder
                .build_int_compare(predicate, left, right, "compared")?;
            return Ok(compared.into());
        }
        if ty == Type::String {
            return Ok(self.ordered(op, left, right)?.into());
        }

        let (left, right) = (left.into_float_value(), right.into_float_value());
        let builder = &self.builder;
        let compare = |predicate| builder.build_float_compare(predicate, left, right, "compared");
        let value = match op {
            BinaryOp::Add => builder.build_float_add(left, right, "sum")?.into(),
            BinaryOp::Subtract => builder.build_float_sub(left, right, "difference")?.into(),
            BinaryOp::Multiply => builder.build_float_mul(left, right, "product")?.into(),
            BinaryOp::Divide => builder.build_float_div(left, right, "quotient")?.into(),
            BinaryOp::Remainder => builder.build_float_rem(left, right, "remainder")?.into(),
            BinaryOp::Power => {
                // An `f32` is raised as a `number`, which holds it exactly.
                let number = self.context.f64_type();
                let left = builder.build_float_ext(left, number, "base")?;
                let right = builder.build_float_ext(right, number, "exponent")?;
                let power = self.runtime.number_power;
                let call = builder.build_call(power, &[left.into(), right.into()], "power")?;
                let power = call
                    .try_as_basic_value()
                    .expect_basic("`jolt_number_power` returns a number");
                self.convert(power, Type::Number, ty, span)?
            }
            // A comparison with `NaN` on either side is false.
            BinaryOp::Less => compare(FloatPredicate::OLT)?.into(),
            BinaryOp::Greater => compare(FloatPredicate::OGT)?.into(),
            BinaryOp::LessEqual => compare(FloatPredicate::OLE)?.into(),
            BinaryOp::GreaterEqual => compare(FloatPredicate::OGE)?.into(),
            _ => unreachable!("the checker reports this operator"),
        };
        Ok(value)
    }

    fn shifted(
        &mut self,
        op: BinaryOp,
        written: &str,
        ty: Type,
        left: BasicValueEnum<'ctx>,
        amount: ExprId,
        span: Span,
    ) -> Built<BasicValueEnum<'ctx>> {
        let (Type::Integer(integer), Type::Integer(amount_type)) = (ty, self.types.used_as(amount))
        else {
            unreachable!("the checker accepts a shift only of an integer by an integer");
        };
        let amount = (self.value(amount)?.into_int_value(), amount_type);
        let shifted = self.shift(op, written, integer, left.into_int_value(), amount, span)?;
        Ok(shifted.into())
    }

    fn enum_member(&self, id: ExprId) -> BasicValueEnum<'ctx> {
        match self.types.enum_member(id) {
            Some(EnumValue::Number(number)) => self.context.f64_type().const_float(number).into(),
            Some(EnumValue::Whole(whole)) => {
                let Type::Enum(of) = self.types.of(id) else {
                    unreachable!("a member of an enum is a value of the enum");
                };
                let Type::Integer(integer) = self.types.kept_as(of) else {
                    unreachable!("only an enum stored as an integer has whole members");
                };
                self.integer_constant(integer, whole).into()
            }
            Some(EnumValue::String(string)) => {
                let number = u64::from(string);
                self.context.i32_type().const_int(number, false).into()
            }
            None => unreachable!("the checker accepts only a member the enum has"),
        }
    }

    /// Writes `===` when `equal`, and `!==` when not.
    pub(super) fn equal(
        &mut self,
        ty: Type,
        left: BasicValueEnum<'ctx>,
        right: BasicValueEnum<'ctx>,
        equal: bool,
    ) -> Built<IntValue<'ctx>> {
        match ty {
            Type::Enum(of) => self.equal(self.types.kept_as(of), left, right, equal),
            Type::Number | Type::F32 => {
                // `NaN` is equal to nothing, itself included.
                let predicate = if equal {
                    FloatPredicate::OEQ
                } else {
                    FloatPredicate::UNE
                };
                let (left, right) = (left.into_float_value(), right.into_float_value());
                self.builder
                    .build_float_compare(predicate, left, right, "equal")
            }
            Type::Boolean | Type::Integer(_) | Type::StringSet(_) | Type::StringPos => {
                let predicate = if equal {
                    IntPredicate::EQ
                } else {
                    IntPredicate::NE
                };
                let (left, right) = (left.into_int_value(), right.into_int_value());
                self.builder
                    .build_int_compare(predicate, left, right, "equal")
            }
            Type::Pointer(_) => self.pointer_equal(left, right, equal),
            Type::String => {
                let same = self.string_equal_inline(left, right)?;
                if equal {
                    Ok(same)
                } else {
                    self.builder.build_not(same, "differ")
                }
            }
            Type::Object(_) | Type::Optional(_) | Type::Union(_) => {
                let same = match ty {
                    Type::Object(object) => self.objects_equal(object, left, right)?,
                    Type::Union(_) => self.unions_equal(ty, left, right)?,
                    _ => self.optionals_equal(ty, left, right)?,
                };
                if equal {
                    Ok(same)
                } else {
                    self.builder.build_not(same, "differ")
                }
            }
            Type::Null => {
                let same = self.context.bool_type().const_int(u64::from(equal), false);
                Ok(same)
            }
            Type::Array(_) | Type::View(..) => {
                let same = self.arrays_equal(ty, left, right)?;
                if equal {
                    Ok(same)
                } else {
                    self.builder.build_not(same, "differ")
                }
            }
            Type::FixedArray(fixed) => {
                let same = self.fixed_arrays_equal(fixed, left, right)?;
                if equal {
                    Ok(same)
                } else {
                    self.builder.build_not(same, "differ")
                }
            }
            Type::Function(_)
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
                unreachable!("the checker gives both sides a type that is compared")
            }
        }
    }

    /// Writes an assignment and returns the variable's new value, which the
    /// variable holds and the caller does not.
    pub(super) fn assign(
        &mut self,
        id: ExprId,
        op: AssignOp,
        target: ExprId,
        value: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        if op == AssignOp::Binary(BinaryOp::NullishOr) {
            return self.assign_if_null(id, target, value);
        }
        // The checker has shown that nothing uses what this gives.
        if let (Some(&setter), Expr::Member { object, .. }) = (
            self.types.methods_called().get(&target),
            self.tree.expr(target),
        ) {
            let args = [Argument {
                spread: false,
                value,
            }];
            self.called_on(setter, &args, Some(*object))?;
            return Ok(self.context.bool_type().const_zero().into());
        }
        let span = self.tree.expr_span(id);
        let (place, declared) = self.place(target)?;
        // An operator works on the value the checker has shown the target
        // to hold, which a target that may be `null` has inside it.
        let ty = match op {
            AssignOp::Assign => declared,
            AssignOp::Binary(_) => self.types.of(target),
        };
        let packed_target = matches!(
            self.tree.expr(target),
            Expr::Member { object, .. }
                if matches!(self.types.of(*object), Type::Object(obj) if self.types.layout(obj).packed)
        );
        let old = |generator: &Self| {
            let llvm = generator.llvm_type(declared);
            let held = generator.builder.build_load(llvm, place, "old")?;
            if packed_target && let Some(instruction) = held.as_instruction_value() {
                let _ = instruction.set_alignment(1);
            }
            generator.narrowed(held, declared, ty)
        };
        let new = match op {
            AssignOp::Assign => self.value(value)?,
            AssignOp::Binary(BinaryOp::Add) if ty == Type::String => {
                let old = old(self)?;
                self.joined_onto(old, value)?
            }
            AssignOp::Binary(op) => {
                let old = old(self)?;
                match op {
                    BinaryOp::And | BinaryOp::Or => {
                        self.logical(op, old.into_int_value(), value)?.into()
                    }
                    BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::ShiftRightUnsigned => {
                        let written = format!("{}=", op.text());
                        self.shifted(op, &written, ty, old, value, span)?
                    }
                    _ => {
                        let value = self.value(value)?;
                        let written = format!("{}=", op.text());
                        self.operator(op, &written, ty, old, value, span)?
                    }
                }
            }
        };
        let stored = self.widen(new, ty, declared)?;
        // A field has nothing to let go of where its constructor gives it
        // its first value.
        if self.types.is_first_given(id) {
            let store = self.builder.build_store(place, stored)?;
            if packed_target {
                let _ = store.set_alignment(1);
            }
        } else if packed_target {
            self.replace_packed(place, stored, declared)?;
        } else {
            self.replace(place, stored, declared)?;
        }
        Ok(new)
    }

    fn conditional(
        &mut self,
        id: ExprId,
        condition: ExprId,
        then: ExprId,
        otherwise: ExprId,
    ) -> Built<BasicValueEnum<'ctx>> {
        let function = self.function();
        let then_block = self.context.append_basic_block(function, "then");
        let else_block = self.context.append_basic_block(function, "else");
        let after = self.context.append_basic_block(function, "after");
        let condition = self.boolean(condition)?;
        self.builder
            .build_conditional_branch(condition, then_block, else_block)?;

        let mut results = Vec::new();
        for (block, branch) in [(then_block, then), (else_block, otherwise)] {
            self.builder.position_at_end(block);
            let value = self.value(branch)?;
            let end = self.builder.get_insert_block().expect("inside a function");
            self.builder.build_unconditional_branch(after)?;
            results.push((value, end));
        }

        self.builder.position_at_end(after);
        let result = self
            .builder
            .build_phi(self.llvm_type(self.types.of(id)), "result")?;
        for (value, end) in &results {
            result.add_incoming(&[(value, *end)]);
        }
        Ok(result.as_basic_value())
    }

    fn call(
        &mut self,
        id: ExprId,
        callee: ExprId,
        args: &[Argument],
        optional: bool,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        if optional {
            return self.optional_call(id, callee, args);
        }
        if let Some((is_align, ty)) = self.types.layout_query(id) {
            let bytes = if is_align {
                self.types.align_of(ty)
            } else {
                self.types.size_of(ty)
            };
            return Ok(Some(
                self.integer_constant(Integer::Usize, i128::from(bytes))
                    .into(),
            ));
        }
        if let Some(json_call) = self.types.json_call(id) {
            return Ok(Some(self.json_called(id, json_call, args)?));
        }
        if let Some(make) = self.types.array_make(id) {
            return Ok(Some(self.array_made(id, make)?));
        }
        if let Some(mem_call) = self.types.mem_call(id) {
            return self.mem_called(id, mem_call);
        }
        if let Some(asm_call) = self.types.asm_call(id) {
            let asm_call = asm_call.clone();
            return self.asm_called(&asm_call);
        }
        let console = Some(Definition::Global(Global::Console));
        // errors
        if self.names.is_spawn(self.tree, callee) {
            return Ok(Some(self.spawned(id, args)?));
        }
        if self.names.is_isolate(self.tree, callee) {
            return Ok(Some(self.isolated(id, args)?));
        }
        if self
            .names
            .waited_together(self.tree, callee, args)
            .is_some()
        {
            return Ok(Some(self.waited_together(id, callee, args)?));
        }
        if self.names.waits_together(self.tree, callee).is_some() {
            return Ok(Some(self.waited_in_array(id, callee, args[0].value)?));
        }
        match self.names.library_called(self.tree, callee) {
            Some("Ok") => return Ok(Some(self.outcome_made(id, true, args)?)),
            Some("Err") => return Ok(Some(self.outcome_made(id, false, args)?)),
            Some("panic") => {
                self.panic_called(id, args)?;
                return Ok(None);
            }
            Some(_) => return Ok(Some(self.conversion_called(args)?)),
            None => {}
        }
        match self.names.library_member(self.tree, callee) {
            Some(("Array", _)) => return Ok(Some(self.fixed_array_fill(id, args)?)),
            Some(("Number", name)) => return Ok(Some(self.number_asked(name, args)?)),
            Some(("Math", name)) => return Ok(Some(self.math_called(name, args)?)),
            // A number type has `parse` and nothing else.
            Some((library, _)) if types::number_type_named(library).is_some() => {
                return Ok(Some(self.parse_called(id, args)?));
            }
            _ => {}
        }
        // projects #the-program-entry
        // Nothing runs after `exit`, and what is written after it still
        // needs a block to be written in.
        if self.names.exits_program(callee) {
            let exit = self.names.function_called(callee);
            let exit = exit.expect("`exit` is a function of the library");
            self.value_called(id, exit, args, None)?;
            self.builder.build_unreachable()?;
            let never = self.context.append_basic_block(self.function(), "never");
            self.builder.position_at_end(never);
            return Ok(None);
        }
        match self.tree.expr(callee) {
            Expr::Call { .. } => self.call_returned(callee, args),
            Expr::Member { .. } if self.names.function_called(callee).is_some() => {
                let copy = self.types.methods_called().get(&callee).copied();
                let function = copy.unwrap_or_else(|| {
                    self.names
                        .function_called(callee)
                        .expect("the arm is for a function")
                });
                self.value_called(id, function, args, None)
            }
            Expr::Name(_) => {
                // objects #interfaces-with-methods
                let copy = self.types.methods_called().get(&callee).copied();
                let Some(function) = copy.or_else(|| self.names.function_called(callee)) else {
                    return self.call_passed(callee, args);
                };
                self.value_called(id, function, args, None)
            }
            Expr::Member { object, .. } if self.types.is_hash(id) => {
                Ok(Some(self.hash_called(*object)?))
            }
            Expr::Member { object, .. } if self.types.is_same_key(id) => {
                Ok(Some(self.same_key_called(*object, args[0].value)?))
            }
            Expr::Member { object, name, .. }
                if matches!(self.types.of(*object), Type::Channel(_))
                    && self.tree.text(name.symbol) != "clone" =>
            {
                self.channel_method(id, *object, *name, args)
            }
            Expr::Member { object, name, .. } if self.types.of(*object) == Type::TaskGroup => {
                self.task_group_method(*object, *name, args)
            }
            Expr::Member { object, name, .. }
                if matches!(self.types.of(*object), Type::Shared(_) | Type::Weak(_))
                    && self.tree.text(name.symbol) != "clone" =>
            {
                self.shared_method(id, *object, *name, args)
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } if self.tree.text(name.symbol) == "take"
                && matches!(self.types.of(*object), Type::Optional(_))
                && !self.types.methods_called().contains_key(&callee) =>
            {
                Ok(Some(self.optional_taken(*object)?))
            }
            Expr::Member {
                object,
                name,
                optional: true,
            } if self.tree.text(name.symbol) == "clone" => {
                Ok(Some(self.cloned_where_present(id, *object)?))
            }
            Expr::Member {
                object,
                name,
                optional: true,
            } => self.optional_method(id, callee, *object, *name, args),
            Expr::Member {
                object,
                name,
                optional: false,
            } if self.stops_at_null(*object) && self.tree.text(name.symbol) != "clone" => {
                self.optional_method(id, callee, *object, *name, args)
            }
            Expr::Member { object, name, .. }
                if matches!(self.types.of(*object), Type::Array(_))
                    && !self.types.methods_called().contains_key(&callee) =>
            {
                self.array_method(id, *object, *name, args)
            }
            Expr::Member { object, name, .. }
                if matches!(self.types.of(*object), Type::FixedArray(_))
                    && self.tree.text(name.symbol) != "clone"
                    && !self.types.methods_called().contains_key(&callee) =>
            {
                self.fixed_array_method(id, *object, *name, args)
            }
            Expr::Member { object, name, .. }
                if matches!(self.types.of(*object), Type::View(..))
                    && !self.types.methods_called().contains_key(&callee) =>
            {
                self.view_method(id, *object, *name, args)
            }
            Expr::Member { object, name, .. }
                if self.types.used_as(*object) == Type::String
                    && self.tree.text(name.symbol) != "clone" =>
            {
                Ok(Some(self.string_method(id, *object, *name, args)?))
            }
            Expr::Member { object, name, .. }
                if matches!(self.tree.text(name.symbol), "toString" | "toFixed")
                    && matches!(
                        self.types.used_as(*object),
                        Type::Number | Type::F32 | Type::Integer(_) | Type::Boolean
                    ) =>
            {
                Ok(Some(self.text_method(id, *object, *name, args)?))
            }
            Expr::Member { object, name, .. }
                if matches!(
                    self.names.definition(*object),
                    Some(Definition::Builtin(
                        Builtin::Wrap | Builtin::Clamp | Builtin::Safe
                    ))
                ) =>
            {
                let Some(Definition::Builtin(builtin)) = self.names.definition(*object) else {
                    unreachable!("checked by match guard");
                };
                Ok(Some(self.integer_math(id, builtin, *name, args)?))
            }
            Expr::Member { object, name, .. }
                if self.names.definition(*object)
                    == Some(Definition::Builtin(Builtin::Pointer)) =>
            {
                Ok(Some(self.pointer_namespace_call(id, *name, args)?))
            }
            Expr::Member { object, name, .. }
                if self.names.definition(*object)
                    == Some(Definition::Builtin(Builtin::Volatile)) =>
            {
                self.volatile_call(*name, args)
            }
            Expr::Member { object, name, .. }
                if matches!(self.types.of(*object), Type::Pointer(_))
                    && self.tree.text(name.symbol) != "clone" =>
            {
                self.pointer_method(id, *object, *name, args)
            }
            Expr::Member { object, name, .. }
                if matches!(self.types.of(*object), Type::Atomic(_)) =>
            {
                self.atomic_method(*object, *name, args)
            }
            Expr::Member { object, name, .. }
                if matches!(self.types.of(*object), Type::Object(interface) if self.types.is_interface(interface))
                    && self.tree.text(name.symbol) != "clone"
                    && !self.types.methods_called().contains_key(&callee) =>
            {
                let Type::Object(interface) = self.types.of(*object) else {
                    unreachable!("checked by match guard");
                };
                self.interface_method_call(*object, interface, *name, args)
            }
            Expr::Member { .. } if self.types.methods_called().contains_key(&callee) => {
                let method = self.types.methods_called()[&callee];
                let (receiver, args) = self.called_with(callee, args);
                let given = self.value_called(id, method, &args, receiver)?;
                // `sort` gives an array with no name on, in order.
                let sorted = receiver.and_then(|receiver| self.held_arrays.get(&receiver));
                match (given, sorted, self.types.of(id)) {
                    (None, Some(&place), ty @ Type::Array(_)) => {
                        let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
                        let block = self.builder.build_load(pointer, place, "sorted")?;
                        self.retain(block, ty)?;
                        Ok(Some(block))
                    }
                    _ => Ok(given),
                }
            }
            Expr::Member { object, name, .. } if self.names.definition(*object) == console => {
                self.console_log(self.tree.text(name.symbol), args)?;
                Ok(None)
            }
            Expr::Member { .. } if matches!(self.types.of(callee), Type::Function(_)) => {
                self.call_returned(callee, args)
            }
            Expr::Index { .. }
            | Expr::Postfix {
                op: PostfixOp::NonNull,
                ..
            }
            | Expr::Function(_)
            | Expr::Conditional { .. }
            | Expr::Binary {
                op: BinaryOp::NullishOr,
                ..
            } if matches!(self.types.of(callee), Type::Function(_)) => {
                self.call_returned(callee, args)
            }
            // The value of a place is read as a copy that holds its own
            // strings.
            Expr::Member { object, .. } if args.is_empty() => {
                let value = self.value(*object)?;
                if self.types.of(id) == Type::String {
                    return Ok(Some(self.string_owned(value)?));
                }
                Ok(Some(self.copied(value, self.types.of(id))?))
            }
            Expr::Member { object, .. } => {
                let (Type::Integer(integer), [divisor]) = (self.types.of(id), args) else {
                    unreachable!("the checker accepts only `div` as a method of a value");
                };
                let left = self.value(*object)?.into_int_value();
                let right = self.value(divisor.value)?.into_int_value();
                let span = self.tree.expr_span(id);
                Ok(Some(self.divide(integer, left, right, span)?.into()))
            }
            _ => unreachable!("the checker accepts only a call of a function"),
        }
    }

    fn value_called(
        &mut self,
        id: ExprId,
        function: FunctionId,
        args: &[Argument],
        receiver: Option<ExprId>,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        // low-level #calling-c
        if self.types.is_extern(function) {
            return self.extern_called(id, function, args);
        }
        // projects #the-standard-library
        if matches!(self.tree.function(function).body, FunctionBody::None) {
            return self.runtime_called(id, function, args);
        }
        // concurrency #A
        self.lends_through_map = self.names.lends_through_map(id);
        let lends = self.awaited_call == Some(id) || self.lends_through_map;
        self.lends_to_task = lends;
        let result = self.called_on(function, args, receiver)?;
        // The task of a closure that goes on without its caller took
        // along the variables the closure uses.
        if let (false, Expr::Call { callee, .. }) = (lends, self.tree.expr(id))
            && self.tree.function(function).is_async
        {
            self.given_to_task(*callee, self.names.captures(function))?;
        }
        // The value of a borrowed result is a copy that holds its own
        // strings, as the value of any place is.
        // A borrow that may be `null` is an address, or none.
        if self.types.lends_or_null(function) {
            let address = result.expect("a borrowed result is an address");
            let value = self.lent_value(address.into_pointer_value(), self.types.of(id))?;
            return Ok(Some(value));
        }
        if self.types.returns_place(function) {
            let place = result.expect("a borrowed result is a place");
            let ty = self.types.of(id);
            let held =
                self.builder
                    .build_load(self.llvm_type(ty), place.into_pointer_value(), "value")?;
            self.retain(held, ty)?;
            return Ok(Some(held));
        }
        Ok(result)
    }

    pub(super) fn called(
        &mut self,
        function: FunctionId,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        self.called_on(function, args, None)
    }

    /// The object that a call of the method `callee` names is made on,
    /// and what it is passed, where it is passed `args` as it is
    /// written. What goes through a lazy view is called on the view that
    /// picks from, and is passed the function that picks first.
    pub(super) fn called_with(
        &self,
        callee: ExprId,
        args: &[Argument],
    ) -> (Option<ExprId>, Vec<Argument>) {
        let object = match self.tree.expr(callee) {
            Expr::Member { object, .. } => Some(*object),
            _ => None,
        };
        let picked = self.types.effects().get(&callee);
        let Some((from, test)) = picked.and_then(|effect| effect.picked) else {
            return (object, args.to_vec());
        };
        let test = Argument {
            spread: false,
            value: test,
        };
        let args = std::iter::once(test).chain(args.iter().cloned());
        (Some(from), args.collect())
    }

    pub(super) fn value_called_on_place(
        &mut self,
        function: FunctionId,
        args: &[Argument],
        place: PointerValue<'ctx>,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let so_far = self.held_so_far();
        let result = self.called_on_receiver(
            function,
            args,
            Some((place, Lent::borrowed(), None)),
            so_far,
        )?;
        let result_ty = self.types.result(function);
        if self.types.lends_or_null(function) {
            let address = result.expect("a borrowed result is an address");
            let value = self.lent_value(address.into_pointer_value(), result_ty)?;
            return Ok(Some(value));
        }
        if self.types.returns_place(function) {
            let place = result.expect("a borrowed result is a place");
            let held = self.builder.build_load(
                self.llvm_type(result_ty),
                place.into_pointer_value(),
                "value",
            )?;
            self.retain(held, result_ty)?;
            return Ok(Some(held));
        }
        Ok(result)
    }

    pub(super) fn called_on(
        &mut self,
        function: FunctionId,
        args: &[Argument],
        receiver: Option<ExprId>,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        // What is worked out for the call is held until the call is made.
        let so_far = self.held_so_far();
        // The object a method is called on is found first, and passed
        // after what is written between the brackets.
        let receiver = match receiver {
            Some(receiver) => {
                let (place, lent) = self.lend(receiver)?;
                self.hold_lent(&lent);
                Some((place, lent, Some(receiver)))
            }
            None => None,
        };
        self.called_on_receiver(function, args, receiver, so_far)
    }

    fn called_on_receiver(
        &mut self,
        function: FunctionId,
        args: &[Argument],
        receiver: Option<(PointerValue<'ctx>, Lent<'ctx>, Option<ExprId>)>,
        so_far: usize,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        // A task that is not waited for where it starts goes on without
        // its caller, and holds what it is passed itself.
        let lends_to_task = std::mem::take(&mut self.lends_to_task);
        let through_map = std::mem::take(&mut self.lends_through_map);
        let owns = self.tree.function(function).is_async && !lends_to_task;
        let params = self.param_types(function);
        let params: Vec<Type> = params.into_iter().map(|(_, ty)| ty).collect();
        let has_rest = self
            .tree
            .function(function)
            .params
            .last()
            .is_some_and(|param| param.rest);
        let task_keeps = self.tree.function(function).is_async && owns;
        let (mut values, mut lent) =
            self.arguments_for(Some(function), &params, args, has_rest, task_keeps)?;
        if let Some((place, receiver, on)) = receiver {
            values.push(place.into());
            lent.push((params.len(), receiver, on));
        }
        for &variable in self.names.captures(function) {
            values.push(self.variables[&variable].into());
        }
        if self.tree.function(function).is_async {
            let flag = self.context.bool_type();
            values.push(flag.const_int(u64::from(owns), false).into());
            // A call runs the function up to its first wait.
            values.push(flag.const_zero().into());
        }
        self.used(so_far);
        let call = self
            .builder
            .build_call(self.functions[&function], &values, "")?;
        let borrows = self.types.returns_borrow(function);
        for (param, argument, passed) in lent {
            // What the function keeps is its to clean up from here on.
            if owns || self.ownership.keeps(function, param) {
                self.hand_over(argument)?;
                if let Some(passed) = passed {
                    self.emptied_after(passed)?;
                }
            } else if through_map {
                // What is lent has a name, and nothing was made for it.
                self.take_back(argument)?;
            } else if lends_to_task {
                // A task that is waited for where it starts borrows what
                // it is passed until it is done, which is later than its
                // first stop: the `await` ends the loan.
                self.lent_to_task.push(argument);
                self.held.push(Held::Lent(argument));
            } else if borrows {
                self.take_back_later(argument)?;
            } else {
                self.take_back(argument)?;
            }
        }
        Ok(call.try_as_basic_value().basic())
    }

    pub(super) fn emptied_after(&mut self, id: ExprId) -> Built<()> {
        if !self.ownership.empties(id) {
            return Ok(());
        }
        let (place, declared) = self.variable_place(id);
        self.emptied(place, declared)
    }

    pub(super) fn given_to_task(&mut self, at: ExprId, used: &[VariableId]) -> Built<()> {
        for &variable in used {
            if self.ownership.gives_up(at, variable) {
                let place = self.variables[&variable];
                let declared = self.types.variable(variable);
                self.emptied(place, declared)?;
                if let Some(&flag) = self.armed.get(&place) {
                    let gone = self.context.bool_type().const_zero();
                    self.builder.build_store(flag, gone)?;
                }
            }
        }
        Ok(())
    }

    fn emptied(&mut self, place: PointerValue<'ctx>, declared: Type) -> Built<()> {
        let Some(nothing) = self.nothing_held(declared)? else {
            return Ok(());
        };
        let held = self
            .builder
            .build_load(self.llvm_type(declared), place, "held")?;
        self.release(held, declared)?;
        self.builder.build_store(place, nothing)?;
        Ok(())
    }

    fn new_object(&mut self, id: ExprId, args: &[Argument]) -> Built<BasicValueEnum<'ctx>> {
        let ty = self.types.of(id);
        let Type::Object(object) = ty else {
            unreachable!("the checker accepts only `new` of a class");
        };
        if let Some(constructor) = self.types.constructor(object) {
            let made = self.called(constructor, args)?;
            return Ok(made.expect("a constructor returns its object"));
        }
        let place = self.made(ty)?;
        self.builder.build_load(self.llvm_type(ty), place, "made")
    }

    pub(super) fn made(&mut self, ty: Type) -> Built<PointerValue<'ctx>> {
        let Type::Object(object) = ty else {
            unreachable!("a class declares an object type");
        };
        let place = self.room(ty)?;
        let blank = self.blank(ty)?;
        self.builder.build_store(place, blank)?;
        for (name, start) in self.types.fields_given(object).to_vec() {
            let fields = self.types.fields(object);
            let index = fields.iter().position(|field| field.name == name);
            let index = index.expect("the class has the field");
            let value = match start {
                Start::Value(value) => self.value(value)?,
                Start::Null => continue,
                // The field keeps a copy that holds its own strings, as
                // a value read from any place is.
                Start::Parameter(parameter) => {
                    let kept = self.types.variable(parameter);
                    let place = self.variables[&parameter];
                    let held = self
                        .builder
                        .build_load(self.llvm_type(kept), place, "kept")?;
                    self.retain(held, kept)?;
                    held
                }
            };
            let field =
                self.builder
                    .build_struct_gep(self.llvm_type(ty), place, index as u32, "field")?;
            self.builder.build_store(field, value)?;
        }
        Ok(place)
    }

    pub(super) fn arguments(&mut self, params: &[Type], args: &[Argument]) -> Built<Passed<'ctx>> {
        self.arguments_for(None, params, args, false, false)
    }

    pub(super) fn arguments_for(
        &mut self,
        callee: Option<FunctionId>,
        params: &[Type],
        args: &[Argument],
        has_rest: bool,
        task_keeps: bool,
    ) -> Built<Passed<'ctx>> {
        let mut values = Vec::new();
        let mut lent = Vec::new();
        if !has_rest && !args.iter().any(|argument| argument.spread) {
            for (index, &ty) in params.iter().enumerate() {
                let Some(argument) = args.get(index) else {
                    self.push_omitted_argument(&mut values, ty);
                    continue;
                };
                self.push_direct_argument(
                    callee,
                    &mut values,
                    &mut lent,
                    index,
                    ty,
                    argument.value,
                    task_keeps,
                )?;
            }
            return Ok((values, lent));
        }
        let fixed_count = if has_rest {
            params.len().saturating_sub(1)
        } else {
            params.len()
        };
        let rest = if has_rest {
            let rest_ty = *params
                .last()
                .expect("a function with a rest parameter has that parameter");
            let pointer = self.context.ptr_type(inkwell::AddressSpace::default());
            let rest_place = self.room_of(pointer)?;
            self.builder.build_store(rest_place, pointer.const_null())?;
            self.hold_kept(rest_place, rest_ty);
            Some((rest_place, rest_ty))
        } else {
            None
        };
        let mut slot = 0;
        for argument in args {
            if !argument.spread {
                if slot < fixed_count {
                    self.push_direct_argument(
                        callee,
                        &mut values,
                        &mut lent,
                        slot,
                        params[slot],
                        argument.value,
                        task_keeps,
                    )?;
                    slot += 1;
                } else if let Some((rest_place, rest_ty)) = rest {
                    let value = self.value(argument.value)?;
                    self.push(rest_place, rest_ty, value)?;
                }
                continue;
            }
            if slot < fixed_count {
                let src_ty = self.types.of(argument.value);
                let Type::Object(tuple) = src_ty else {
                    unreachable!("the checker accepts only a tuple spread into fixed parameters");
                };
                let tuple_val = self.value(argument.value)?.into_struct_value();
                let fields = self.types.fields(tuple).to_vec();
                for (index, field) in fields.into_iter().enumerate() {
                    let extracted =
                        self.builder
                            .build_extract_value(tuple_val, index as u32, "spread")?;
                    if slot < fixed_count {
                        let param_ty = params[slot];
                        let wide = self.widen(extracted, field.ty, param_ty)?;
                        if self.is_lent(param_ty) {
                            let place = self.room(param_ty)?;
                            self.builder.build_store(place, wide)?;
                            let argument = Lent::temporary(place, param_ty);
                            self.hold_lent(&argument);
                            values.push(place.into());
                            lent.push((slot, argument, None));
                        } else {
                            self.hold(wide, param_ty);
                            values.push(wide.into());
                        }
                        slot += 1;
                    } else if let Some((rest_place, rest_ty)) = rest {
                        let (_, rest_elem) = self.element(rest_ty);
                        let wide = self.widen(extracted, field.ty, rest_elem)?;
                        self.push(rest_place, rest_ty, wide)?;
                    }
                }
            } else if let Some((rest_place, rest_ty)) = rest {
                self.spread_into(rest_place, rest_ty, argument.value)?;
            }
        }
        while slot < fixed_count {
            self.push_omitted_argument(&mut values, params[slot]);
            slot += 1;
        }
        if let Some((rest_place, rest_ty)) = rest {
            values.push(rest_place.into());
            lent.push((fixed_count, Lent::temporary(rest_place, rest_ty), None));
        }
        Ok((values, lent))
    }

    fn push_omitted_argument(&self, values: &mut Vec<BasicMetadataValueEnum<'ctx>>, ty: Type) {
        if self.is_lent(ty) {
            values.push(self.null_place(ty).into());
        } else {
            values.push(self.null(ty).into());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_direct_argument(
        &mut self,
        callee: Option<FunctionId>,
        values: &mut Vec<BasicMetadataValueEnum<'ctx>>,
        lent: &mut Vec<(usize, Lent<'ctx>, Option<ExprId>)>,
        index: usize,
        ty: Type,
        value_id: ExprId,
        task_keeps: bool,
    ) -> Built<()> {
        let passed = self.names.function_passed(self.tree, value_id);
        let keeps = task_keeps || callee.is_some_and(|f| self.ownership.keeps(f, index));
        if let (Type::Function(callable), Some(passed)) = (ty, passed) {
            let function = if keeps {
                self.kept_function(passed, callable)?
            } else {
                self.lent_function(passed, callable)?
            };
            let place = self.room(ty)?;
            self.builder.build_store(place, function)?;
            values.push(place.into());
            if keeps {
                let argument = Lent::temporary(place, ty);
                self.hold_lent(&argument);
                lent.push((index, argument, Some(value_id)));
            }
        } else if let (Type::Optional(optional), Some(passed)) = (ty, passed)
            && let Type::Function(callable) = self.types.inner(optional)
        {
            let function = if keeps {
                self.kept_function(passed, callable)?
            } else {
                self.lent_function(passed, callable)?
            };
            let wrapped = self.some(function, ty)?;
            let place = self.room(ty)?;
            self.builder.build_store(place, wrapped)?;
            values.push(place.into());
            if keeps {
                let argument = Lent::temporary(place, ty);
                self.hold_lent(&argument);
                lent.push((index, argument, Some(value_id)));
            }
        } else if self.is_lent(ty) {
            let (place, argument) = self.lend(value_id)?;
            self.hold_lent(&argument);
            values.push(place.into());
            lent.push((index, argument, Some(value_id)));
        } else {
            let value = self.value(value_id)?;
            self.hold(value, ty);
            values.push(value.into());
        }
        Ok(())
    }

    fn console_log(&mut self, method: &str, args: &[Argument]) -> Built<()> {
        // The stream the line goes to, and its level as the runtime
        // takes it: 1 for a line that is always written, and from 2 on
        // for the log lines, the lowest level last.
        let (stream, level) = match method {
            "log" => (1, 1),
            "error" => (2, 1),
            "warn" => (2, 2),
            "info" => (2, 3),
            "debug" => (2, 4),
            _ => (2, 5),
        };
        let number = self.context.i32_type();
        let (stream, level) = (
            number.const_int(stream, false),
            number.const_int(level, false),
        );
        // Every argument is worked out before anything is printed, so a
        // call inside an argument prints its own line first.
        let mut values = Vec::new();
        let so_far = self.held_so_far();
        for argument in args {
            let ty = self.types.used_as(argument.value);
            // An object that is kept somewhere is read once every
            // argument is worked out, so that it is printed with what a
            // later argument did to it.
            let value = if self.is_lent(ty) && self.is_kept(argument.value) {
                None
            } else {
                let value = self.value(argument.value)?;
                self.hold(value, ty);
                Some(value)
            };
            values.push((argument.value, value, ty));
        }
        self.used(so_far);
        // The line is whole before anything it printed is let go of: a
        // cleanup can print a line of its own.
        // A log line below the level that is asked for is left unwritten
        // by the runtime, once its arguments are worked out.
        self.builder
            .build_call(self.runtime.console_begin, &[level.into()], "")?;
        let mut printed = Vec::new();
        for (index, (id, value, ty)) in values.into_iter().enumerate() {
            if index > 0 {
                self.builder
                    .build_call(self.runtime.console_log_space, &[stream.into()], "")?;
            }
            let value = match value {
                Some(value) => value,
                None => self.value(id)?,
            };
            self.log(stream, value, ty)?;
            printed.push((id, value, ty));
        }
        self.builder
            .build_call(self.runtime.console_log_end, &[stream.into()], "")?;
        for (id, value, ty) in printed {
            self.let_go(id, value, ty)?;
        }
        Ok(())
    }

    pub(super) fn log(
        &mut self,
        stream: IntValue<'ctx>,
        value: BasicValueEnum<'ctx>,
        ty: Type,
    ) -> Built<()> {
        match ty {
            Type::Object(_) | Type::Array(_) | Type::FixedArray(_) | Type::View(..) => {
                self.log_object(stream, value, ty)
            }
            // errors #returning-a-result
            Type::Union(_) if self.types.outcome(ty).is_some() => {
                self.log_object(stream, value, ty)
            }
            Type::Union(_) => self.write_union(value, ty, |generator, inside, member| {
                generator.log(stream, inside, member)
            }),
            Type::Optional(_) if self.is_lent(ty) => self.by_presence(
                value,
                ty,
                |generator, inside, inner| generator.log(stream, inside, inner),
                |generator| generator.log(stream, value, Type::Null),
            ),
            _ => self.write(self.runtime.console_log, &[stream.into()], value, ty),
        }
    }
}

fn const_array_of<'ctx>(
    elem_ty: inkwell::types::BasicTypeEnum<'ctx>,
    elems: &[BasicValueEnum<'ctx>],
) -> BasicValueEnum<'ctx> {
    use inkwell::types::BasicTypeEnum;
    match elem_ty {
        BasicTypeEnum::IntType(t) => {
            let vals: Vec<_> = elems.iter().map(|v| v.into_int_value()).collect();
            t.const_array(&vals).into()
        }
        BasicTypeEnum::FloatType(t) => {
            let vals: Vec<_> = elems.iter().map(|v| v.into_float_value()).collect();
            t.const_array(&vals).into()
        }
        BasicTypeEnum::PointerType(t) => {
            let vals: Vec<_> = elems.iter().map(|v| v.into_pointer_value()).collect();
            t.const_array(&vals).into()
        }
        BasicTypeEnum::StructType(t) => {
            let vals: Vec<_> = elems.iter().map(|v| v.into_struct_value()).collect();
            t.const_array(&vals).into()
        }
        BasicTypeEnum::ArrayType(t) => {
            let vals: Vec<_> = elems.iter().map(|v| v.into_array_value()).collect();
            t.const_array(&vals).into()
        }
        BasicTypeEnum::VectorType(_) | BasicTypeEnum::ScalableVectorType(_) => {
            unreachable!("vector types are not produced by Jolt")
        }
    }
}
