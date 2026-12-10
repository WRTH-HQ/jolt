//! Expressions, with the brackets that the shape of the tree calls for.

use super::doc::{self, Doc};
use super::formatter::Formatter;
use crate::source::Span;
use crate::syntax::{
    Argument, AssignOp, BinaryOp, CatchHandler, Expr, ExprId, FunctionBody, FunctionKind, Placed,
    PostfixOp, Property, UnaryOp,
};

const ASSIGNMENT: u8 = 0;
const CONDITIONAL: u8 = 1;
const AS: u8 = 1 + BinaryOp::COMPARISON;
const CATCH: u8 = 14;
const UNARY: u8 = 15;
const POSTFIX: u8 = 16;
const CALL: u8 = 17;
const PRIMARY: u8 = 18;

/// The fewest calls in a chain like `a.b().c().d()` for it to be laid out
/// with one call per line when it does not fit on one.
const CALLS_TO_BREAK_CHAIN: usize = 3;

fn binary_level(op: BinaryOp) -> u8 {
    1 + op.precedence()
}

/// Whether `a op b op c` is written without brackets for `(a op b) op c`.
fn chains(op: BinaryOp) -> bool {
    op != BinaryOp::Power && op.precedence() != BinaryOp::COMPARISON
}

struct ChainLink {
    /// Whether the link starts with `.name`.
    starts_at_member: bool,
    has_call: bool,
    parts: Vec<Doc>,
}

impl<'s> Formatter<'s> {
    pub(super) fn expr(&mut self, id: ExprId) -> Doc {
        self.expr_at(id, ASSIGNMENT)
    }

    /// Lays out an expression that stands where only expressions of `level`
    /// and above are read without brackets.
    fn expr_at(&mut self, id: ExprId, level: u8) -> Doc {
        if self.level(id) < level {
            self.in_brackets(id)
        } else {
            self.expr_bare(id)
        }
    }

    pub(super) fn in_brackets(&mut self, id: ExprId) -> Doc {
        let inner = self.expr_bare(id);
        self.ends_with_type = false;
        doc::concat(vec![doc::text("("), inner, doc::text(")")])
    }

    /// How tightly the outermost operator of the expression binds. An
    /// expression that takes in everything to its right, like an arrow
    /// function, is at the lowest level.
    fn level(&self, id: ExprId) -> u8 {
        let tree = self.tree;
        match tree.expr(id) {
            Expr::Assign { .. } => ASSIGNMENT,
            Expr::Function(function) => match tree.function(*function).kind {
                FunctionKind::Arrow => ASSIGNMENT,
                _ => PRIMARY,
            },
            Expr::Catch {
                handler: CatchHandler::Arrow(function),
                ..
            } => match tree.function(*function).body {
                FunctionBody::Expr(_) => ASSIGNMENT,
                _ => CATCH,
            },
            Expr::Conditional { .. } => CONDITIONAL,
            Expr::Binary { op, .. } => binary_level(*op),
            Expr::As { .. } => AS,
            Expr::Catch { .. } => CATCH,
            Expr::Unary { .. } => UNARY,
            Expr::Postfix {
                op: PostfixOp::NonNull,
                ..
            } => CALL,
            Expr::Postfix { .. } => POSTFIX,
            Expr::Member { .. } | Expr::Index { .. } | Expr::Call { .. } | Expr::New { .. } => CALL,
            _ => PRIMARY,
        }
    }

