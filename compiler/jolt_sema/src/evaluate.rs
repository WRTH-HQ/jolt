//! The value of each module-level constant, worked out while compiling:
//! the constant's own code and the functions it calls are run here, the
//! way the compiled program would run them.
// projects #modules

use std::collections::HashMap;

use crate::names::{Builtin, Definition, Names, VariableId};
use crate::types::{EnumValue, Integer, Object, Type, Types};
use jolt_syntax::diagnostic::{Diagnostic, ErrorName};
use jolt_syntax::library;
use jolt_syntax::literal;
use jolt_syntax::source::Span;
use jolt_syntax::syntax::{
    AssignOp, BinaryOp, Expr, ExprId, FunctionBody, FunctionId, ItemKind, Pattern, PostfixOp,
    Property, PropertyName, Stmt, StmtId, Symbol, Tree, UnaryOp, VariableKind,
};

/// A value that is known while compiling.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    F32(f32),
    Integer(i128),
    Boolean(bool),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(Symbol, Value)>),
    Null,
}

/// The values of the module-level constants of one file that were worked
/// out while compiling.
#[derive(Debug, Default)]
pub struct Constants {
    values: HashMap<VariableId, Value>,
}

impl Constants {
    /// The value of the constant `variable`, when it was worked out.
    pub fn value(&self, variable: VariableId) -> Option<&Value> {
        self.values.get(&variable)
    }
}

const STEPS: u32 = 10_000_000;
const DEPTH: u32 = 200;

enum Stopped {
    NotBuilt(Span, &'static str),
    Bug(Span, String),
    Endless(Span),
}

enum Ends {
    Normally,
    Break,
    Continue,
    Return(Option<Value>),
}

enum StepPath {
    Field(Symbol),
    Index(usize, Span),
}

type Worked<T> = Result<T, Stopped>;

struct Evaluator<'a> {
    tree: &'a Tree,
    names: &'a Names,
    types: &'a Types,
    constants: HashMap<VariableId, Value>,
    steps: u32,
    depth: u32,
}

/// Works out each module-level constant of the file, in the order they
/// are written. One whose code this does not run yet is left for the
/// program to work out where it is read, unless the type checker has
/// said that it must be known while compiling.
pub fn constants(tree: &Tree, names: &Names, types: &Types) -> Result<Constants, Vec<Diagnostic>> {
    let mut evaluator = Evaluator {
        tree,
        names,
        types,
        constants: HashMap::new(),
        steps: 0,
        depth: 0,
    };
    let mut diagnostics = Vec::new();
    for stmt in tree.root_in_order() {
        let Stmt::Item(item) = tree.stmt(stmt) else {
            continue;
        };
        let ItemKind::Variable {
            kind: VariableKind::Const,
            declarators,
        } = &item.kind
        else {
            continue;
        };
        for declarator in declarators {
            let (Some(variable), Some(init)) = (names.binding(declarator.pattern), declarator.init)
            else {
                continue;
            };
            let Pattern::Name(name) = tree.pattern(declarator.pattern) else {
                continue;
            };
            evaluator.steps = 0;
            let mut locals = HashMap::new();
            let worked = evaluator.value(&mut locals, init);
            let worked = worked.and_then(|value| {
                let (from, to) = (types.used_as(init), types.variable(variable));
                evaluator.converted(value, from, to, tree.expr_span(init))
            });
            let text = tree.text(name.symbol);
            match worked {
                Ok(value) => {
                    evaluator.constants.insert(variable, value);
                }
                Err(Stopped::Bug(span, why)) => diagnostics.push(
                    Diagnostic::new(
                        ErrorName::ConstantFails,
                        format!("the value of `{text}` cannot be worked out: {why}"),
                        span,
                        "the program would stop here".to_owned(),
                    )
                    .with_secondary(name.span, format!("worked out for `{text}`")),
                ),
                Err(Stopped::Endless(span)) => diagnostics.push(
                    Diagnostic::new(
                        ErrorName::ConstantFails,
                        format!(
                            "the value of `{text}` cannot be worked out: the code does not come \
                             to an end"
                        ),
                        span,
                        "still running here after ten million steps".to_owned(),
                    )
                    .with_secondary(name.span, format!("worked out for `{text}`")),
                ),
                Err(Stopped::NotBuilt(span, what)) if types.is_worked_out(variable) => {
                    let what = format!("{what} in a value that is worked out while compiling");
                    let diagnostic = Diagnostic::not_built(span, &what)
                        .with_secondary(name.span, format!("worked out for `{text}`"));
                    diagnostics.push(diagnostic);
                }
                Err(Stopped::NotBuilt(..)) => {}
            }
        }
    }
    if diagnostics.is_empty() {
        Ok(Constants {
            values: evaluator.constants,
        })
    } else {
        Err(diagnostics)
    }
}

type Locals = HashMap<VariableId, Value>;

