//! Module-level constants: the type of each, and what its value may be
//! made of.

use crate::names::{Builtin, Definition};
use jolt_syntax::syntax::{
    BinaryOp, Declarator, Expr, ExprId, ItemKind, PostfixOp, Property, Stmt, VariableKind,
};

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
            self.diagnostics.len() == first_error
                && self.is_known_while_compiling(init)
                && self.is_constant_type(ty, self.tree.expr_span(init))
        });
        if value.is_some() && self.works_out {
            self.worked_out.insert(variable);
        }
        self.constants.insert(variable, value);
    }

    fn is_constant_type(&mut self, ty: Type, span: jolt_syntax::source::Span) -> bool {
        let mut seen = std::collections::HashSet::new();
        if self.type_is_compile_time(ty, &mut seen) {
            return true;
        }
        self.unbuilt(
            span,
            "a module-level constant of a type that needs the heap or runtime",
        );
        false
    }

    fn type_is_compile_time(
        &self,
        ty: Type,
        seen: &mut std::collections::HashSet<super::ty::Object>,
    ) -> bool {
        match self.resolve(ty) {
            Type::Number
            | Type::F32
            | Type::Integer(_)
            | Type::Boolean
            | Type::String
            | Type::StringSet(_)
            | Type::Enum(_)
            | Type::Atomic(_)
            | Type::Null
            | Type::Error => true,
            Type::FixedArray(fixed) => {
                self.type_is_compile_time(self.fixed_arrays.element(fixed), seen)
            }
            Type::Optional(optional) => {
                self.type_is_compile_time(self.optionals.inner(optional), seen)
            }
            Type::Union(union) => self
                .unions
                .members(union)
                .iter()
                .all(|&member| self.type_is_compile_time(member, seen)),
            Type::Object(object) => {
                if self.objects.is_recursive(object)
                    || self.interfaces.methods(object).is_some()
                    || self.collection_of(Type::Object(object)).is_some()
                {
                    return false;
                }
                if !seen.insert(object) {
                    return true;
                }
                self.objects
                    .fields(object)
                    .iter()
                    .all(|field| self.type_is_compile_time(field.ty, seen))
            }
            _ => false,
        }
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
            Expr::Member {
                object,
                optional: false,
                ..
            } => {
                self.works_out = true;
                return self.is_known_while_compiling(*object);
            }
            Expr::Index {
                object,
                index,
                optional: false,
            } => {
                self.works_out = true;
                return self.is_known_while_compiling(*object)
                    && self.is_known_while_compiling(*index);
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
            Expr::Object(properties) => {
                self.works_out = true;
                let values: Vec<ExprId> = properties
                    .iter()
                    .filter_map(|prop| match &prop.node {
                        Property::Field { value, .. }
                        | Property::Shorthand { value, .. }
                        | Property::Spread(value) => Some(*value),
                        Property::Method { .. } => None,
                    })
                    .collect();
                if values.len() == properties.len() {
                    return values
                        .into_iter()
                        .all(|value| self.is_known_while_compiling(value));
                }
                "an object with methods as a module-level constant"
            }
            Expr::Array(elements)
                if matches!(
                    self.exprs.get(&id).map(|&ty| self.resolve(ty)),
                    Some(Type::FixedArray(_) | Type::Object(_))
                ) =>
            {
                self.works_out = true;
                let mut elements = elements.iter();
                return elements.all(|element| self.is_known_while_compiling(element.value));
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
            Expr::Call { callee, args, .. }
                if matches!(
                    self.tree.expr(*callee),
                    Expr::Member { object, .. }
                        if matches!(
                            self.names.definition(*object),
                            Some(Definition::Builtin(
                                Builtin::Wrap | Builtin::Clamp | Builtin::Safe
                            ))
                        )
                ) || matches!(
                    self.names.library_member(self.tree, *callee),
                    Some(("Array", name)) if self.tree.text(name.symbol) == "fill"
                ) =>
            {
                self.works_out = true;
                let mut args = args.iter();
                return args.all(|argument| self.is_known_while_compiling(argument.value));
            }
            Expr::New { args, .. }
                if matches!(
                    self.exprs.get(&id).map(|&ty| self.resolve(ty)),
                    Some(Type::Atomic(_))
                ) =>
            {
                self.works_out = true;
                let mut args = args.iter();
                return args.all(|argument| self.is_known_while_compiling(argument.value));
            }
            Expr::Call { .. } => "a module-level constant worked out by a call of this kind",
            _ => "a module-level constant made of more than literals and operators",
        };
        self.unbuilt(self.tree.expr_span(id), what);
        false
    }
}
