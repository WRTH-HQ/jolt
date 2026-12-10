//! A copy of a function with everything written inside it, under ids of
//! its own: the code that is checked and compiled once for each type a
//! function is used with.

use super::{
    Argument, ArrayPatternElement, Attribute, Case, CatchHandler, Class, ClassMember, Declarator,
    EnumMember, Expr, ExprId, Function, FunctionBody, FunctionId, Item, ItemKind,
    ObjectPatternField, Param, Pattern, PatternId, Placed, Property, PropertyName, ResultType,
    Stmt, StmtId, Tree, TreeLength, Type, TypeId, TypeMember, TypeParam,
};

/// How far the ids of the nodes of one function move when it is copied.
/// A function is read in one go, so its nodes have the ids from `start`
/// up to `end` in each array, and a copy has the same ids moved up.
struct Moved {
    start: TreeLength,
    end: TreeLength,
    to: TreeLength,
}

impl Moved {
    fn id(&self, id: u32, start: usize, end: usize, to: usize) -> u32 {
        let index = id as usize;
        if (start..end).contains(&index) {
            (index - start + to) as u32
        } else {
            id
        }
    }
}

/// A part of the tree that holds ids, which a copy moves.
trait Copied {
    fn moved(&mut self, by: &Moved);
}

impl Copied for ExprId {
    fn moved(&mut self, by: &Moved) {
        self.0 = by.id(self.0, by.start.exprs, by.end.exprs, by.to.exprs);
    }
}

impl Copied for TypeId {
    fn moved(&mut self, by: &Moved) {
        self.0 = by.id(self.0, by.start.types, by.end.types, by.to.types);
    }
}

impl Copied for StmtId {
    fn moved(&mut self, by: &Moved) {
        self.0 = by.id(self.0, by.start.stmts, by.end.stmts, by.to.stmts);
    }
}

impl Copied for PatternId {
    fn moved(&mut self, by: &Moved) {
        self.0 = by.id(self.0, by.start.patterns, by.end.patterns, by.to.patterns);
    }
}

impl Copied for FunctionId {
    fn moved(&mut self, by: &Moved) {
        self.0 = by.id(
            self.0,
            by.start.functions,
            by.end.functions,
            by.to.functions,
        );
    }
}

impl<T: Copied> Copied for Vec<T> {
    fn moved(&mut self, by: &Moved) {
        for part in self {
            part.moved(by);
        }
    }
}

impl<T: Copied> Copied for Option<T> {
    fn moved(&mut self, by: &Moved) {
        if let Some(part) = self {
            part.moved(by);
        }
    }
}

impl<T: Copied> Copied for Placed<T> {
    fn moved(&mut self, by: &Moved) {
        self.node.moved(by);
    }
}

impl Copied for Argument {
    fn moved(&mut self, by: &Moved) {
        self.value.moved(by);
    }
}

impl Copied for PropertyName {
    fn moved(&mut self, by: &Moved) {
        if let Self::Computed(name) = self {
            name.moved(by);
        }
    }
}

impl Copied for Property {
    fn moved(&mut self, by: &Moved) {
        match self {
            Self::Field { name, value } => {
                name.moved(by);
                value.moved(by);
            }
            Self::Shorthand { value, .. } | Self::Spread(value) => value.moved(by),
            Self::Method { name, function } => {
                name.moved(by);
                function.moved(by);
            }
        }
    }
}

impl Copied for CatchHandler {
    fn moved(&mut self, by: &Moved) {
        match self {
            Self::Fallback(value) => value.moved(by),
            Self::Block { body, .. } => body.moved(by),
            Self::Arrow(function) => function.moved(by),
        }
    }
}