impl Evaluator<'_> {
    fn step(&mut self, at: Span) -> Worked<()> {
        self.steps += 1;
        if self.steps > STEPS {
            return Err(Stopped::Endless(at));
        }
        Ok(())
    }

    fn value(&mut self, locals: &mut Locals, id: ExprId) -> Worked<Value> {
        let value = self.expr(locals, id)?;
        let (from, to) = (self.types.of(id), self.types.used_as(id));
        self.converted(value, from, to, self.tree.expr_span(id))
    }

    fn converted(&self, value: Value, from: Type, to: Type, at: Span) -> Worked<Value> {
        if from == to {
            return Ok(value);
        }
        if let Type::Optional(optional) = to {
            return match value {
                Value::Null => Ok(Value::Null),
                other => self.converted(other, from, self.types.inner(optional), at),
            };
        }
        if let Type::Optional(optional) = from {
            return match value {
                Value::Null => Err(Stopped::Bug(at, "this value is `null`".to_owned())),
                other => self.converted(other, self.types.inner(optional), to, at),
            };
        }
        if let Type::Enum(of) = from {
            return self.converted(value, self.types.kept_as(of), to, at);
        }
        if let Type::Enum(of) = to {
            return self.converted(value, from, self.types.kept_as(of), at);
        }
        match (value, from, to) {
            (Value::Integer(value), Type::Integer(_), Type::Number) => {
                Ok(Value::Number(value as f64))
            }
            (Value::Integer(value), Type::Integer(_), Type::F32) => Ok(Value::F32(value as f32)),
            (Value::Number(value), Type::Number, Type::F32) => Ok(Value::F32(value as f32)),
            (Value::F32(value), Type::F32, Type::Number) => Ok(Value::Number(f64::from(value))),
            (Value::Number(value), Type::Number, Type::Integer(to)) => float_to_int(value, to, at),
            (Value::F32(value), Type::F32, Type::Integer(to)) => {
                float_to_int(f64::from(value), to, at)
            }
            (Value::Integer(value), _, Type::Integer(to)) => fitting(value, to, at),
            (value @ (Value::Integer(_) | Value::Boolean(_)), _, Type::Atomic(_)) => Ok(value),
            (Value::Object(fields), Type::Object(from_obj), Type::Object(to_obj)) => {
                self.convert_object(fields, from_obj, to_obj, at)
            }
            (Value::Array(items), Type::FixedArray(from_arr), Type::FixedArray(to_arr)) => {
                let from_elem = self.types.fixed_element(from_arr);
                let to_elem = self.types.fixed_element(to_arr);
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.converted(item, from_elem, to_elem, at)?);
                }
                Ok(Value::Array(out))
            }
            (value @ (Value::Null | Value::String(_) | Value::Boolean(_)), ..) => Ok(value),
            (value @ Value::Number(_), _, Type::Number) => Ok(value),
            (value @ Value::F32(_), _, Type::F32) => Ok(value),
            _ => Err(Stopped::NotBuilt(at, "this conversion")),
        }
    }

    fn convert_object(
        &self,
        fields: Vec<(Symbol, Value)>,
        from: Object,
        to: Object,
        at: Span,
    ) -> Worked<Value> {
        let from_fields = self.types.fields(from);
        let to_fields = self.types.fields(to);
        let mut out = Vec::with_capacity(to_fields.len());
        for field in to_fields {
            if let Some((_, val)) = fields.iter().find(|(sym, _)| *sym == field.name) {
                let from_ty = from_fields
                    .iter()
                    .find(|f| f.name == field.name)
                    .map_or(field.ty, |f| f.ty);
                let converted = self.converted(val.clone(), from_ty, field.ty, at)?;
                out.push((field.name, converted));
            } else if matches!(field.ty, Type::Optional(_)) {
                out.push((field.name, Value::Null));
            } else {
                return Err(Stopped::NotBuilt(at, "this conversion"));
            }
        }
        Ok(Value::Object(out))
    }

    fn expr(&mut self, locals: &mut Locals, id: ExprId) -> Worked<Value> {
        let span = self.tree.expr_span(id);
        self.step(span)?;
        match self.tree.expr(id) {
            Expr::Number(symbol) => match (self.types.of(id), self.types.literal(id)) {
                (Type::Integer(_), Some(value)) => Ok(Value::Integer(value)),
                (Type::F32, Some(value)) => Ok(Value::F32(value as f32)),
                (Type::F32, None) => {
                    Ok(Value::F32(literal::number(self.tree.text(*symbol)) as f32))
                }
                (_, Some(value)) => Ok(Value::Number(value as f64)),
                _ => Ok(Value::Number(literal::number(self.tree.text(*symbol)))),
            },
            Expr::Bool(value) => Ok(Value::Boolean(*value)),
            Expr::Null => Ok(Value::Null),
            Expr::String(symbol)
                if matches!(self.types.of(id), Type::String | Type::StringSet(_)) =>
            {
                let text = literal::string(self.tree.text(*symbol));
                Ok(Value::String(
                    text.expect("the checker reports a wrong escape"),
                ))
            }
            Expr::Member { .. } if self.types.enum_member(id).is_some() => {
                match self.types.enum_member(id).expect("checked above") {
                    EnumValue::Number(number) => Ok(Value::Number(number)),
                    EnumValue::Whole(whole) => Ok(Value::Integer(whole)),
                    EnumValue::String(index) => {
                        let text = self.types.set_strings()[index as usize].clone();
                        Ok(Value::String(text))
                    }
                }
            }
            Expr::Member { .. } if self.names.library_member(self.tree, id).is_some() => {
                let member = self.names.library_member(self.tree, id);
                let (object, name) = member.expect("the arm is for a part of the library");
                let number = library::member(object, self.tree.text(name.symbol));
                number
                    .map(Value::Number)
                    .ok_or(Stopped::NotBuilt(span, "this name"))
            }
            Expr::Name(_) | Expr::Member { .. }
                if matches!(self.names.definition(id), Some(Definition::Variable(_))) =>
            {
                let Some(Definition::Variable(variable)) = self.names.definition(id) else {
                    return Err(Stopped::NotBuilt(span, "this name"));
                };
                let known = locals
                    .get(&variable)
                    .or_else(|| self.constants.get(&variable));
                known.cloned().ok_or(Stopped::NotBuilt(
                    span,
                    "a value that is not known while compiling",
                ))
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } => {
                let held = self.value(locals, *object)?;
                match held {
                    Value::Array(items) if self.tree.text(name.symbol) == "length" => {
                        Ok(Value::Number(items.len() as f64))
                    }
                    Value::String(text) if self.tree.text(name.symbol) == "length" => {
                        Ok(Value::Number(text.len() as f64))
                    }
                    Value::Object(fields) => fields
                        .into_iter()
                        .find(|(sym, _)| *sym == name.symbol)
                        .map(|(_, val)| val)
                        .ok_or(Stopped::NotBuilt(span, "this field")),
                    _ => Err(Stopped::NotBuilt(span, "this member")),
                }
            }
            Expr::Index {
                object,
                index,
                optional: false,
            } => {
                let held = self.value(locals, *object)?;
                let idx_val = self.value(locals, *index)?;
                let idx = as_index(&idx_val, self.tree.expr_span(*index))?;
                match held {
                    Value::Array(items) => items.get(idx).cloned().ok_or_else(|| {
                        Stopped::Bug(
                            span,
                            format!("index {idx} is out of range for length {}", items.len()),
                        )
                    }),
                    Value::Object(fields) => {
                        fields.get(idx).map(|(_, val)| val.clone()).ok_or_else(|| {
                            Stopped::Bug(
                                span,
                                format!("index {idx} is out of range for length {}", fields.len()),
                            )
                        })
                    }
                    _ => Err(Stopped::NotBuilt(span, "indexing this value")),
                }
            }
            Expr::Array(elements) => match self.types.of(id) {
                Type::FixedArray(fixed) => {
                    let elem_ty = self.types.fixed_element(fixed);
                    let mut values = Vec::with_capacity(elements.len());
                    for element in elements {
                        let value = self.value(locals, element.value)?;
                        let value = self.converted(
                            value,
                            self.types.used_as(element.value),
                            elem_ty,
                            self.tree.expr_span(element.value),
                        )?;
                        values.push(value);
                    }
                    Ok(Value::Array(values))
                }
                Type::Object(tuple) if self.types.is_tuple(tuple) => {
                    let fields = self.types.fields(tuple);
                    let mut out = Vec::with_capacity(elements.len());
                    for (slot, element) in elements.iter().enumerate() {
                        let value = self.value(locals, element.value)?;
                        let value = self.converted(
                            value,
                            self.types.used_as(element.value),
                            fields[slot].ty,
                            self.tree.expr_span(element.value),
                        )?;
                        out.push((fields[slot].name, value));
                    }
                    Ok(Value::Object(out))
                }
                _ => Err(Stopped::NotBuilt(span, "this kind of array")),
            },
            Expr::Object(properties) => {
                let Type::Object(object) = self.types.of(id) else {
                    return Err(Stopped::NotBuilt(span, "this object"));
                };
                let mut map: HashMap<Symbol, Value> = HashMap::new();
                for prop in properties {
                    match &prop.node {
                        Property::Field { name, value } => {
                            let PropertyName::Name(field_name) = name else {
                                return Err(Stopped::NotBuilt(span, "a computed property"));
                            };
                            let val = self.value(locals, *value)?;
                            map.insert(field_name.symbol, val);
                        }
                        Property::Shorthand { name, value } => {
                            let val = self.value(locals, *value)?;
                            map.insert(name.symbol, val);
                        }
                        Property::Spread(spread) => {
                            let Value::Object(spread_fields) = self.value(locals, *spread)? else {
                                return Err(Stopped::NotBuilt(span, "spreading this value"));
                            };
                            for (sym, val) in spread_fields {
                                map.insert(sym, val);
                            }
                        }
                        Property::Method { .. } => {
                            return Err(Stopped::NotBuilt(span, "an object method"));
                        }
                    }
                }
                let mut fields = Vec::new();
                for field in self.types.fields(object) {
                    if let Some(val) = map.remove(&field.name) {
                        fields.push((field.name, val));
                    } else if matches!(field.ty, Type::Optional(_)) {
                        fields.push((field.name, Value::Null));
                    } else {
                        return Err(Stopped::NotBuilt(span, "this object"));
                    }
                }
                Ok(Value::Object(fields))
            }
            Expr::Template { strings, values } => {
                let mut text = String::new();
                for (index, piece) in strings.iter().enumerate() {
                    let piece = literal::template_piece(self.tree.text(piece.symbol));
                    text.push_str(&piece.expect("the checker reports a wrong escape"));
                    if let Some(&value) = values.get(index) {
                        let part = self.value(locals, value)?;
                        text.push_str(&self.text_of(&part, self.types.used_as(value), span)?);
                    }
                }
                Ok(Value::String(text))
            }
            Expr::New { args, .. } if matches!(self.types.of(id), Type::Atomic(_)) => {
                let Some(arg) = args.first() else {
                    return Err(Stopped::NotBuilt(span, "this atomic"));
                };
                let Type::Atomic(atomic) = self.types.of(id) else {
                    unreachable!("checked by match guard");
                };
                let initial = self.value(locals, arg.value)?;
                let target = self.types.atomic_inner(atomic);
                self.converted(initial, self.types.used_as(arg.value), target, span)
            }
            Expr::Unary { op, operand } => self.unary(locals, id, *op, *operand),
            Expr::Postfix { op, operand } => {
                let by = match op {
                    PostfixOp::Increment => BinaryOp::Add,
                    PostfixOp::Decrement => BinaryOp::Subtract,
                    PostfixOp::NonNull => {
                        let val = self.value(locals, *operand)?;
                        if val == Value::Null {
                            return Err(Stopped::Bug(span, "this value is `null`".to_owned()));
                        }
                        return Ok(val);
                    }
                };
                let before = self.value(locals, *operand)?;
                self.stepped(locals, *operand, by, span)?;
                Ok(before)
            }
            Expr::Binary { op, left, right } => self.binary(locals, *op, *left, *right, span),
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => match self.value(locals, *condition)? {
                Value::Boolean(true) => self.value(locals, *then),
                Value::Boolean(false) => self.value(locals, *otherwise),
                _ => Err(Stopped::NotBuilt(span, "this condition")),
            },
            Expr::As { value, .. } => {
                let found = self.value(locals, *value)?;
                self.converted(found, self.types.used_as(*value), self.types.of(id), span)
            }
            Expr::Assign { op, target, value } => {
                let given = self.value(locals, *value)?;
                let given = match op {
                    AssignOp::Assign => given,
                    AssignOp::Binary(op) => {
                        let held = self.value(locals, *target)?;
                        let ty = self.types.used_as(*target);
                        self.operated(*op, ty, held, given, self.types.used_as(*value), span)?
                    }
                };
                self.assign_place(locals, *target, given.clone())?;
                Ok(given)
            }
            Expr::Call { callee, args, .. } => self.call_expr(locals, id, *callee, args, span),
            _ => Err(Stopped::NotBuilt(span, "this kind of value")),
        }
    }

    fn call_expr(
        &mut self,
        locals: &mut Locals,
        id: ExprId,
        callee: ExprId,
        args: &[jolt_syntax::syntax::Argument],
        span: Span,
    ) -> Worked<Value> {
        if let Some((is_align, ty)) = self.types.layout_query(id) {
            let bytes = if is_align {
                self.types.align_of(ty)
            } else {
                self.types.size_of(ty)
            };
            return Ok(Value::Integer(i128::from(bytes)));
        }
        if let Some(("Array", name)) = self.names.library_member(self.tree, callee)
            && self.tree.text(name.symbol) == "fill"
            && let Type::FixedArray(fixed) = self.types.of(id)
            && let [arg] = args
        {
            let fill = self.value(locals, arg.value)?;
            let elem_ty = self.types.fixed_element(fixed);
            let fill = self.converted(fill, self.types.used_as(arg.value), elem_ty, span)?;
            return Ok(Value::Array(vec![fill; self.types.fixed_length(fixed)]));
        }
        if let Expr::Member { object, name, .. } = self.tree.expr(callee) {
            if let Some(Definition::Builtin(
                builtin @ (Builtin::Wrap | Builtin::Clamp | Builtin::Safe),
            )) = self.names.definition(*object)
                && let [left_arg, right_arg] = args
            {
                let left = self.value(locals, left_arg.value)?;
                let right = self.value(locals, right_arg.value)?;
                let op_name = self.tree.text(name.symbol);
                let Type::Integer(of) = self.types.used_as(left_arg.value) else {
                    return Err(Stopped::NotBuilt(span, "this math operation"));
                };
                let (Value::Integer(a), Value::Integer(b)) = (left, right) else {
                    return Err(Stopped::NotBuilt(span, "this math operation"));
                };
                return eval_checked_math(builtin, op_name, of, a, b, span);
            }
            if self.tree.text(name.symbol) == "div"
                && let Type::Integer(of) = self.types.of(*object)
                && let [divisor_arg] = args
            {
                let left = self.value(locals, *object)?;
                let right = self.value(locals, divisor_arg.value)?;
                let (Value::Integer(a), Value::Integer(b)) = (left, right) else {
                    return Err(Stopped::NotBuilt(span, "integer division on these values"));
                };
                if b == 0 {
                    return Err(Stopped::Bug(span, "division by zero".to_owned()));
                }
                return fitting(a / b, of, span);
            }
        }
        let found = self.types.methods_called().get(&callee).copied();
        let named = match self.names.definition(callee) {
            Some(Definition::Function(function)) => Some(function),
            _ => None,
        };
        let Some(function) = found.or(named) else {
            return Err(Stopped::NotBuilt(span, "a call of this kind"));
        };
        let mut passed = Vec::new();
        for argument in args {
            passed.push(self.value(locals, argument.value)?);
        }
        let given = self.call(function, passed, span)?;
        given.ok_or(Stopped::NotBuilt(span, "a call that gives no value"))
    }

    fn place_path(
        &mut self,
        locals: &mut Locals,
        target: ExprId,
    ) -> Worked<(VariableId, Vec<StepPath>)> {
        let mut steps = Vec::new();
        let mut current = target;
        loop {
            match self.tree.expr(current) {
                Expr::Name(_) => {
                    let span = self.tree.expr_span(current);
                    match self.names.definition(current) {
                        Some(Definition::Variable(variable)) if locals.contains_key(&variable) => {
                            steps.reverse();
                            return Ok((variable, steps));
                        }
                        _ => {
                            return Err(Stopped::NotBuilt(
                                span,
                                "a new value for anything but a variable",
                            ));
                        }
                    }
                }
                Expr::Member {
                    object,
                    name,
                    optional: false,
                } => {
                    steps.push(StepPath::Field(name.symbol));
                    current = *object;
                }
                Expr::Index {
                    object,
                    index,
                    optional: false,
                } => {
                    let idx_val = self.value(locals, *index)?;
                    let idx_span = self.tree.expr_span(*index);
                    let idx = as_index(&idx_val, idx_span)?;
                    steps.push(StepPath::Index(idx, idx_span));
                    current = *object;
                }
                _ => {
                    return Err(Stopped::NotBuilt(
                        self.tree.expr_span(current),
                        "a new value for anything but a variable",
                    ));
                }
            }
        }
    }

    fn assign_place(&mut self, locals: &mut Locals, target: ExprId, given: Value) -> Worked<()> {
        let (variable, steps) = self.place_path(locals, target)?;
        let span = self.tree.expr_span(target);
        let root = locals
            .get_mut(&variable)
            .expect("place_path verified variable is in locals");
        assign_steps(root, &steps, given, span)
    }

    fn stepped(
        &mut self,
        locals: &mut Locals,
        target: ExprId,
        by: BinaryOp,
        at: Span,
    ) -> Worked<Value> {
        let held = self.value(locals, target)?;
        let ty = self.types.used_as(target);
        let one = match ty {
            Type::Integer(_) => Value::Integer(1),
            Type::F32 => Value::F32(1.0),
            _ => Value::Number(1.0),
        };
        let given = self.operated(by, ty, held, one, ty, at)?;
        self.assign_place(locals, target, given.clone())?;
        Ok(given)
    }

    fn unary(
        &mut self,
        locals: &mut Locals,
        id: ExprId,
        op: UnaryOp,
        operand: ExprId,
    ) -> Worked<Value> {
        let span = self.tree.expr_span(id);
        match op {
            UnaryOp::Increment => self.stepped(locals, operand, BinaryOp::Add, span),
            UnaryOp::Decrement => self.stepped(locals, operand, BinaryOp::Subtract, span),
            UnaryOp::Not => match self.value(locals, operand)? {
                Value::Boolean(value) => Ok(Value::Boolean(!value)),
                _ => Err(Stopped::NotBuilt(span, "`!` on this value")),
            },
            UnaryOp::Plus => self.value(locals, operand),
            UnaryOp::BitNot => match (self.value(locals, operand)?, self.types.of(id)) {
                (Value::Integer(value), Type::Integer(of)) => {
                    Ok(Value::Integer(wrap_int(!value, of)))
                }
                _ => Err(Stopped::NotBuilt(span, "`~` on this value")),
            },
            UnaryOp::Negate => match (self.value(locals, operand)?, self.types.of(id)) {
                (Value::Number(value), _) => Ok(Value::Number(-value)),
                (Value::F32(value), _) => Ok(Value::F32(-value)),
                // `-128` is a literal of its own, which fits an `i8`.
                (Value::Integer(value), Type::Integer(of)) => fitting(-value, of, span),
                _ => Err(Stopped::NotBuilt(span, "`-` on this value")),
            },
            _ => Err(Stopped::NotBuilt(span, "this operator")),
        }
    }

    fn binary(
        &mut self,
        locals: &mut Locals,
        op: BinaryOp,
        left: ExprId,
        right: ExprId,
        at: Span,
    ) -> Worked<Value> {
        if let BinaryOp::And | BinaryOp::Or = op {
            return match (op, self.value(locals, left)?) {
                (BinaryOp::And, Value::Boolean(false)) => Ok(Value::Boolean(false)),
                (BinaryOp::Or, Value::Boolean(true)) => Ok(Value::Boolean(true)),
                (_, Value::Boolean(_)) => self.value(locals, right),
                _ => Err(Stopped::NotBuilt(at, "this condition")),
            };
        }
        if op == BinaryOp::NullishOr {
            return match self.value(locals, left)? {
                Value::Null => self.value(locals, right),
                present => Ok(present),
            };
        }
        let first = self.value(locals, left)?;
        let second = self.value(locals, right)?;
        let (ty, other) = (self.types.used_as(left), self.types.used_as(right));
        self.operated(op, ty, first, second, other, at)
    }

    fn operated(
        &self,
        op: BinaryOp,
        ty: Type,
        left: Value,
        right: Value,
        other: Type,
        at: Span,
    ) -> Worked<Value> {
        let not_built = Stopped::NotBuilt(at, "this operator on these values");
        match (op, left, right) {
            (BinaryOp::Equal, left, right) => Ok(Value::Boolean(left == right)),
            (BinaryOp::NotEqual, left, right) => Ok(Value::Boolean(left != right)),
            (BinaryOp::Add, Value::String(mut left), right) if ty == Type::String => {
                left.push_str(&self.text_of(&right, other, at)?);
                Ok(Value::String(left))
            }
            (op, Value::Number(left), Value::Number(right)) if ty == Type::Number => Ok(match op {
                BinaryOp::Add => Value::Number(left + right),
                BinaryOp::Subtract => Value::Number(left - right),
                BinaryOp::Multiply => Value::Number(left * right),
                BinaryOp::Divide => Value::Number(left / right),
                BinaryOp::Remainder => Value::Number(left % right),
                BinaryOp::Power => Value::Number(jolt_runtime::jolt_number_power(left, right)),
                BinaryOp::Less => Value::Boolean(left < right),
                BinaryOp::Greater => Value::Boolean(left > right),
                BinaryOp::LessEqual => Value::Boolean(left <= right),
                BinaryOp::GreaterEqual => Value::Boolean(left >= right),
                _ => return Err(not_built),
            }),
            (op, Value::F32(left), Value::F32(right)) if ty == Type::F32 => Ok(match op {
                BinaryOp::Add => Value::F32(left + right),
                BinaryOp::Subtract => Value::F32(left - right),
                BinaryOp::Multiply => Value::F32(left * right),
                BinaryOp::Divide => Value::F32(left / right),
                BinaryOp::Remainder => Value::F32(left % right),
                BinaryOp::Less => Value::Boolean(left < right),
                BinaryOp::Greater => Value::Boolean(left > right),
                BinaryOp::LessEqual => Value::Boolean(left <= right),
                BinaryOp::GreaterEqual => Value::Boolean(left >= right),
                _ => return Err(not_built),
            }),
            (op, Value::Integer(left), Value::Integer(right)) => {
                let Type::Integer(of) = ty else {
                    return Err(not_built);
                };
                match op {
                    BinaryOp::Add => fitting(left + right, of, at),
                    BinaryOp::Subtract => fitting(left - right, of, at),
                    BinaryOp::Multiply => fitting(left * right, of, at),
                    BinaryOp::Remainder => {
                        if right == 0 {
                            return Err(Stopped::Bug(at, "remainder by zero".to_owned()));
                        }
                        if of.is_signed() && left == of.min() && right == -1 {
                            return Ok(Value::Integer(0));
                        }
                        fitting(left % right, of, at)
                    }
                    BinaryOp::BitAnd => Ok(Value::Integer(wrap_int(left & right, of))),
                    BinaryOp::BitOr => Ok(Value::Integer(wrap_int(left | right, of))),
                    BinaryOp::BitXor => Ok(Value::Integer(wrap_int(left ^ right, of))),
                    BinaryOp::ShiftLeft => {
                        let shift = checked_shift(right, of, at)?;
                        Ok(Value::Integer(wrap_int(left.wrapping_shl(shift), of)))
                    }
                    BinaryOp::ShiftRight => {
                        let shift = checked_shift(right, of, at)?;
                        if of.is_signed() {
                            Ok(Value::Integer(wrap_int(left >> shift, of)))
                        } else {
                            let bits = (left as u64) >> shift;
                            Ok(Value::Integer(i128::from(bits)))
                        }
                    }
                    BinaryOp::ShiftRightUnsigned => {
                        let shift = checked_shift(right, of, at)?;
                        let mask = if of.bits() == 64 {
                            u64::MAX
                        } else {
                            (1u64 << of.bits()) - 1
                        };
                        let shifted = ((left as u64) & mask) >> shift;
                        Ok(Value::Integer(wrap_int(i128::from(shifted), of)))
                    }
                    BinaryOp::Less => Ok(Value::Boolean(left < right)),
                    BinaryOp::Greater => Ok(Value::Boolean(left > right)),
                    BinaryOp::LessEqual => Ok(Value::Boolean(left <= right)),
                    BinaryOp::GreaterEqual => Ok(Value::Boolean(left >= right)),
                    _ => Err(not_built),
                }
            }
            _ => Err(not_built),
        }
    }

    fn text_of(&self, value: &Value, ty: Type, at: Span) -> Worked<String> {
        match (value, ty) {
            (Value::String(text), _) => Ok(text.clone()),
            (Value::Number(value), Type::Number) => Ok(jolt_runtime::number_text(*value)),
            (Value::F32(value), Type::F32) => Ok(jolt_runtime::number_text(f64::from(*value))),
            (Value::Integer(value), _) => Ok(value.to_string()),
            (Value::Boolean(value), _) => Ok(value.to_string()),
            _ => Err(Stopped::NotBuilt(at, "joining this value to a string")),
        }
    }

    fn call(&mut self, function: FunctionId, args: Vec<Value>, at: Span) -> Worked<Option<Value>> {
        let written = self.tree.function(function);
        if written.is_async || !self.names.captures(function).is_empty() {
            return Err(Stopped::NotBuilt(at, "a call of this kind"));
        }
        if self.depth >= DEPTH {
            return Err(Stopped::Endless(at));
        }
        let mut locals = Locals::new();
        for (index, param) in written.params.iter().enumerate() {
            let variable = self.names.binding(param.pattern);
            let (Some(variable), Some(value)) = (variable, args.get(index)) else {
                return Err(Stopped::NotBuilt(at, "a call that leaves an argument out"));
            };
            locals.insert(variable, value.clone());
        }
        self.depth += 1;
        let returned = match written.body {
            FunctionBody::Block(body) => match self.stmt(&mut locals, body)? {
                Ends::Return(value) => value,
                _ => None,
            },
            FunctionBody::Expr(body) => Some(self.value(&mut locals, body)?),
            FunctionBody::None => return Err(Stopped::NotBuilt(at, "a call of this kind")),
        };
        self.depth -= 1;
        Ok(returned)
    }

    fn block(&mut self, locals: &mut Locals, body: &[StmtId]) -> Worked<Ends> {
        for &stmt in body {
            match self.stmt(locals, stmt)? {
                Ends::Normally => {}
                ends => return Ok(ends),
            }
        }
        Ok(Ends::Normally)
    }

    fn condition(&mut self, locals: &mut Locals, id: ExprId) -> Worked<bool> {
        match self.value(locals, id)? {
            Value::Boolean(value) => Ok(value),
            _ => Err(Stopped::NotBuilt(self.tree.expr_span(id), "this condition")),
        }
    }

    fn stmt(&mut self, locals: &mut Locals, id: StmtId) -> Worked<Ends> {
        let span = self.tree.stmt_span(id);
        self.step(span)?;
        match self.tree.stmt(id) {
            Stmt::Empty => Ok(Ends::Normally),
            Stmt::Expr(value) => {
                self.expr(locals, *value)?;
                Ok(Ends::Normally)
            }
            Stmt::Block(body) => self.block(locals, body),
            Stmt::Item(item) => {
                let ItemKind::Variable { declarators, .. } = &item.kind else {
                    return Err(Stopped::NotBuilt(span, "a declaration of this kind"));
                };
                for declarator in declarators {
                    let variable = self.names.binding(declarator.pattern);
                    let (Some(variable), Some(init)) = (variable, declarator.init) else {
                        return Err(Stopped::NotBuilt(span, "a declaration of this kind"));
                    };
                    let value = self.value(locals, init)?;
                    let (from, to) = (self.types.used_as(init), self.types.variable(variable));
                    let value = self.converted(value, from, to, span)?;
                    locals.insert(variable, value);
                }
                Ok(Ends::Normally)
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => match (self.condition(locals, *condition)?, otherwise) {
                (true, _) => self.stmt(locals, *then),
                (false, Some(otherwise)) => self.stmt(locals, *otherwise),
                (false, None) => Ok(Ends::Normally),
            },
            Stmt::While { condition, body } => {
                while self.condition(locals, *condition)? {
                    match self.stmt(locals, *body)? {
                        Ends::Break => break,
                        Ends::Return(value) => return Ok(Ends::Return(value)),
                        Ends::Normally | Ends::Continue => {}
                    }
                }
                Ok(Ends::Normally)
            }
            Stmt::DoWhile { body, condition } => {
                loop {
                    match self.stmt(locals, *body)? {
                        Ends::Break => break,
                        Ends::Return(value) => return Ok(Ends::Return(value)),
                        Ends::Normally | Ends::Continue => {}
                    }
                    if !self.condition(locals, *condition)? {
                        break;
                    }
                }
                Ok(Ends::Normally)
            }
            Stmt::For {
                init,
                condition,
                step,
                body,
            } => {
                if let Some(init) = init {
                    self.stmt(locals, *init)?;
                }
                loop {
                    if let Some(condition) = condition
                        && !self.condition(locals, *condition)?
                    {
                        break;
                    }
                    match self.stmt(locals, *body)? {
                        Ends::Break => break,
                        Ends::Return(value) => return Ok(Ends::Return(value)),
                        Ends::Normally | Ends::Continue => {}
                    }
                    if let Some(step) = step {
                        self.expr(locals, *step)?;
                    }
                }
                Ok(Ends::Normally)
            }
            Stmt::ForOf {
                is_await: false,
                pattern,
                iterable,
                body,
                ..
            } => {
                let Some(variable) = self.names.binding(*pattern) else {
                    return Err(Stopped::NotBuilt(span, "a pattern of this kind"));
                };
                let Value::Array(items) = self.value(locals, *iterable)? else {
                    return Err(Stopped::NotBuilt(span, "iterating over this value"));
                };
                for item in items {
                    locals.insert(variable, item);
                    match self.stmt(locals, *body)? {
                        Ends::Break => break,
                        Ends::Return(value) => return Ok(Ends::Return(value)),
                        Ends::Normally | Ends::Continue => {}
                    }
                }
                Ok(Ends::Normally)
            }
            Stmt::Switch { subject, cases } => {
                let subject_val = self.value(locals, *subject)?;
                let mut matched = None;
                let mut default_idx = None;
                for (idx, case) in cases.iter().enumerate() {
                    match case.test {
                        Some(test) => {
                            let test_val = self.value(locals, test)?;
                            if subject_val == test_val {
                                matched = Some(idx);
                                break;
                            }
                        }
                        None => default_idx = Some(idx),
                    }
                }
                let start = matched.or(default_idx);
                if let Some(start) = start {
                    for case in &cases[start..] {
                        match self.block(locals, &case.body)? {
                            Ends::Break => break,
                            Ends::Return(value) => return Ok(Ends::Return(value)),
                            Ends::Continue => return Ok(Ends::Continue),
                            Ends::Normally => {}
                        }
                    }
                }
                Ok(Ends::Normally)
            }
            Stmt::Return(value) => {
                let value = match value {
                    Some(value) => Some(self.value(locals, *value)?),
                    None => None,
                };
                Ok(Ends::Return(value))
            }
            Stmt::Break => Ok(Ends::Break),
            Stmt::Continue => Ok(Ends::Continue),
            _ => Err(Stopped::NotBuilt(span, "a statement of this kind")),
        }
    }
}

