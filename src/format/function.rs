//! Functions, their parameters, and patterns.

use super::doc::{self, Doc};
use super::formatter::Formatter;
use crate::source::Span;
use crate::syntax::{
    ExprId, Function, FunctionBody, FunctionKind, Mode, Modifiers, Param, Pattern, PatternId,
    Visibility,
};

impl<'s> Formatter<'s> {
    /// A function from its type parameters on. `lower` is an offset after
    /// the function's name and before its `(`.
    pub(super) fn function_rest(&mut self, function: &'s Function, lower: u32) -> Doc {
        let mut parts = vec![self.type_params(&function.type_params)];
        let lower = self.type_params_end(&function.type_params).unwrap_or(lower);
        parts.push(self.params_after(function.receiver.as_slice(), &function.params, lower));
        if let Some(result) = &function.result {
            parts.extend([doc::text(": "), self.result_type(result)]);
        }
        if let FunctionBody::Block(body) = function.body {
            parts.extend([doc::text(" "), self.statement(body)]);
        }
        doc::concat(parts)
    }

    /// `function name() { ... }` or an arrow function, as an expression that
    /// starts at `start`.
    pub(super) fn function_expression(&mut self, function: &'s Function, start: u32) -> Doc {
        let after_async = if function.is_async {
            start + "async".len() as u32
        } else {
            start
        };
        if function.kind == FunctionKind::Arrow {
            return self.arrow(function, after_async);
        }
        let mut parts = Vec::new();
        if function.is_async {
            parts.push(doc::text("async "));
        }
        parts.push(doc::text("function "));
        let mut lower = after_async;
        if let Some(name) = function.name {
            parts.push(self.name(name));
            lower = name.span.end;
        }
        parts.push(self.function_rest(function, lower));
        doc::concat(parts)
    }

    /// An arrow function. `lower` is an offset before its parameters.
    pub(super) fn arrow(&mut self, function: &'s Function, lower: u32) -> Doc {
        let mut parts = Vec::new();
        if function.is_async {
            parts.push(doc::text("async "));
        }
        parts.push(self.arrow_params(function, lower));
        if let Some(result) = &function.result {
            parts.extend([doc::text(": "), self.result_type(result)]);
        }
        parts.push(doc::text(" =>"));
        match function.body {
            FunctionBody::None => {}
            FunctionBody::Block(body) => parts.extend([doc::text(" "), self.statement(body)]),
            FunctionBody::Expr(body) => parts.push(self.arrow_body(body)),
        }
        doc::concat(parts)
    }

    fn arrow_params(&mut self, function: &'s Function, lower: u32) -> Doc {
        if let [param] = function.params.as_slice() {
            let written_bare = self.find(lower, '(') > self.tree.pattern_span(param.pattern).start;
            if written_bare {
                let param = self.param(param);
                return doc::concat(vec![doc::text("("), param, doc::text(")")]);
            }
        }
        self.params(&function.params, lower)
    }

    fn arrow_body(&mut self, body: ExprId) -> Doc {
        if self.starts_with_brace(body) {
            let body = self.in_brackets(body);
            return doc::concat(vec![doc::text(" "), body]);
        }
        let stays_on_line = self.breaks_inside(body);
        let body = self.expr(body);
        if stays_on_line {
            doc::concat(vec![doc::text(" "), body])
        } else {
            doc::group(doc::indent(doc::concat(vec![Doc::Line, body])))
        }
    }

    /// `(a: A, b: B)`. `lower` is an offset before the `(` with only
    /// punctuation between them.
    pub(super) fn params(&mut self, params: &'s [Param], lower: u32) -> Doc {
        self.params_after(&[], params, lower)
    }

