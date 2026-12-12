//! The place an expression names: a variable, or a field reached from one
//! through plain fields.

use std::collections::HashMap;

use crate::names::{Definition, Names, VariableId};
use jolt_syntax::syntax::{Expr, ExprId, FunctionId, PostfixOp, Symbol, Tree, UnaryOp};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Path {
    pub root: VariableId,
    pub fields: Vec<Symbol>,
}

impl Path {
    pub(crate) fn variable(root: VariableId) -> Self {
        let fields = Vec::new();
        Self { root, fields }
    }

    /// Whether this is `outer` or a field somewhere inside it.
    pub(crate) fn is_within(&self, outer: &Path) -> bool {
        self.root == outer.root && self.fields.starts_with(&outer.fields)
    }

    /// Whether two paths refer to the same place or one inside the other.
    pub(crate) fn overlaps(&self, other: &Path) -> bool {
        self.is_within(other) || other.is_within(self)
    }

    /// The path as the program writes it: `order.customer`.
    /// The result of a call that has no name is written `find(…)`.
    pub(crate) fn text(&self, tree: &Tree, names: &Names) -> String {
        let root = names.variable(self.root);
        let mut text = tree.text(root.name.symbol).to_owned();
        if root.is_result {
            text.push_str("(…)");
        }
        for &field in &self.fields {
            // types #arrays-map-and-set
            // What stands for the elements of a collection is written
            // in brackets, with no dot before it.
            if !tree.text(field).starts_with('[') {
                text.push('.');
            }
            text.push_str(tree.text(field));
        }
        text
    }

    /// The path an expression names, when it names one.
    pub(crate) fn named_by(
        tree: &Tree,
        names: &Names,
        calls: &HashMap<ExprId, FunctionId>,
        id: ExprId,
    ) -> Option<Self> {
        match tree.expr(id) {
            // objects #classes
            // A member that runs a getter gives a value, and names no place.
            Expr::Member { .. } if calls.contains_key(&id) => None,
            Expr::Name(_) | Expr::This => match names.definition(id) {
                Some(Definition::Variable(variable)) => Some(Self::variable(variable)),
                _ => None,
            },
            Expr::Member {
                object,
                name,
                optional: false,
            } => {
                let mut path = Self::named_by(tree, names, calls, *object)?;
                path.fields.push(name.symbol);
                Some(path)
            }
            // Every element of an array is one place: which element an
            // expression names is known only when the program runs.
            Expr::Index {
                object,
                optional: false,
                ..
            } => {
                let mut path = Self::named_by(tree, names, calls, *object)?;
                path.fields.push(tree.element());
                Some(path)
            }
            _ => None,
        }
    }

    /// The path whose object a function is lent when it is passed the
    /// expression, and the path an assignment to the expression changes.
    /// `user.home!` and `user.home = home` both stand for what `user.home`
    /// holds.
    // ownership #2
    pub(crate) fn held_by(
        tree: &Tree,
        names: &Names,
        calls: &HashMap<ExprId, FunctionId>,
        id: ExprId,
    ) -> Option<Self> {
        Self::reached_by(tree, names, calls, id, false)
    }

    /// The path of the place an expression reads its value from: the one
    /// it holds, or one in the result of a call, which has a variable to
    /// stand for it.
    // ownership #3
    pub(crate) fn read_by(
        tree: &Tree,
        names: &Names,
        calls: &HashMap<ExprId, FunctionId>,
        id: ExprId,
    ) -> Option<Self> {
        Self::reached_by(tree, names, calls, id, true)
    }

    fn reached_by(
        tree: &Tree,
        names: &Names,
        calls: &HashMap<ExprId, FunctionId>,
        id: ExprId,
        in_results: bool,
    ) -> Option<Self> {
        match tree.expr(id) {
            Expr::Member { .. } if calls.contains_key(&id) => None,
            Expr::Call { .. } if in_results => names.result(id).map(Self::variable),
            // types #a-part-of-an-array-is-a-view
            // A `mut` view is of what the view after the `mut` is of.
            Expr::Unary {
                op: UnaryOp::Mut,
                operand,
            } => Self::reached_by(tree, names, calls, *operand, in_results),
            Expr::Postfix {
                op: PostfixOp::NonNull,
                operand: inner,
            }
            | Expr::Assign { target: inner, .. } => {
                Self::reached_by(tree, names, calls, *inner, in_results)
            }
            Expr::Member {
                object,
                name,
                optional: false,
            } => {
                let mut path = Self::reached_by(tree, names, calls, *object, in_results)?;
                path.fields.push(name.symbol);
                Some(path)
            }
            Expr::Index {
                object,
                optional: false,
                ..
            } => {
                let mut path = Self::reached_by(tree, names, calls, *object, in_results)?;
                path.fields.push(tree.element());
                Some(path)
            }
            _ => Self::named_by(tree, names, calls, id),
        }
    }
}