    /// The expression that the first token of `id` belongs to.
    fn leftmost(&self, mut id: ExprId) -> &'s Expr {
        let tree = self.tree;
        loop {
            id = match tree.expr(id) {
                Expr::Binary { left, .. } => *left,
                Expr::Assign { target, .. } => *target,
                Expr::Conditional { condition, .. } => *condition,
                Expr::As { value, .. } => *value,
                Expr::Catch { call, .. } => *call,
                Expr::Member { object, .. } | Expr::Index { object, .. } => *object,
                Expr::Call { callee, .. } => *callee,
                Expr::Postfix { operand, .. } => *operand,
                expr => return expr,
            };
        }
    }

    /// Whether the expression starts with `{`, which is read as a block
    /// where a statement or a function body can start.
    pub(super) fn starts_with_brace(&self, id: ExprId) -> bool {
        matches!(self.leftmost(id), Expr::Object(_))
    }

    /// An expression that is a statement. One that starts like a block or a
    /// declaration is put in brackets.
    pub(super) fn statement_expr(&mut self, id: ExprId) -> Doc {
        let read_as_statement = match self.leftmost(id) {
            Expr::Object(_) => true,
            Expr::Function(function) => self.tree.function(*function).kind != FunctionKind::Arrow,
            _ => false,
        };
        if read_as_statement {
            self.in_brackets(id)
        } else {
            self.expr(id)
        }
    }

    /// The value after an `=`, with the space in front of it. A row of
    /// binary operators that does not fit moves to the next line whole.
    pub(super) fn assigned(&mut self, id: ExprId) -> Doc {
        match self.tree.expr(id) {
            Expr::Binary { .. } => {
                let value = self.binary(id, false);
                doc::group(doc::indent(doc::concat(vec![Doc::Line, value])))
            }
            _ => doc::concat(vec![doc::text(" "), self.expr(id)]),
        }
    }

    /// The condition of an `if` or a loop, with its brackets.
    pub(super) fn condition(&mut self, id: ExprId) -> Doc {
        let inner = match self.tree.expr(id) {
            Expr::Binary { .. } => self.binary(id, false),
            _ => self.expr(id),
        };
        doc::bracketed("(", vec![inner], ")", false)
    }

    fn expr_bare(&mut self, id: ExprId) -> Doc {
        let tree = self.tree;
        let span = tree.expr_span(id);
        let expr = tree.expr(id);
        let doc = match expr {
            Expr::Error => doc::text(""),
            Expr::Name(symbol) | Expr::Number(symbol) | Expr::String(symbol) => {
                self.symbol(*symbol)
            }
            Expr::This => doc::text("this"),
            Expr::Null => doc::text("null"),
            Expr::Bool(value) => doc::text(if *value { "true" } else { "false" }),
            Expr::Template { .. } => {
                self.skip_comments_in(span);
                doc::text(self.source.slice(span))
            }
            Expr::Array(elements) => {
                let inside = self.arguments(elements, Span::new(span.start + 1, span.end - 1));
                doc::bracketed("[", inside, "]", false)
            }
            Expr::Object(properties) => self.object(properties, span),
            Expr::Function(function) => {
                self.function_expression(tree.function(*function), span.start)
            }
            Expr::Unary { op, operand } => self.unary(*op, *operand),
            Expr::Postfix {
                op: PostfixOp::NonNull,
                ..
            }
            | Expr::Member { .. }
            | Expr::Index { .. }
            | Expr::Call { .. } => self.chain(id),
            Expr::Postfix { op, operand } => {
                let operand = self.expr_at(*operand, CALL);
                let op = if *op == PostfixOp::Increment {
                    "++"
                } else {
                    "--"
                };
                doc::concat(vec![operand, doc::text(op)])
            }
            Expr::Binary { .. } => self.binary(id, true),
            Expr::Assign { op, target, value } => {
                let op = match op {
                    AssignOp::Assign => " =".to_owned(),
                    AssignOp::Binary(op) => format!(" {}=", op.text()),
                };
                let target = self.expr_at(*target, CONDITIONAL + 1);
                let value = self.assigned(*value);
                doc::concat(vec![target, doc::text(&op), value])
            }
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                let condition = self.expr_at(*condition, CONDITIONAL + 1);
                let then = self.expr(*then);
                let otherwise = self.expr(*otherwise);
                let branches = vec![
                    Doc::Line,
                    doc::text("? "),
                    then,
                    Doc::Line,
                    doc::text(": "),
                    otherwise,
                ];
                doc::group(doc::concat(vec![
                    condition,
                    doc::indent(doc::concat(branches)),
                ]))
            }
            Expr::As { value, ty } => {
                let level = match tree.expr(*value) {
                    Expr::As { .. } => AS,
                    _ => CATCH,
                };
                let value = self.expr_at(*value, level);
                let ty = self.type_after_as(*ty);
                doc::concat(vec![value, doc::text(" as "), ty])
            }
            Expr::Catch { call, handler } => self.catch(*call, handler),
            Expr::New {
                callee,
                type_args,
                args,
            } => {
                let mut parts = vec![doc::text("new "), self.new_callee(*callee)];
                let mut lower = tree.expr_span(*callee).end;
                if let Some(&last) = type_args.last() {
                    parts.push(self.type_args(type_args));
                    lower = tree.type_span(last).end;
                }
                let open = self.find(lower, '(');
                parts.push(if open < span.end {
                    self.call_arguments(args, Span::new(open + 1, span.end - 1))
                } else {
                    doc::text("()")
                });
                doc::concat(parts)
            }
        };

        let ends_with_last_operand = match expr {
            Expr::Binary { .. }
            | Expr::Assign { .. }
            | Expr::Conditional { .. }
            | Expr::Unary { .. }
            | Expr::Catch {
                handler: CatchHandler::Fallback(_),
                ..
            } => true,
            Expr::Function(function)
            | Expr::Catch {
                handler: CatchHandler::Arrow(function),
                ..
            } => {
                let function = tree.function(*function);
                function.kind == FunctionKind::Arrow
                    && matches!(function.body, FunctionBody::Expr(_))
            }
            _ => false,
        };
        if matches!(expr, Expr::As { .. }) {
            self.ends_with_type = true;
        } else if !ends_with_last_operand {
            self.ends_with_type = false;
        }
        doc
    }

    /// `a + b + c`: operators of one precedence in a row, which break
    /// together. `indented` moves the lines after the first to the right.
    fn binary(&mut self, id: ExprId, indented: bool) -> Doc {
        let tree = self.tree;
        let mut rights = Vec::new();
        let mut first = id;
        let mut top = None;
        while let Expr::Binary { op, left, right } = tree.expr(first) {
            let continues = match top {
                None => true,
                Some(top) => chains(top) && op.precedence() == BinaryOp::precedence(top),
            };
            if !continues {
                break;
            }
            top.get_or_insert(*op);
            rights.push((*op, *right));
            first = *left;
        }
        let Some(top) = top else {
            return self.expr_bare(id);
        };
        let level = binary_level(top);
        let (left_level, right_level) = match top {
            BinaryOp::Power => (level + 1, level),
            _ if chains(top) => (level, level + 1),
            _ => (level + 1, level + 1),
        };
        // `(-a) ** b` and `(a && b) || c` read the same without their
        // brackets, and are easy to misread.
        let unary_base = top == BinaryOp::Power && matches!(tree.expr(first), Expr::Unary { .. });
        let and_in_or = |operand: ExprId| {
            let is_and = matches!(
                tree.expr(operand),
                Expr::Binary {
                    op: BinaryOp::And,
                    ..
                }
            );
            top == BinaryOp::Or && is_and
        };
        let mut operand = if unary_base || and_in_or(first) {
            self.in_brackets(first)
        } else {
            self.expr_at(first, left_level)
        };

        let mut head = None;
        let mut tail = Vec::new();
        for (op, right) in rights.into_iter().rev() {
            if self.ends_with_type && matches!(op, BinaryOp::BitOr | BinaryOp::Less) {
                operand = doc::concat(vec![doc::text("("), operand, doc::text(")")]);
            }
            match head {
                None => head = Some(operand),
                Some(_) => tail.push(operand),
            }
            tail.extend([doc::text(&format!(" {}", op.text())), Doc::Line]);
            operand = if and_in_or(right) {
                self.in_brackets(right)
            } else {
                self.expr_at(right, right_level)
            };
        }
        tail.push(operand);
        let tail = doc::concat(tail);
        let tail = if indented { doc::indent(tail) } else { tail };
        doc::group(doc::concat(head.into_iter().chain([tail]).collect()))
    }

    fn unary(&mut self, op: UnaryOp, operand: ExprId) -> Doc {
        let text = match op {
            UnaryOp::Not => "!",
            UnaryOp::Negate => "-",
            UnaryOp::Plus => "+",
            UnaryOp::BitNot => "~",
            UnaryOp::Typeof => "typeof ",
            UnaryOp::Increment => "++",
            UnaryOp::Decrement => "--",
            UnaryOp::Await => "await ",
            UnaryOp::Try => "try ",
            UnaryOp::Unsafe => "unsafe ",
            UnaryOp::Mut => "mut ",
        };
        let runs_together = match (op, self.tree.expr(operand)) {
            (
                UnaryOp::Negate,
                Expr::Unary {
                    op: UnaryOp::Negate | UnaryOp::Decrement,
                    ..
                },
            )
            | (
                UnaryOp::Plus,
                Expr::Unary {
                    op: UnaryOp::Plus | UnaryOp::Increment,
                    ..
                },
            ) => true,
            (UnaryOp::Unsafe, _) => self.starts_with_brace(operand),
            _ => false,
        };
        let operand = if runs_together {
            self.in_brackets(operand)
        } else {
            self.expr_at(operand, UNARY)
        };
        doc::concat(vec![doc::text(text), operand])
    }

    fn catch(&mut self, call: ExprId, handler: &'s CatchHandler) -> Doc {
        let tree = self.tree;
        let mut parts = vec![self.expr_at(call, CATCH), doc::text(" catch ")];
        match handler {
            CatchHandler::Fallback(fallback) => {
                parts.push(if self.starts_with_brace(*fallback) {
                    self.in_brackets(*fallback)
                } else {
                    self.expr_at(*fallback, UNARY)
                });
            }
            CatchHandler::Block { binding, body } => {
                if let Some(binding) = binding {
                    parts.extend([doc::text("("), self.name(*binding), doc::text(") ")]);
                }
                parts.push(self.statement(*body));
            }
            CatchHandler::Arrow(function) => {
                parts.push(self.arrow(tree.function(*function), tree.expr_span(call).end));
            }
        }
        doc::concat(parts)
    }

    /// What `new` is applied to: a dotted name, or anything else in
    /// brackets.
    fn new_callee(&mut self, id: ExprId) -> Doc {
        match self.tree.expr(id) {
            Expr::Name(_) | Expr::This => self.expr_bare(id),
            Expr::Member {
                object,
                name,
                optional: false,
            } => {
                let object = self.new_callee(*object);
                doc::concat(vec![object, doc::text("."), self.name(*name)])
            }
            _ => self.in_brackets(id),
        }
    }

    /// `base.name(args)[index]!`: everything that follows one name or
    /// literal.
    fn chain(&mut self, id: ExprId) -> Doc {
        let tree = self.tree;
        let mut nodes = Vec::new();
        let mut base = id;
        loop {
            let inner = match tree.expr(base) {
                Expr::Member { object, .. } | Expr::Index { object, .. } => *object,
                Expr::Call { callee, .. } => *callee,
                Expr::Postfix {
                    op: PostfixOp::NonNull,
                    operand,
                } => *operand,
                _ => break,
            };
            nodes.push(base);
            base = inner;
        }

        let mut head = vec![self.expr_at(base, CALL)];
        let mut links: Vec<ChainLink> = Vec::new();
        for node in nodes.into_iter().rev() {
            let (part, starts_at_member, is_call) = self.chain_part(node);
            match links.last_mut() {
                _ if starts_at_member => {
                    links.push(ChainLink {
                        starts_at_member,
                        has_call: false,
                        parts: vec![part],
                    });
                }
                Some(link) => {
                    link.has_call |= is_call;
                    link.parts.push(part);
                }
                None => head.push(part),
            }
        }

        let first_call = links
            .iter()
            .position(|link| link.has_call)
            .unwrap_or(links.len());
        let tail = links.split_off(first_call);
        head.extend(links.into_iter().flat_map(|link| link.parts));
        let calls = tail.iter().filter(|link| link.has_call).count();
        if calls < CALLS_TO_BREAK_CHAIN {
            head.extend(tail.into_iter().flat_map(|link| link.parts));
            return doc::concat(head);
        }
        let mut rest = Vec::new();
        for link in tail {
            if link.starts_at_member {
                rest.push(Doc::SoftLine);
            }
            rest.extend(link.parts);
        }
        doc::group(doc::concat(vec![
            doc::concat(head),
            doc::indent(doc::concat(rest)),
        ]))
    }

    /// One `.name`, `[index]`, `(args)` or `!` of a chain, with whether it
    /// is a `.name` and whether it is a call.
    fn chain_part(&mut self, id: ExprId) -> (Doc, bool, bool) {
        let tree = self.tree;
        match tree.expr(id) {
            Expr::Member { name, optional, .. } => {
                let dot = if *optional { "?." } else { "." };
                (
                    doc::concat(vec![doc::text(dot), self.name(*name)]),
                    true,
                    false,
                )
            }
            Expr::Index {
                index, optional, ..
            } => {
                let open = if *optional { "?.[" } else { "[" };
                let index = self.expr(*index);
                (
                    doc::concat(vec![doc::text(open), index, doc::text("]")]),
                    false,
                    false,
                )
            }
            Expr::Call {
                callee,
                type_args,
                args,
                optional,
            } => {
                let mut parts = Vec::new();
                if *optional {
                    parts.push(doc::text("?."));
                }
                let mut lower = tree.expr_span(*callee).end;
                if let Some(&last) = type_args.last() {
                    parts.push(self.type_args(type_args));
                    lower = tree.type_span(last).end;
                }
                let open = self.find(lower, '(');
                let close = tree.expr_span(id).end - 1;
                parts.push(self.call_arguments(args, Span::new(open + 1, close)));
                (doc::concat(parts), false, true)
            }
            _ => (doc::text("!"), false, false),
        }
    }

    /// `(a, b)`. `inside` is what lies between the brackets in the source.
    pub(super) fn call_arguments(&mut self, args: &'s [Argument], inside: Span) -> Doc {
        if self.keeps_last_argument_open(args, inside) {
            let mut parts = vec![doc::text("(")];
            for (index, argument) in args.iter().enumerate() {
                if index > 0 {
                    parts.push(doc::text(", "));
                }
                parts.push(self.argument(argument));
            }
            parts.push(doc::text(")"));
            return doc::concat(parts);
        }
        let arguments = self.arguments(args, inside);
        doc::bracketed("(", arguments, ")", false)
    }

    /// Whether the call is laid out as `f(a, {` ... `})`: the last argument
    /// spreads over lines and the ones before it are short. `inside` is what
    /// lies between the brackets in the source.
    fn keeps_last_argument_open(&self, args: &[Argument], inside: Span) -> bool {
        let tree = self.tree;
        let Some((last, others)) = args.split_last() else {
            return false;
        };
        let spreads_over_lines = match tree.expr(last.value) {
            Expr::Object(properties) => !properties.is_empty(),
            Expr::Array(elements) => !elements.is_empty(),
            Expr::Function(function) => match tree.function(*function).body {
                FunctionBody::Block(_) => true,
                FunctionBody::Expr(body) => self.breaks_inside(body),
                FunctionBody::None => false,
            },
            _ => false,
        };
        let last_span = tree.expr_span(last.value);
        spreads_over_lines
            && !last.spread
            && others
                .iter()
                .all(|argument| !argument.spread && self.is_short(argument.value))
            && !self.comment_before(last_span.start)
            && !self.comment_in(Span::new(last_span.end, inside.end))
    }

    /// Whether the expression has brackets of its own to break at, so that
    /// it can stay on the line of what comes before it.
    pub(super) fn breaks_inside(&self, id: ExprId) -> bool {
        matches!(
            self.tree.expr(id),
            Expr::Array(_)
                | Expr::Object(_)
                | Expr::Call { .. }
                | Expr::New { .. }
                | Expr::Function(_)
                | Expr::Template { .. }
        )
    }

    fn is_short(&self, id: ExprId) -> bool {
        match self.tree.expr(id) {
            Expr::Name(_)
            | Expr::This
            | Expr::Null
            | Expr::Bool(_)
            | Expr::Number(_)
            | Expr::String(_) => true,
            Expr::Member { object, .. } => self.is_short(*object),
            _ => false,
        }
    }

    /// Arguments or array elements, without the brackets around them.
    fn arguments(&mut self, args: &'s [Argument], inside: Span) -> Vec<Doc> {
        self.list(
            args,
            inside,
            ",",
            true,
            |formatter, argument| formatter.tree.expr_span(argument.value),
            Self::argument,
        )
    }

    fn argument(&mut self, argument: &Argument) -> Doc {
        let value = self.expr(argument.value);
        if argument.spread {
            doc::concat(vec![doc::text("..."), value])
        } else {
            value
        }
    }

    fn object(&mut self, properties: &'s [Placed<Property>], span: Span) -> Doc {
        let expanded = properties
            .first()
            .is_some_and(|first| self.line_of(span.start) != self.line_of(first.place.0.start));
        let mut inside = self.list(
            properties,
            Span::new(span.start + 1, span.end - 1),
            ",",
            true,
            |_, property| property.place.0,
            Self::property,
        );
        if expanded {
            inside.push(Doc::BreakParent);
        }
        doc::bracketed("{", inside, "}", true)
    }

    fn property(&mut self, property: &'s Placed<Property>) -> Doc {
        match &property.node {
            Property::Field { name, value } => {
                let name = self.property_name(name);
                let value = self.expr(*value);
                doc::concat(vec![name, doc::text(": "), value])
            }
            Property::Shorthand { name, .. } => self.name(*name),
            Property::Spread(value) => {
                let value = self.expr(*value);
                doc::concat(vec![doc::text("..."), value])
            }
            Property::Method { name, function } => {
                let function = self.tree.function(*function);
                let lower = self
                    .property_name_end(name)
                    .unwrap_or(property.place.0.start);
                let mut parts = Vec::new();
                if function.is_async {
                    parts.push(doc::text("async "));
                }
                parts.push(self.property_name(name));
                parts.push(self.function_rest(function, lower));
                doc::concat(parts)
            }
        }
    }
}
