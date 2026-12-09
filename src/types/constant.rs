//! Module-level constants: the type of each, and what its value may be
//! made of.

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
        let value = declarator.init.filter(|&init| {
            self.diagnostics.len() == first_error && self.is_known_while_compiling(init)
        });
        self.constants.insert(variable, value);
    }

    /// Whether a constant's value is made of literals, operators and other
    /// constants alone, with an error for a part that is not.
    // projects #modules
    fn is_known_while_compiling(&mut self, id: ExprId) -> bool {
        let joins = "a module-level constant that joins strings";
        let what = match self.tree.expr(id) {
            Expr::Number(_)
            | Expr::String(_)
            | Expr::Bool(_)
            | Expr::Null
            | Expr::Name(_)
            | Expr::Error => return true,
            // types #enums
            Expr::Member { .. } if self.enum_members.contains_key(&id) => return true,
            Expr::Unary { operand, .. }
            | Expr::Postfix {
                op: PostfixOp::NonNull,
                operand,
            }
            | Expr::As { value: operand, .. } => return self.is_known_while_compiling(*operand),
            Expr::Binary {
                op: BinaryOp::Add, ..
            } if self.exprs.get(&id) == Some(&Type::String) => joins,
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
            Expr::Template { .. } => joins,
            Expr::Call { .. } => "a module-level constant worked out by a call",
            Expr::Object(_) => "an object as a module-level constant",
            _ => "a module-level constant made of more than literals and operators",
        };
        self.unbuilt(self.tree.expr_span(id), what);
        false
    }
}