fn assign_steps(slot: &mut Value, steps: &[StepPath], given: Value, span: Span) -> Worked<()> {
    let Some((first, rest)) = steps.split_first() else {
        *slot = given;
        return Ok(());
    };
    match (slot, first) {
        (Value::Object(fields), StepPath::Field(sym)) => {
            let Some((_, field)) = fields.iter_mut().find(|(s, _)| s == sym) else {
                return Err(Stopped::NotBuilt(span, "assigning to this field"));
            };
            assign_steps(field, rest, given, span)
        }
        (Value::Array(items), StepPath::Index(idx, idx_span)) => {
            let len = items.len();
            let Some(item) = items.get_mut(*idx) else {
                return Err(Stopped::Bug(
                    *idx_span,
                    format!("index {idx} is out of range for length {len}"),
                ));
            };
            assign_steps(item, rest, given, span)
        }
        (Value::Object(fields), StepPath::Index(idx, idx_span)) => {
            let len = fields.len();
            let Some((_, field)) = fields.get_mut(*idx) else {
                return Err(Stopped::Bug(
                    *idx_span,
                    format!("index {idx} is out of range for length {len}"),
                ));
            };
            assign_steps(field, rest, given, span)
        }
        _ => Err(Stopped::NotBuilt(span, "assigning to this target")),
    }
}