impl Copied for Expr {
    fn moved(&mut self, by: &Moved) {
        match self {
            Self::Error
            | Self::Name(_)
            | Self::This
            | Self::Null
            | Self::Bool(_)
            | Self::Number(_)
            | Self::String(_) => {}
            Self::Template { values, .. } => values.moved(by),
            Self::Array(items) => items.moved(by),
            Self::Object(properties) => properties.moved(by),
            Self::Function(function) => function.moved(by),
            Self::Unary { operand, .. } | Self::Postfix { operand, .. } => operand.moved(by),
            Self::Binary { left, right, .. } => {
                left.moved(by);
                right.moved(by);
            }
            Self::Assign { target, value, .. } => {
                target.moved(by);
                value.moved(by);
            }
            Self::Conditional {
                condition,
                then,
                otherwise,
            } => {
                condition.moved(by);
                then.moved(by);
                otherwise.moved(by);
            }
            Self::As { value, ty } => {
                value.moved(by);
                ty.moved(by);
            }
            Self::Catch { call, handler } => {
                call.moved(by);
                handler.moved(by);
            }
            Self::Member { object, .. } => object.moved(by),
            Self::Index { object, index, .. } => {
                object.moved(by);
                index.moved(by);
            }
            Self::Call {
                callee,
                type_args,
                args,
                ..
            }
            | Self::New {
                callee,
                type_args,
                args,
            } => {
                callee.moved(by);
                type_args.moved(by);
                args.moved(by);
            }
        }
    }
}

impl Copied for TypeMember {
    fn moved(&mut self, by: &Moved) {
        match self {
            Self::Field { name, ty, .. } => {
                name.moved(by);
                ty.moved(by);
            }
            Self::Method { name, function } => {
                name.moved(by);
                function.moved(by);
            }
        }
    }
}

impl Copied for ResultType {
    fn moved(&mut self, by: &Moved) {
        self.ty.moved(by);
    }
}

impl Copied for Param {
    fn moved(&mut self, by: &Moved) {
        self.pattern.moved(by);
        self.ty.moved(by);
        self.default.moved(by);
    }
}

impl Copied for TypeParam {
    fn moved(&mut self, by: &Moved) {
        self.constraint.moved(by);
        self.default.moved(by);
    }
}

impl Copied for Type {
    fn moved(&mut self, by: &Moved) {
        match self {
            Self::Error | Self::Null | Self::Bool(_) | Self::Number(_) | Self::String(_) => {}
            Self::Name { args, .. } => args.moved(by),
            Self::Object(members) => members.moved(by),
            Self::Tuple(types) | Self::Union(types) => types.moved(by),
            Self::Array(element) | Self::Optional(element) => element.moved(by),
            Self::FixedArray { element, .. } => element.moved(by),
            Self::Function { params, result, .. } => {
                params.moved(by);
                result.moved(by);
            }
        }
    }
}

impl Copied for ObjectPatternField {
    fn moved(&mut self, by: &Moved) {
        self.value.moved(by);
        self.default.moved(by);
    }
}

impl Copied for ArrayPatternElement {
    fn moved(&mut self, by: &Moved) {
        self.pattern.moved(by);
        self.default.moved(by);
    }
}

impl Copied for Pattern {
    fn moved(&mut self, by: &Moved) {
        match self {
            Self::Error | Self::Name(_) | Self::This => {}
            Self::Object { fields, .. } => fields.moved(by),
            Self::Array { elements, rest } => {
                elements.moved(by);
                rest.moved(by);
            }
        }
    }
}

impl Copied for Case {
    fn moved(&mut self, by: &Moved) {
        self.test.moved(by);
        self.body.moved(by);
    }
}

impl Copied for Declarator {
    fn moved(&mut self, by: &Moved) {
        self.pattern.moved(by);
        self.ty.moved(by);
        self.init.moved(by);
    }
}

impl Copied for ClassMember {
    fn moved(&mut self, by: &Moved) {
        match self {
            Self::Field { name, ty, init, .. } => {
                name.moved(by);
                ty.moved(by);
                init.moved(by);
            }
            Self::Method { name, function, .. } => {
                name.moved(by);
                function.moved(by);
            }
        }
    }
}

impl Copied for Class {
    fn moved(&mut self, by: &Moved) {
        self.type_params.moved(by);
        self.implements.moved(by);
        self.members.moved(by);
    }
}

impl Copied for EnumMember {
    fn moved(&mut self, by: &Moved) {
        self.value.moved(by);
    }
}

impl Copied for Attribute {
    fn moved(&mut self, by: &Moved) {
        self.args.moved(by);
    }
}

impl Copied for Item {
    fn moved(&mut self, by: &Moved) {
        self.attributes.moved(by);
        match &mut self.kind {
            ItemKind::Variable { declarators, .. } => declarators.moved(by),
            ItemKind::Function { function, .. } => function.moved(by),
            ItemKind::Class(class) => class.moved(by),
            ItemKind::Interface {
                type_params,
                extends,
                members,
                ..
            } => {
                type_params.moved(by);
                extends.moved(by);
                members.moved(by);
            }
            ItemKind::TypeAlias {
                type_params, ty, ..
            } => {
                type_params.moved(by);
                ty.moved(by);
            }
            ItemKind::Enum {
                stored_as, members, ..
            } => {
                stored_as.moved(by);
                members.moved(by);
            }
        }
    }
}

