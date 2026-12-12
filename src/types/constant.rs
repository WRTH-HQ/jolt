//! Module-level constants: the type of each, and what its value may be
//! made of.

use crate::names::{Builtin, Definition};
use crate::syntax::{BinaryOp, Declarator, Expr, ExprId, ItemKind, PostfixOp, Stmt, VariableKind};

use super::checker::{Body, Checker};
use super::ty::Type;

impl Checker<'_> {
    /// Checks every module-level constant. The functions are checked
    /// after them, so each finds the type of a constant it names. A
    /// constant names only the ones above it, so they are checked in the
    /// order they are written.
    // projects #modules
    pub(super) fn module_constants(&mut self) {
        let tree = self.tree;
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
                self.check_constant(declarator);
            }
        }
    }

    fn check_constant(&mut self, declarator: &Declarator) {
        let first_error = self.diagnostics.len();
        self.settled(|checker| {
            let mut body = Body::of_module();
            checker.declarator(&mut body, VariableKind::Const, declarator);
        });
        let Some(variable) = self.names.binding(declarator.pattern) else {
            return;
        };
        // A use of the constant cannot decide its type any more: the uses
        // are spread over every function of the module.
        // types #numbers
        let ty = self.variables.get(&variable).copied();
        let ty = self.resolve(ty.unwrap_or(Type::Error));
        self.variables.insert(variable, ty);
        self.works_out = false;
        let value = declarator.init.filter(|&init| {
            self.diagnostics.len() == first_error && self.is_known_while_compiling(init)
        });
        if value.is_some() && self.works_out {
            self.worked_out.insert(variable);
        }
        self.constants.insert(variable, value);
    }

    fn is_known_while_compiling(&mut self, id: ExprId) -> bool {
        let what = match self.tree.expr(id) {
            Expr::Number(_)
            | Expr::String(_)
            | Expr::Bool(_)
            | Expr::Null
            | Expr::Name(_)
            | Expr::Error => return true,
            // types #enums
            Expr::Member { .. } if self.enum_members.contains_key(&id) => return true,
            Expr::Member { .. } if self.names.library_member(self.tree, id).is_some() => {
                return true;
            }
            Expr::Member { .. }
                if matches!(self.names.definition(id), Some(Definition::Variable(_))) =>
            {
                return true;
            }
            Expr::Unary { operand, .. }
            | Expr::Postfix {
                op: PostfixOp::NonNull,
                operand,
            }
            | Expr::As { value: operand, .. } => return self.is_known_while_compiling(*operand),
            Expr::Binary {
                op: BinaryOp::Add,
                left,
                right,
            } if self.exprs.get(&id) == Some(&Type::String) => {
                // The strings are joined while compiling.
                self.works_out = true;
                return self.is_known_while_compiling(*left)
                    && self.is_known_while_compiling(*right);
            }
            Expr::Binary { left, right, .. } => {
                return self.is_known_while_compiling(*left)
                    && self.is_known_while_compiling(*right);
            }
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                let mut parts = [condition, then, otherwise].into_iter();
                return parts.all(|part| self.is_known_while_compiling(*part));
            }
            Expr::Template { values, .. } => {
                self.works_out = true;
                let mut values = values.iter();
                return values.all(|value| self.is_known_while_compiling(*value));
            }
            // A function of the file is run while compiling.
            Expr::Call { callee, args, .. }
                if matches!(
                    self.names.definition(*callee),
                    Some(Definition::Function(_))
                ) =>
            {
                self.works_out = true;
                let mut args = args.iter();
                return args.all(|argument| self.is_known_while_compiling(argument.value));
            }
            Expr::Call { callee, .. }
                if matches!(
                    self.names.definition(*callee),
                    Some(Definition::Builtin(Builtin::SizeOf | Builtin::AlignOf))
                ) =>
            {
                self.works_out = true;
                return true;
            }
            Expr::Call { .. } => "a module-level constant worked out by a call of this kind",
            Expr::Object(_) => "an object as a module-level constant",
            _ => "a module-level constant made of more than literals and operators",
        };
        self.unbuilt(self.tree.expr_span(id), what);
        false
    }
}