fn as_index(value: &Value, span: Span) -> Worked<usize> {
    match value {
        Value::Integer(n) => usize::try_from(*n)
            .map_err(|_| Stopped::Bug(span, format!("index {n} is out of range"))),
        Value::Number(n) => {
            if !n.is_finite() || n.fract() != 0.0 || *n < 0.0 {
                return Err(Stopped::Bug(span, format!("index {n} is out of range")));
            }
            Ok(*n as usize)
        }
        _ => Err(Stopped::NotBuilt(span, "this index")),
    }
}

fn float_to_int(value: f64, to: Integer, at: Span) -> Worked<Value> {
    if !value.is_finite() {
        return Err(Stopped::Bug(
            at,
            format!("{value} does not fit {}", to.described()),
        ));
    }
    let truncated = value.trunc();
    if truncated < (to.min() as f64) || truncated > (to.max() as f64) {
        return Err(Stopped::Bug(
            at,
            format!("{truncated} does not fit {}", to.described()),
        ));
    }
    fitting(truncated as i128, to, at)
}

fn checked_shift(amount: i128, of: Integer, at: Span) -> Worked<u32> {
    let bits = i128::from(of.bits());
    if amount < 0 || amount >= bits {
        return Err(Stopped::Bug(
            at,
            format!("shift of {amount} is outside 0..{bits}"),
        ));
    }
    Ok(amount as u32)
}