impl Copied for Stmt {
    fn moved(&mut self, by: &Moved) {
        match self {
            Self::Error
            | Self::Empty
            | Self::Break
            | Self::Continue
            | Self::Import(_)
            | Self::ExportList { .. } => {}
            Self::Expr(value) => value.moved(by),
            Self::Block(body) | Self::Unsafe(body) => body.moved(by),
            Self::Item(item) => item.moved(by),
            Self::If {
                condition,
                then,
                otherwise,
            } => {
                condition.moved(by);
                then.moved(by);
                otherwise.moved(by);
            }
            Self::For {
                init,
                condition,
                step,
                body,
            } => {
                init.moved(by);
                condition.moved(by);
                step.moved(by);
                body.moved(by);
            }
            Self::ForOf {
                pattern,
                iterable,
                body,
                ..
            } => {
                pattern.moved(by);
                iterable.moved(by);
                body.moved(by);
            }
            Self::While { condition, body } | Self::DoWhile { body, condition } => {
                condition.moved(by);
                body.moved(by);
            }
            Self::Switch { subject, cases } => {
                subject.moved(by);
                cases.moved(by);
            }
            Self::Return(value) => value.moved(by),
        }
    }
}

impl Copied for Function {
    fn moved(&mut self, by: &Moved) {
        self.type_params.moved(by);
        self.receiver.moved(by);
        self.params.moved(by);
        self.result.moved(by);
        match &mut self.body {
            FunctionBody::None => {}
            FunctionBody::Block(body) => body.moved(by),
            FunctionBody::Expr(body) => body.moved(by),
        }
    }
}

impl Tree {
    /// Copies every node from `start` up to `end`, each under a new id,
    /// and gives how far the ids moved.
    fn copy_between(&mut self, start: TreeLength, end: TreeLength) -> Moved {
        let by = Moved {
            start,
            end,
            to: self.length(),
        };
        for index in start.exprs..end.exprs {
            let mut node = self.exprs.nodes[index].clone();
            node.moved(&by);
            self.exprs.add(node, self.exprs.spans[index]);
        }
        for index in start.types..end.types {
            let mut node = self.types.nodes[index].clone();
            node.moved(&by);
            self.types.add(node, self.types.spans[index]);
        }
        for index in start.stmts..end.stmts {
            let mut node = self.stmts.nodes[index].clone();
            node.moved(&by);
            self.stmts.add(node, self.stmts.spans[index]);
        }
        for index in start.patterns..end.patterns {
            let mut node = self.patterns.nodes[index].clone();
            node.moved(&by);
            self.patterns.add(node, self.patterns.spans[index]);
        }
        for index in start.functions..end.functions {
            let mut inner = self.functions[index].clone();
            inner.moved(&by);
            self.functions.push(inner);
            self.extents.push(None);
        }
        by
    }

    /// A copy of the function `of`, with everything written inside it,
    /// as a function of its own. `None` for a function that was not read
    /// in one go from its parameters to its end.
    pub(crate) fn copy_of(&mut self, of: FunctionId) -> Option<FunctionId> {
        let (start, end) = self.extents[of.0 as usize]?;
        let by = self.copy_between(start, end);
        let mut copy = self.functions[of.0 as usize].clone();
        copy.moved(&by);
        self.functions.push(copy);
        self.extents.push(None);
        Some(FunctionId(self.functions.len() as u32 - 1))
    }

    /// A copy of the class that `of` declares, with everything written
    /// inside it, as a class of its own that no name refers to. `None`
    /// for a statement that declares no class.
    pub(crate) fn copy_of_class(&mut self, of: StmtId) -> Option<StmtId> {
        let &(start, end) = self.class_extents.get(&of)?;
        let by = self.copy_between(start, end);
        let mut copy = self.stmts.nodes[of.0 as usize].clone();
        copy.moved(&by);
        Some(StmtId(
            self.stmts.add(copy, self.stmts.spans[of.0 as usize]),
        ))
    }
}
