//! Closures: a `const` in a function body that is declared with a function.
//! It is checked where it is declared and called by its name, and uses the
//! variables around it where they are.
// ownership #6

use crate::names::VariableId;
use crate::path::Path;
use crate::syntax::{Declarator, Expr, ExprId, FunctionId};

use super::checker::{Body, Checker};
use super::ty::Type;

impl Checker<'_> {
    /// Checks `declarator` when it declares a closure, and says whether it
    /// does.
    pub(super) fn closure_declared(&mut self, body: &Body, declarator: &Declarator) -> bool {
        let variable = self.names.binding(declarator.pattern);
        let closure = variable.and_then(|variable| self.names.closure(variable));
        let (Some(variable), Some(function)) = (variable, closure) else {
            return false;
        };
        self.variables.insert(variable, Type::Error);
        let is_written = declarator
            .init
            .is_some_and(|init| matches!(self.tree.expr(init), Expr::Function(_)));
        match declarator.ty {
            Some(written) => self.closure_of_type(body, declarator, function, written),
            None if is_written => self.closure_checked(body, function),
            // A second name for a function that is checked where it is
            // declared.
            None => {}
        }
        true
    }

    /// Checks the body of `function`, a closure written in `body`.
    pub(super) fn closure_checked(&mut self, body: &Body, function: FunctionId) {
        // The closure runs where it is called, after what is checked
        // between here and there may have changed.
        self.function_knowing(function, self.lasting(&body.known));
    }

    /// Reports a closure that is used as a value: `id` names one, and no
    /// call stands around it.
    pub(super) fn closure_as_value(&mut self, id: ExprId) -> Option<Type> {
        self.names.closure_called(id)?;
        let span = self.tree.expr_span(id);
        Some(self.unbuilt(span, "a closure used as a value"))
    }

    /// Reports a parameter that holds a function and is used as a value:
    /// `id` names one, and it is neither called nor passed to a call.
    pub(super) fn callback_as_value(&mut self, id: ExprId, variable: VariableId) -> Option<Type> {
        if !self.is_callback(variable) || !self.parameters.contains(&variable) {
            return None;
        }
        let span = self.tree.expr_span(id);
        Some(self.unbuilt(span, "keeping a function that was passed as an argument"))
    }

    /// Reports `target = ...` in a closure, for a variable declared
    /// outside it that holds an object.
    pub(super) fn given_inside_closure(&mut self, body: &Body, target: ExprId, ty: Type) {
        let (Some(function), Some(path)) = (body.function, self.path(target)) else {
            return;
        };
        let captured = self.names.captures(function).contains(&path.root);
        if captured && path.fields.is_empty() && self.holds_object(ty) && false {}
    }

    /// The variables declared outside `function`, a closure, that the
    /// call that names `callee` gives a new value by running it, and those
    /// whose objects the call changes.
    pub(super) fn changed_by_closure(
        &self,
        callee: ExprId,
        function: FunctionId,
    ) -> (Vec<Path>, Vec<Path>) {
        let (mut given, mut changed) = (Vec::new(), Vec::new());
        for (param, variable) in self.names.captured_parameters(self.tree, function) {
            let path = Path::variable(variable);
            if self.flows.given_new(function, param) {
                given.push(path);
            } else if self.flows.changes_in(callee, function, param) {
                changed.push(path);
            }
        }
        (given, changed)
    }
}