    /// As `params`, with `this` before them where a method is written
    /// with it: `receiver` holds it, or nothing.
    fn params_after(&mut self, receiver: &'s [Param], params: &'s [Param], lower: u32) -> Doc {
        let open = self.find(lower, '(');
        let last = params.last().or(receiver.last());
        let last_end = last.map_or(open + 1, |last| self.param_span(last).end);
        let close = self.find(last_end, ')');
        let first = params.first().map(|first| self.param_span(first).start);
        let after_receiver = match receiver.last() {
            Some(receiver) => self.param_span(receiver).end,
            None => open + 1,
        };
        let range = Span::new(open + 1, first.unwrap_or(close));
        let (span_of, layout) = (Self::param_span, Self::param);
        let mut inside = self.list(receiver, range, ",", params.is_empty(), span_of, layout);
        if !receiver.is_empty() && !params.is_empty() {
            inside.extend([doc::text(","), Doc::Line]);
        }
        let range = Span::new(after_receiver, close);
        inside.extend(self.list(params, range, ",", true, span_of, layout));
        doc::bracketed("(", inside, ")", false)
    }

    fn param_span(&self, param: &Param) -> Span {
        let tree = self.tree;
        let pattern = tree.pattern_span(param.pattern);
        let end = [
            param.ty.map(|ty| tree.type_span(ty).end),
            param.default.map(|e| tree.expr_span(e).end),
        ]
        .into_iter()
        .flatten()
        .fold(pattern.end, u32::max);
        Span::new(pattern.start, end)
    }

    fn param(&mut self, param: &Param) -> Doc {
        let mut parts = vec![doc::text(modifiers(param.modifiers).as_str())];
        match param.mode.as_ref().map(|mode| mode.node) {
            Some(Mode::Mut) => parts.push(doc::text("mut ")),
            Some(Mode::Own) => parts.push(doc::text("own ")),
            None => {}
        }
        if param.rest {
            parts.push(doc::text("..."));
        }
        parts.push(self.pattern(param.pattern));
        if let Some(ty) = param.ty {
            parts.extend([doc::text(": "), self.ty(ty)]);
        }
        if let Some(default) = param.default {
            parts.extend([doc::text(" = "), self.expr(default)]);
        }
        doc::concat(parts)
    }

    pub(super) fn pattern(&mut self, id: PatternId) -> Doc {
        let tree = self.tree;
        match tree.pattern(id) {
            Pattern::Error => doc::text(""),
            Pattern::Name(name) => self.name(*name),
            Pattern::This => doc::text("this"),
            Pattern::Object { fields, rest } => {
                let mut items = Vec::new();
                for field in fields {
                    let mut parts = vec![self.name(field.key)];
                    if let Some(value) = field.value {
                        parts.extend([doc::text(": "), self.pattern(value)]);
                    }
                    if let Some(default) = field.default {
                        parts.extend([doc::text(" = "), self.expr(default)]);
                    }
                    items.push(doc::concat(parts));
                }
                if let Some(rest) = rest {
                    items.push(doc::concat(vec![doc::text("..."), self.name(*rest)]));
                }
                doc::bracketed("{", doc::separated(items, ",", true), "}", true)
            }
            Pattern::Array { elements, rest } => {
                let mut parts = Vec::new();
                let count = elements.len() + usize::from(rest.is_some());
                for (index, element) in elements.iter().enumerate() {
                    if let Some(element) = element {
                        parts.push(self.pattern(element.pattern));
                        if let Some(default) = element.default {
                            parts.extend([doc::text(" = "), self.expr(default)]);
                        }
                    }
                    if index + 1 < count {
                        parts.extend([doc::text(","), Doc::Line]);
                    } else if element.is_none() {
                        parts.push(doc::text(","));
                    } else {
                        parts.push(Doc::IfBroken(","));
                    }
                }
                if let Some(rest) = rest {
                    parts.extend([doc::text("..."), self.pattern(*rest), Doc::IfBroken(",")]);
                }
                doc::bracketed("[", parts, "]", false)
            }
        }
    }
}

/// The words in front of a field, method or parameter, each followed by a
/// space.
pub(super) fn modifiers(modifiers: Modifiers) -> String {
    let mut words = String::new();
    match modifiers.visibility {
        Some(Visibility::Public) => words.push_str("public "),
        Some(Visibility::Private) => words.push_str("private "),
        Some(Visibility::Protected) => words.push_str("protected "),
        None => {}
    }
    if modifiers.is_static {
        words.push_str("static ");
    }
    if modifiers.readonly {
        words.push_str("readonly ");
    }
    words
}
