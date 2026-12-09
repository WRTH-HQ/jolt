//! The type of each expression.

use crate::diagnostic::{Diagnostic, Edit, ErrorName};
use crate::literal::{self, InvalidEscape};
use crate::names::{Definition, Global, VariableId};
use crate::source::Span;
use crate::syntax::{Argument, AssignOp, BinaryOp, Expr, ExprId, FunctionId, PostfixOp, UnaryOp};

use super::checker::{Body, Checker};
use super::ty::Type;

/// Where a condition is written, which decides the help its error gives.
#[derive(Debug, Clone, Copy)]
pub(super) enum Asked {
    /// The test of an `if`, a loop or `? :`.
    Test,
    /// The operand of `!`.
    Not,
    /// A side of `&&` or `||`.
    Logical(BinaryOp),
}

/// One side of an operator: where it is written and its type.
type Side = (Span, Type);

/// A call of a declared function.
struct Call {
    span: Span,
    callee_span: Span,
    function: FunctionId,
    /// Whether anything uses the value the call gives.
    used: bool,
}

impl Checker<'_> {
    /// The type of an expression whose value is used.
    pub(super) fn value(&mut self, body: &mut Body, id: ExprId) -> Type {
        let ty = self.expr(body, id);
        if ty != Type::Void {
            return ty;
        }
        self.diagnostics.push(Diagnostic::new(
            ErrorName::NoValue,
            "this call returns nothing, and a value is needed here".to_owned(),
            self.tree.expr_span(id),
            "gives no value".to_owned(),
        ));
        Type::Error
    }

    /// Checks that an expression has the type its place asks for. `because`
    /// gives the place that asks, and is called only for a message.
    pub(super) fn expect(
        &mut self,
        body: &mut Body,
        id: ExprId,
        expected: Type,
        because: impl FnOnce() -> (Span, String),
    ) {
        let found = self.value(body, id);
        if found.fits(expected) {
            return;
        }
        let (span, text) = because();
        let diagnostic = Diagnostic::new(
            ErrorName::TypeMismatch,
            format!(
                "expected {}, found {}",
                expected.described(),
                found.described()
            ),
            self.tree.expr_span(id),
            format!("this is {}", found.described()),
        );
        self.diagnostics.push(diagnostic.with_secondary(span, text));
    }

    /// Checks an expression that stands as a statement, so that nothing
    /// uses its value.
    pub(super) fn unused(&mut self, body: &mut Body, id: ExprId) {
        match self.tree.expr(id) {
            Expr::Call { .. } => {
                let ty = self.call(body, id, false);
                self.exprs.insert(id, ty);
            }
            _ => {
                self.expr(body, id);
            }
        }
    }

    // types #strings
    fn string(&mut self, span: Span, literal: &str) -> Type {
        let Err(InvalidEscape(range)) = literal::string(literal) else {
            return Type::String;
        };
        let escape = Span::new(
            span.start + range.start as u32,
            span.start + range.end as u32,
        );
        self.diagnostics.push(
            Diagnostic::new(
                ErrorName::InvalidEscape,
                "this escape stands for no character".to_owned(),
                escape,
                "not a character".to_owned(),
            )
            .with_help(
                "after `\\x` come two hex digits, and after `\\u` four, or any number inside \
                 `{}`; write `\\\\` for a `\\` itself"
                    .to_owned(),
            ),
        );
        Type::Error
    }

    /// The type of an expression. Only a call can give [`Type::Void`].
    pub(super) fn expr(&mut self, body: &mut Body, id: ExprId) -> Type {
        let ty = match self.tree.expr(id) {
            Expr::Call { .. } => self.call(body, id, true),
            _ => self.expr_type(body, id),
        };
        self.exprs.insert(id, ty);
        ty
    }

    fn expr_type(&mut self, body: &mut Body, id: ExprId) -> Type {
        let span = self.tree.expr_span(id);
        match self.tree.expr(id) {
            Expr::Error => Type::Error,
            Expr::Number(_) => Type::Number,
            Expr::String(symbol) => self.string(span, self.tree.text(*symbol)),
            Expr::Bool(_) => Type::Boolean,
            Expr::Name(_) => self.name(id),
            Expr::Unary { op, operand } => self.unary(body, span, *op, *operand),
            Expr::Postfix { op, operand } => match op {
                PostfixOp::Increment => self.step(*operand, "++"),
                PostfixOp::Decrement => self.step(*operand, "--"),
                PostfixOp::NonNull => self.unbuilt(span, "`!` after a value"),
            },
            Expr::Binary { op, left, right } => self.binary(body, span, *op, *left, *right),
            Expr::Assign { op, target, value } => self.assign(body, span, *op, *target, *value),
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.condition(body, *condition, Asked::Test);
                let then_ty = self.value(body, *then);
                let otherwise_ty = self.value(body, *otherwise);
                if !then_ty.fits(otherwise_ty) {
                    self.two_types(
                        "both results of `? :` have one type",
                        (self.tree.expr_span(*then), then_ty),
                        (self.tree.expr_span(*otherwise), otherwise_ty),
                    );
                }
                then_ty
            }
            Expr::Call { .. } => Type::Error,
            Expr::Null => self.unbuilt(span, "`null`"),
            Expr::This => self.unbuilt(span, "`this`"),
            Expr::Template { .. } => self.unbuilt(span, "template strings"),
            Expr::Array(_) => self.unbuilt(span, "arrays"),
            Expr::Object(_) => self.unbuilt(span, "objects"),
            Expr::Function(_) => self.unbuilt(span, "functions used as values"),
            Expr::As { .. } => self.unbuilt(span, "`as`"),
            Expr::Catch { .. } => self.unbuilt(span, "`catch`"),
            Expr::Member { name, .. } => self.unbuilt(name.span, "fields and methods"),
            Expr::Index { .. } => self.unbuilt(span, "indexing"),
            Expr::New { .. } => self.unbuilt(span, "`new`"),
        }
    }

    fn name(&mut self, id: ExprId) -> Type {
        let span = self.tree.expr_span(id);
        match self.names.definition(id) {
            Some(Definition::Variable(variable)) => self.variable_type(variable),
            Some(Definition::Function(_)) => self.unbuilt(span, "functions used as values"),
            Some(Definition::Global(Global::Console)) => {
                self.unbuilt(span, "`console` used as a value")
            }
            Some(Definition::Global(Global::Library)) => self.unbuilt(span, "the standard library"),
            // The declaration behind the name, or the name itself, has the
            // error.
            Some(Definition::Item(_)) | None => Type::Error,
        }
    }

    /// The type of a variable. A variable whose declaration was not checked
    /// already has an error.
    fn variable_type(&self, variable: VariableId) -> Type {
        self.variables
            .get(&variable)
            .copied()
            .unwrap_or(Type::Error)
    }

    fn unary(&mut self, body: &mut Body, span: Span, op: UnaryOp, operand: ExprId) -> Type {
        match op {
            UnaryOp::Not => {
                self.condition(body, operand, Asked::Not);
                Type::Boolean
            }
            UnaryOp::Negate | UnaryOp::Plus => {
                let text = if op == UnaryOp::Negate { "-" } else { "+" };
                let side = (self.tree.expr_span(operand), self.value(body, operand));
                if self.is_number(text, side) {
                    side.1
                } else {
                    Type::Error
                }
            }
            UnaryOp::BitNot => {
                let side = (self.tree.expr_span(operand), self.value(body, operand));
                self.bit_operator("~", &[side])
            }
            UnaryOp::Increment => self.step(operand, "++"),
            UnaryOp::Decrement => self.step(operand, "--"),
            UnaryOp::Typeof => self.unbuilt(span, "`typeof`"),
            UnaryOp::Await => self.unbuilt(span, "`await`"),
            UnaryOp::Try => self.unbuilt(span, "`try`"),
            UnaryOp::Unsafe => self.unbuilt(span, "`unsafe`"),
        }
    }

    fn binary(
        &mut self,
        body: &mut Body,
        span: Span,
        op: BinaryOp,
        left: ExprId,
        right: ExprId,
    ) -> Type {
        match op {
            BinaryOp::And | BinaryOp::Or => {
                self.condition(body, left, Asked::Logical(op));
                self.condition(body, right, Asked::Logical(op));
                return Type::Boolean;
            }
            BinaryOp::NullishOr => return self.unbuilt(span, "`??`"),
            BinaryOp::Instanceof => return self.unbuilt(span, "`instanceof`"),
            _ => {}
        }
        let left = (self.tree.expr_span(left), self.value(body, left));
        let right = (self.tree.expr_span(right), self.value(body, right));
        self.operator(span, op, left, right)
    }

    /// The type an operator gives for two sides that are already checked.
    // basics #operators
    fn operator(&mut self, span: Span, op: BinaryOp, left: Side, right: Side) -> Type {
        let both = (left.1, right.1);
        match op {
            BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Remainder
            | BinaryOp::Power => {
                let joins = matches!(
                    both,
                    (Type::String, Type::String | Type::Number) | (Type::Number, Type::String)
                );
                if op == BinaryOp::Add && joins {
                    return self.unbuilt(span, "joining strings with `+`");
                }
                let left_fits = self.is_number(op.text(), left);
                let right_fits = self.is_number(op.text(), right);
                if left_fits && right_fits && both == (Type::Number, Type::Number) {
                    Type::Number
                } else {
                    Type::Error
                }
            }
            BinaryOp::Less | BinaryOp::Greater | BinaryOp::LessEqual | BinaryOp::GreaterEqual => {
                if both == (Type::String, Type::String) {
                    self.unbuilt(span, "comparing strings by order");
                } else {
                    self.is_number(op.text(), left);
                    self.is_number(op.text(), right);
                }
                Type::Boolean
            }
            BinaryOp::Equal | BinaryOp::NotEqual => {
                if !left.1.fits(right.1) {
                    let rule = format!("`{}` compares two values of one type", op.text());
                    self.two_types(&rule, left, right);
                }
                Type::Boolean
            }
            BinaryOp::BitOr
            | BinaryOp::BitXor
            | BinaryOp::BitAnd
            | BinaryOp::ShiftLeft
            | BinaryOp::ShiftRight
            | BinaryOp::ShiftRightUnsigned => self.bit_operator(op.text(), &[left, right]),
            BinaryOp::And | BinaryOp::Or | BinaryOp::NullishOr | BinaryOp::Instanceof => {
                Type::Error
            }
        }
    }

    /// Whether one side of an arithmetic operator is a number, with an error
    /// when it is not.
    fn is_number(&mut self, op: &str, side: Side) -> bool {
        let (span, ty) = side;
        if ty.fits(Type::Number) {
            return true;
        }
        self.diagnostics.push(Diagnostic::new(
            ErrorName::InvalidOperand,
            format!("`{op}` works on numbers, and this is {}", ty.described()),
            span,
            format!("this is {}", ty.described()),
        ));
        false
    }

    fn bit_operator(&mut self, op: &str, sides: &[Side]) -> Type {
        let wrong = sides.iter().find(|(_, ty)| *ty != Type::Error);
        if let Some(&(span, ty)) = wrong {
            let diagnostic = Diagnostic::new(
                ErrorName::InvalidOperand,
                format!(
                    "`{op}` works on sized integers such as `u32`, and this is {}",
                    ty.described()
                ),
                span,
                format!("this is {}", ty.described()),
            );
            let help = "name the size the bits are in, as in `flags as u32`";
            self.diagnostics.push(diagnostic.with_help(help.to_owned()));
        }
        Type::Error
    }

    /// Reports two places that must have one type and do not.
    fn two_types(&mut self, rule: &str, first: Side, second: Side) {
        let (first_described, second_described) = (first.1.described(), second.1.described());
        let diagnostic = Diagnostic::new(
            ErrorName::TypeMismatch,
            format!("{rule}, and these are {first_described} and {second_described}"),
            second.0,
            format!("this is {second_described}"),
        );
        self.diagnostics
            .push(diagnostic.with_secondary(first.0, format!("this is {first_described}")));
    }

    // types #conditions
    pub(super) fn condition(&mut self, body: &mut Body, id: ExprId, asked: Asked) {
        let ty = self.value(body, id);
        if ty.fits(Type::Boolean) {
            return;
        }
        let span = self.tree.expr_span(id);
        let diagnostic = Diagnostic::new(
            ErrorName::NotACondition,
            format!("a condition is a `boolean`, and this is {}", ty.described()),
            span,
            format!("this is {}", ty.described()),
        );
        let empty = match ty {
            Type::Number => "0",
            Type::String => "\"\"",
            Type::Boolean | Type::Void | Type::Error => {
                self.diagnostics.push(diagnostic);
                return;
            }
        };
        let diagnostic = match asked {
            Asked::Test if self.binds_tighter_than_comparison(id) => {
                let edit = Edit {
                    span: Span::new(span.end, span.end),
                    replacement: format!(" !== {empty}"),
                };
                diagnostic.with_fix(format!("compare it with `{empty}`"), vec![edit])
            }
            Asked::Test => diagnostic.with_help(format!("compare it with `{empty}`")),
            Asked::Not => {
                diagnostic.with_help(format!("write `=== {empty}` after it in place of the `!`"))
            }
            Asked::Logical(BinaryOp::Or) => diagnostic.with_help(
                "use `??` to fall back from `null`, or compare each side with a value".to_owned(),
            ),
            Asked::Logical(_) => {
                diagnostic.with_help(format!("compare each side, as in `count !== {empty}`"))
            }
        };
        self.diagnostics.push(diagnostic);
    }

    /// Whether ` !== 0` can be written straight after the expression.
    fn binds_tighter_than_comparison(&self, id: ExprId) -> bool {
        matches!(
            self.tree.expr(id),
            Expr::Name(_) | Expr::Member { .. } | Expr::Index { .. } | Expr::Call { .. }
        )
    }

    fn assign(
        &mut self,
        body: &mut Body,
        span: Span,
        op: AssignOp,
        target: ExprId,
        value: ExprId,
    ) -> Type {
        let (target_ty, variable) = self.assign_target(target);
        let target_side = (self.tree.expr_span(target), target_ty);
        match op {
            AssignOp::Assign => {
                let names = self.names;
                let tree = self.tree;
                self.expect(body, value, target_ty, || {
                    let name = variable.map(|variable| names.variable(variable).name);
                    match name {
                        Some(name) => {
                            let text = tree.text(name.symbol);
                            (name.span, format!("`{text}` is {}", target_ty.described()))
                        }
                        None => (target_side.0, format!("this is {}", target_ty.described())),
                    }
                });
            }
            AssignOp::Binary(BinaryOp::NullishOr) => {
                self.unbuilt(span, "`??=`");
            }
            AssignOp::Binary(op @ (BinaryOp::And | BinaryOp::Or)) => {
                self.condition(body, target, Asked::Logical(op));
                self.condition(body, value, Asked::Logical(op));
            }
            AssignOp::Binary(op) => {
                let value_side = (self.tree.expr_span(value), self.value(body, value));
                self.operator(span, op, target_side, value_side);
            }
        }
        target_ty
    }

    /// The type of what an assignment changes, and the variable when it is
    /// one.
    // basics #variables
    fn assign_target(&mut self, target: ExprId) -> (Type, Option<VariableId>) {
        let span = self.tree.expr_span(target);
        let not_assignable = |what: String| {
            Diagnostic::new(
                ErrorName::NotAssignable,
                format!("{what} cannot be assigned"),
                span,
                "only a variable can be given a new value".to_owned(),
            )
        };
        let diagnostic = match self.tree.expr(target) {
            Expr::Name(symbol) => {
                let text = self.tree.text(*symbol);
                match self.names.definition(target) {
                    Some(Definition::Variable(variable)) => {
                        let declared = self.names.variable(variable);
                        if declared.is_const {
                            self.diagnostics.push(
                                Diagnostic::new(
                                    ErrorName::AssignToConst,
                                    format!(
                                        "`{text}` is a constant and cannot be given a new value"
                                    ),
                                    span,
                                    "changed here".to_owned(),
                                )
                                .with_secondary(
                                    declared.name.span,
                                    "declared with `const`".to_owned(),
                                )
                                .with_help(format!(
                                    "declare `{text}` with `let` if its value has to change"
                                )),
                            );
                        }
                        return (self.variable_type(variable), Some(variable));
                    }
                    Some(Definition::Function(_)) => {
                        not_assignable(format!("the function `{text}`"))
                    }
                    Some(Definition::Global(_)) => not_assignable(format!("`{text}`")),
                    Some(Definition::Item(_)) | None => return (Type::Error, None),
                }
            }
            Expr::Member { .. } | Expr::Index { .. } => {
                return (self.unbuilt(span, "assigning to fields and elements"), None);
            }
            Expr::Error => return (Type::Error, None),
            _ => not_assignable("this".to_owned()),
        };
        self.diagnostics.push(diagnostic);
        (Type::Error, None)
    }

    /// `++` and `--`, before or after a variable.
    fn step(&mut self, operand: ExprId, op: &str) -> Type {
        let (ty, _) = self.assign_target(operand);
        if self.is_number(op, (self.tree.expr_span(operand), ty)) {
            ty
        } else {
            Type::Error
        }
    }

    /// The type a call gives. `used` is whether anything uses that value.
    fn call(&mut self, body: &mut Body, id: ExprId, used: bool) -> Type {
        let span = self.tree.expr_span(id);
        let Expr::Call {
            callee,
            type_args,
            args,
            optional,
        } = self.tree.expr(id)
        else {
            return Type::Error;
        };
        if *optional {
            return self.unbuilt(span, "`?.`");
        }
        if let Some(&first) = type_args.first() {
            return self.unbuilt(self.tree.type_span(first), "type arguments");
        }
        let callee = *callee;
        let callee_span = self.tree.expr_span(callee);
        match self.tree.expr(callee) {
            Expr::Name(symbol) => {
                let text = self.tree.text(*symbol);
                match self.names.definition(callee) {
                    Some(Definition::Function(function)) => {
                        let call = Call {
                            span,
                            callee_span,
                            function,
                            used,
                        };
                        self.call_function(body, call, args)
                    }
                    Some(Definition::Variable(variable)) => {
                        let ty = self.variable_type(variable);
                        if ty != Type::Error {
                            self.not_a_function(callee_span, text, ty.described());
                        }
                        Type::Error
                    }
                    Some(Definition::Global(Global::Console)) => {
                        self.diagnostics.push(
                            Diagnostic::new(
                                ErrorName::NotAFunction,
                                "`console` is not a function".to_owned(),
                                callee_span,
                                "called here".to_owned(),
                            )
                            .with_help("to print a line, call `console.log`".to_owned()),
                        );
                        Type::Error
                    }
                    Some(Definition::Global(Global::Library)) => {
                        self.unbuilt(callee_span, "the standard library")
                    }
                    Some(Definition::Item(_)) | None => Type::Error,
                }
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } if self.names.definition(*object) == Some(Definition::Global(Global::Console)) => {
                match self.tree.text(name.symbol) {
                    "log" => self.console_log(body, args),
                    member @ ("debug" | "error" | "info" | "warn") => {
                        self.unbuilt(name.span, &format!("`console.{member}`"))
                    }
                    member => {
                        self.diagnostics.push(Diagnostic::new(
                            ErrorName::UnknownMember,
                            format!("`console` has no `{member}`"),
                            name.span,
                            "not a part of `console`".to_owned(),
                        ));
                        Type::Error
                    }
                }
            }
            Expr::Member { name, .. } => self.unbuilt(name.span, "fields and methods"),
            Expr::Error => Type::Error,
            _ => self.unbuilt(callee_span, "calling a value that is not a named function"),
        }
    }

    fn not_a_function(&mut self, span: Span, text: &str, described: &str) {
        self.diagnostics.push(Diagnostic::new(
            ErrorName::NotAFunction,
            format!("`{text}` is {described}, not a function"),
            span,
            "called here".to_owned(),
        ));
    }

    // basics #functions
    fn call_function(&mut self, body: &mut Body, call: Call, args: &[Argument]) -> Type {
        let Call {
            span,
            callee_span,
            function,
            used,
        } = call;
        let tree = self.tree;
        let name = self.function_name(function).to_owned();
        let Some(params) = self.signature(function).params.clone() else {
            return Type::Error;
        };
        if let Some(spread) = args.iter().find(|argument| argument.spread) {
            return self.unbuilt(
                tree.expr_span(spread.value),
                "arguments spread from an array",
            );
        }

        let written = &tree.function(function).params;
        for (index, argument) in args.iter().enumerate() {
            let (Some(&expected), Some(param)) = (params.get(index), written.get(index)) else {
                self.value(body, argument.value);
                continue;
            };
            self.expect(body, argument.value, expected, || {
                let span = param
                    .ty
                    .map_or(tree.pattern_span(param.pattern), |ty| tree.type_span(ty));
                (
                    span,
                    format!("`{name}` takes {} here", expected.described()),
                )
            });
        }
        if args.len() != params.len() {
            self.wrong_argument_count(span, function, args, params.len());
        }

        match self.result(function) {
            Some(result) => result,
            None if !used => Type::Error,
            None => {
                self.diagnostics.push(
                    Diagnostic::new(
                        ErrorName::ResultTypeNeeded,
                        format!("the result type of `{name}` is not known yet"),
                        callee_span,
                        "this call is part of the code that decides it".to_owned(),
                    )
                    .with_secondary(
                        self.function_span(function),
                        "no result type is written here".to_owned(),
                    )
                    .with_help(format!(
                        "write the result type of `{name}`, as in `function {name}(...): number`"
                    )),
                );
                Type::Error
            }
        }
    }

    fn wrong_argument_count(
        &mut self,
        span: Span,
        function: FunctionId,
        args: &[Argument],
        wanted: usize,
    ) {
        let name = self.function_name(function);
        let (place, label) = match args.get(wanted) {
            Some(extra) => {
                let last = args.last().unwrap_or(extra);
                let extras = self
                    .tree
                    .expr_span(extra.value)
                    .to(self.tree.expr_span(last.value));
                let these = if args.len() - wanted == 1 {
                    "this"
                } else {
                    "these"
                };
                (extras, format!("`{name}` does not take {these}"))
            }
            None => {
                let missing = wanted - args.len();
                let close = Span::new(span.end.saturating_sub(1), span.end);
                (
                    close,
                    format!(
                        "{} missing",
                        counted(missing, "argument is", "arguments are")
                    ),
                )
            }
        };
        let diagnostic = Diagnostic::new(
            ErrorName::WrongArgumentCount,
            format!(
                "`{name}` takes {}, and {} given",
                counted(wanted, "argument", "arguments"),
                counted(args.len(), "is", "are")
            ),
            place,
            label,
        );
        let declared = format!(
            "`{name}` is declared with {}",
            counted(wanted, "parameter", "parameters")
        );
        self.diagnostics
            .push(diagnostic.with_secondary(self.function_span(function), declared));
    }

    fn console_log(&mut self, body: &mut Body, args: &[Argument]) -> Type {
        for argument in args {
            if argument.spread {
                let span = self.tree.expr_span(argument.value);
                self.unbuilt(span, "arguments spread from an array");
            } else {
                self.value(body, argument.value);
            }
        }
        Type::Void
    }
}

/// A count with the word that fits it: "1 argument", "2 arguments".
fn counted(count: usize, one: &str, many: &str) -> String {
    let word = if count == 1 { one } else { many };
    format!("{count} {word}")
}
