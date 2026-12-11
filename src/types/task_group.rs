//! Task groups: the type `TaskGroup`, making one with `new`, adding a
//! task to it and waiting for it to have none left.
//!
//! A group has one owner, the `const` it is declared with, and is used
//! only through that name: `add` and `join` are the uses that are
//! built.
// concurrency #keeping-a-changing-set-of-tasks

use crate::diagnostic::{Diagnostic, ErrorName};
use crate::flow::Effect;
use crate::names::Definition;
use crate::syntax::{Argument, ExprId, Name};

use super::checker::{Body, Checker};
use super::object::Taker;
use super::ty::Type;

impl Checker<'_> {
    /// Whether the expression `id`, which has been checked, is a task
    /// group.
    pub(super) fn is_task_group(&self, id: ExprId) -> bool {
        let found = self.exprs.get(&id).map(|&found| self.resolve(found));
        matches!(found, Some(Type::TaskGroup))
    }

    /// The type of `new TaskGroup(args)`, the expression `id`.
    pub(super) fn task_group_made(
        &mut self,
        body: &mut Body,
        id: ExprId,
        args: &[Argument],
    ) -> Type {
        if !args.is_empty() {
            for argument in args {
                self.value(body, argument.value);
            }
            let span = self.tree.expr_span(id);
            self.wrong_argument_count(span, ("TaskGroup", None), args, 0..=0);
        }
        Type::TaskGroup
    }

    /// The type of the call `id` of `object.name(args)` where `object`
    /// is a task group: `add` or `join`.
    pub(super) fn task_group_method_call(
        &mut self,
        body: &mut Body,
        id: ExprId,
        (object, name): (ExprId, Name),
        callee: ExprId,
        args: &[Argument],
    ) -> Type {
        let span = self.tree.expr_span(id);
        let text = self.tree.text(name.symbol);
        // The group is reached through the name of its owner.
        if matches!(self.names.definition(object), Some(Definition::Variable(_))) {
            self.task_groups_used.insert(object);
        }
        let result = match text {
            "add" => {
                if args.len() != 1 {
                    self.wrong_argument_count(span, ("add", None), args, 1..=1);
                }
                for argument in args.iter().take(1) {
                    self.task_added(body, argument.value);
                }
                let effect = Effect {
                    keeps: true,
                    changes: true,
                    ..Effect::default()
                };
                self.effects.insert(callee, effect);
                Type::Void
            }
            "join" => {
                if !args.is_empty() {
                    self.wrong_argument_count(span, ("join", None), args, 0..=0);
                }
                self.effects.insert(callee, Effect::default());
                if !self.awaited_calls.contains(&id) {
                    let what = "`join` that no `await` waits for where it is called";
                    return self.unbuilt(span, what);
                }
                self.promise_of(Type::Void)
            }
            _ => {
                self.diagnostics.push(Diagnostic::new(
                    ErrorName::UnknownMember,
                    format!("a `TaskGroup` has no method `{text}`"),
                    name.span,
                    "a `TaskGroup` has `add` and `join`".to_owned(),
                ));
                Type::Error
            }
        };
        for argument in args.iter().skip(usize::from(text == "add")) {
            self.value(body, argument.value);
        }
        result
    }

    /// Checks `task`, which `add` of a task group is passed: a promise of
    /// a task that gives nothing, which moves into the group.
    fn task_added(&mut self, body: &mut Body, task: ExprId) {
        let found = self.value(body, task);
        let gives = match self.resolve(found) {
            Type::Error => return,
            Type::Promise(promise) => Some(self.promises.awaited(promise)),
            _ => None,
        };
        if gives.map(|gives| self.resolve(gives)) == Some(Type::Void) {
            self.takes(task, found, Taker::Place);
            return;
        }
        let described = self.described(found);
        let mut diagnostic = Diagnostic::new(
            ErrorName::TypeMismatch,
            format!("a `TaskGroup` keeps tasks that give nothing, and this is {described}"),
            self.tree.expr_span(task),
            format!("this is {described}"),
        );
        if gives.is_some() {
            diagnostic = diagnostic.with_help(
                "what the task gives is never taken: have it deal with its value, or its \
                 error, itself, and give nothing"
                    .to_owned(),
            );
        }
        self.diagnostics.push(diagnostic);
    }

    /// Reports each task group that is used another way than through
    /// the `const` that owns it: it has one owner, and nothing else may
    /// hold it.
    pub(super) fn task_groups_kept_by_owner(&mut self) {
        let mut wrong = Vec::new();
        for (&id, &ty) in &self.exprs {
            if self.resolve(ty) != Type::TaskGroup || self.task_groups_used.contains(&id) {
                continue;
            }
            wrong.push(self.tree.expr_span(id));
        }
        wrong.sort_by_key(|span| span.start);
        for span in wrong {
            self.unbuilt(span, "this use of a `TaskGroup`");
        }
    }
}