fn wrap_int(value: i128, of: Integer) -> i128 {
    let bits = of.bits();
    let mask = if bits == 64 {
        u64::MAX as u128
    } else {
        (1u128 << bits) - 1
    };
    let low = (value as u128) & mask;
    if of.is_signed() {
        let sign = 1u128 << (bits - 1);
        if low & sign != 0 {
            (low as i128) - (1i128 << bits)
        } else {
            low as i128
        }
    } else {
        low as i128
    }
}

fn eval_checked_math(
    builtin: Builtin,
    op: &str,
    of: Integer,
    a: i128,
    b: i128,
    span: Span,
) -> Worked<Value> {
    let raw = match op {
        "add" => a + b,
        "sub" => a - b,
        "mul" => a * b,
        _ => return Err(Stopped::NotBuilt(span, "this math operation")),
    };
    match builtin {
        Builtin::Wrap => Ok(Value::Integer(wrap_int(raw, of))),
        Builtin::Clamp => Ok(Value::Integer(raw.clamp(of.min(), of.max()))),
        Builtin::Safe => {
            if (of.min()..=of.max()).contains(&raw) {
                Ok(Value::Integer(raw))
            } else {
                Ok(Value::Null)
            }
        }
        _ => Err(Stopped::NotBuilt(span, "this math operation")),
    }
}

fn fitting(value: i128, of: Integer, at: Span) -> Worked<Value> {
    if (of.min()..=of.max()).contains(&value) {
        Ok(Value::Integer(value))
    } else {
        let described = of.described();
        Err(Stopped::Bug(
            at,
            format!("{value} does not fit {described}"),
        ))
    }
}
