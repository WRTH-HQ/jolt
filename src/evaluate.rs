//! The value of each module-level constant, worked out while compiling:
//! the constant's own code and the functions it calls are run here, the
//! way the compiled program would run them.
// projects #modules

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::library;
use crate::literal;
use crate::names::{Definition, Names, VariableId};
use crate::source::Span;
use crate::syntax::{
    AssignOp, BinaryOp, Expr, ExprId, FunctionBody, FunctionId, ItemKind, Pattern, PostfixOp, Stmt,
    StmtId, Tree, UnaryOp, VariableKind,
};
use crate::types::{Integer, Type, Types};

/// A value that is known while compiling.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    /// A value of an integer type, which the constant's type names.
    Integer(i128),
    Boolean(bool),
    String(String),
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

/// How many steps a value may take to work out, and how many calls may
/// be inside one another: past either, the code is taken not to end.
const STEPS: u32 = 10_000_000;
const DEPTH: u32 = 200;

/// Why a value was not worked out.
enum Stopped {
    /// The code uses something this does not run yet.
    NotBuilt(Span, &'static str),
    /// The program would stop there with a bug.
    Bug(Span, String),
    /// The code is still running there after more steps than a value
    /// may take.
    Endless(Span),
}

/// How a statement ends.
enum Ends {
    Normally,
    Break,
    Continue,
    Return(Option<Value>),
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
    for &stmt in tree.root() {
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

    /// The value of `id` as the type it is used as.
    fn value(&mut self, locals: &mut Locals, id: ExprId) -> Worked<Value> {
        let value = self.expr(locals, id)?;
        let (from, to) = (self.types.of(id), self.types.used_as(id));
        self.converted(value, from, to, self.tree.expr_span(id))
    }

    /// `value`, a `from`, as a `to`.
    fn converted(&self, value: Value, from: Type, to: Type, at: Span) -> Worked<Value> {
        match (value, from, to) {
            (value, from, to) if from == to => Ok(value),
            (Value::Integer(value), Type::Integer(_), Type::Number) => {
                Ok(Value::Number(value as f64))
            }
            (Value::Integer(value), _, Type::Integer(to)) => fitting(value, to, at),
            (value @ (Value::Null | Value::String(_) | Value::Boolean(_)), ..) => Ok(value),
            (value @ Value::Number(_), _, Type::Number) => Ok(value),
            _ => Err(Stopped::NotBuilt(at, "this conversion")),
        }
    }

    fn expr(&mut self, locals: &mut Locals, id: ExprId) -> Worked<Value> {
        let span = self.tree.expr_span(id);
        self.step(span)?;
        match self.tree.expr(id) {
            Expr::Number(symbol) => match (self.types.of(id), self.types.literal(id)) {
                (Type::Integer(_), Some(value)) => Ok(Value::Integer(value)),
                (_, Some(value)) => Ok(Value::Number(value as f64)),
                _ => Ok(Value::Number(literal::number(self.tree.text(*symbol)))),
            },
            Expr::Bool(value) => Ok(Value::Boolean(*value)),
            Expr::Null => Ok(Value::Null),
            Expr::String(symbol) if self.types.of(id) == Type::String => {
                let text = literal::string(self.tree.text(*symbol));
                Ok(Value::String(
                    text.expect("the checker reports a wrong escape"),
                ))
            }
            // types #numbers
            Expr::Name(name) if library::value(self.tree.text(*name)).is_some() => {
                let number = library::value(self.tree.text(*name));
                Ok(Value::Number(number.expect("the arm is for a number")))
            }
            Expr::Member { .. } if self.names.library_member(self.tree, id).is_some() => {
                let member = self.names.library_member(self.tree, id);
                let (object, name) = member.expect("the arm is for a part of the library");
                let number = library::member(object, self.tree.text(name.symbol));
                number
                    .map(Value::Number)
                    .ok_or(Stopped::NotBuilt(span, "this name"))
            }
            Expr::Name(_) => {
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
            Expr::Unary { op, operand } => self.unary(locals, id, *op, *operand),
            Expr::Postfix { op, operand } => {
                let by = match op {
                    PostfixOp::Increment => BinaryOp::Add,
                    PostfixOp::Decrement => BinaryOp::Subtract,
                    PostfixOp::NonNull => return self.value(locals, *operand),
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
                let variable = self.local(locals, *target)?;
                locals.insert(variable, given.clone());
                Ok(given)
            }
            Expr::Call { callee, args, .. } => {
                let found = self.types.methods_called().get(callee).copied();
                let named = match self.names.definition(*callee) {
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
            _ => Err(Stopped::NotBuilt(span, "this kind of value")),
        }
    }

    /// The variable that `target` names, which the function being run
    /// declares.
    fn local(&self, locals: &Locals, target: ExprId) -> Worked<VariableId> {
        let span = self.tree.expr_span(target);
        match self.names.definition(target) {
            Some(Definition::Variable(variable)) if locals.contains_key(&variable) => Ok(variable),
            _ => Err(Stopped::NotBuilt(
                span,
                "a new value for anything but a variable",
            )),
        }
    }

    /// Gives the variable `target` its value one up or one down.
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
            _ => Value::Number(1.0),
        };
        let given = self.operated(by, ty, held, one, ty, at)?;
        let variable = self.local(locals, target)?;
        locals.insert(variable, given.clone());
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
            UnaryOp::Negate => match (self.value(locals, operand)?, self.types.of(id)) {
                (Value::Number(value), _) => Ok(Value::Number(-value)),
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
        let first = self.value(locals, left)?;
        let second = self.value(locals, right)?;
        let (ty, other) = (self.types.used_as(left), self.types.used_as(right));
        self.operated(op, ty, first, second, other, at)
    }

    /// What `op` gives for `left`, a `ty`, and `right`, an `other`.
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
            (op, Value::Integer(left), Value::Integer(right)) => {
                let Type::Integer(of) = ty else {
                    return Err(not_built);
                };
                match op {
                    BinaryOp::Add => fitting(left + right, of, at),
                    BinaryOp::Subtract => fitting(left - right, of, at),
                    BinaryOp::Multiply => fitting(left * right, of, at),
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

    /// `value`, a `ty`, as the text a program joins to a string.
    fn text_of(&self, value: &Value, ty: Type, at: Span) -> Worked<String> {
        match (value, ty) {
            (Value::String(text), _) => Ok(text.clone()),
            (Value::Number(value), Type::Number) => Ok(jolt_runtime::number_text(*value)),
            (Value::Integer(value), _) => Ok(value.to_string()),
            (Value::Boolean(value), _) => Ok(value.to_string()),
            _ => Err(Stopped::NotBuilt(at, "joining this value to a string")),
        }
    }

    /// What a call of `function` with `args` returns.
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

/// `value` as a value of the integer type `of`, when it fits.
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
