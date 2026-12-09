//! LLVM code for statements.

use crate::syntax::{Declarator, Expr, ExprId, ItemKind, Stmt, StmtId};
use crate::types::Type;

use super::generator::{Built, Generator, Loop};

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn stmt(&mut self, id: StmtId) -> Built<()> {
        if self.ended() {
            // What follows a `return` or a `break` can never run. It gets a
            // block of its own, which nothing jumps to.
            let unreachable = self
                .context
                .append_basic_block(self.function(), "unreachable");
            self.builder.position_at_end(unreachable);
        }
        match self.tree.stmt(id) {
            Stmt::Error | Stmt::Empty => {}
            Stmt::Expr(expr) => self.discard(*expr)?,
            Stmt::Block(stmts) => {
                self.enter();
                for &stmt in stmts {
                    self.stmt(stmt)?;
                }
                self.leave()?;
            }
            Stmt::Item(item) => {
                let ItemKind::Variable { declarators, .. } = &item.kind else {
                    unreachable!("the checker accepts only variables inside a function");
                };
                for declarator in declarators {
                    self.declarator(declarator)?;
                }
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => self.if_statement(*condition, *then, *otherwise)?,
            Stmt::While { condition, body } => {
                self.loop_statement(Some(*condition), None, *body, true)?;
            }
            Stmt::DoWhile { body, condition } => {
                self.loop_statement(Some(*condition), None, *body, false)?;
            }
            Stmt::For {
                init,
                condition,
                step,
                body,
            } => {
                self.enter();
                if let Some(init) = init {
                    self.stmt(*init)?;
                }
                self.loop_statement(*condition, *step, *body, true)?;
                self.leave()?;
            }
            Stmt::Return(value) => {
                let mut moved = None;
                let value = match value {
                    Some(value) if self.returns_a_variable(*value) => {
                        let (place, declared) = self.variable_place(*value);
                        moved = Some(place);
                        let llvm = self.llvm_type(declared);
                        let held = self.builder.build_load(llvm, place, "returned")?;
                        let ty = self.types.of(*value);
                        let own = self.narrowed(held, declared, ty)?;
                        Some(self.widen(own, ty, self.types.used_as(*value))?)
                    }
                    Some(value) => self.expr(*value)?,
                    None => None,
                };
                self.release_scopes(0, moved)?;
                match value {
                    Some(value) => self.builder.build_return(Some(&value))?,
                    None => self.builder.build_return(None)?,
                };
            }
            Stmt::Break => {
                let Loop { end, depth, .. } = *self.innermost_loop();
                self.release_scopes_from(depth)?;
                self.builder.build_unconditional_branch(end)?;
            }
            Stmt::Continue => {
                let Loop { next, depth, .. } = *self.innermost_loop();
                self.release_scopes_from(depth)?;
                self.builder.build_unconditional_branch(next)?;
            }
            Stmt::Unsafe(_)
            | Stmt::ForOf { .. }
            | Stmt::Switch { .. }
            | Stmt::Import(_)
            | Stmt::ExportList { .. } => {
                unreachable!("the checker reports this statement as not built")
            }
        }
        Ok(())
    }

    fn innermost_loop(&self) -> &Loop<'ctx> {
        let innermost = self.loops.last();
        innermost.expect("the checker accepts `break` and `continue` only in a loop")
    }

    /// Whether a `return` gives the object a variable of the function
    /// holds. The object then moves to the caller, and the variable does
    /// not let go of it.
    // ownership #2
    fn returns_a_variable(&self, value: ExprId) -> bool {
        let holds_object = match self.types.of(value) {
            Type::Object(_) => true,
            Type::Optional(optional) => matches!(self.types.inner(optional), Type::Object(_)),
            _ => false,
        };
        holds_object && matches!(self.tree.expr(value), Expr::Name(_))
    }

    /// Writes a statement that is the whole of a branch or of a loop's
    /// body, where a variable it declares ends with it.
    fn scoped(&mut self, stmt: StmtId) -> Built<()> {
        self.enter();
        self.stmt(stmt)?;
        self.leave()
    }

    fn declarator(&mut self, declarator: &Declarator) -> Built<()> {
        let variable = self.names.binding(declarator.pattern);
        let variable = variable.expect("the checker accepts only named variables");
        let init = declarator
            .init
            .expect("the checker accepts only variables with a value");
        let value = self
            .expr(init)?
            .expect("the checker accepts only a value here");
        let ty = self.types.variable(variable);
        let place = self.room(ty)?;
        self.builder.build_store(place, value)?;
        self.variables.insert(variable, place);
        self.own(place, ty);
        Ok(())
    }

    fn if_statement(
        &mut self,
        condition: ExprId,
        then: StmtId,
        otherwise: Option<StmtId>,
    ) -> Built<()> {
        let function = self.function();
        let then_block = self.context.append_basic_block(function, "then");
        let else_block = otherwise.map(|_| self.context.append_basic_block(function, "else"));
        let after = self.context.append_basic_block(function, "after");

        let condition = self.boolean(condition)?;
        self.builder.build_conditional_branch(
            condition,
            then_block,
            else_block.unwrap_or(after),
        )?;
        for (block, stmt) in [(Some(then_block), Some(then)), (else_block, otherwise)] {
            let (Some(block), Some(stmt)) = (block, stmt) else {
                continue;
            };
            self.builder.position_at_end(block);
            self.scoped(stmt)?;
            if !self.ended() {
                self.builder.build_unconditional_branch(after)?;
            }
        }
        self.builder.position_at_end(after);
        Ok(())
    }

    /// Writes any of the loops. `test_first` is false for `do...while`,
    /// whose body runs once before the condition is looked at.
    fn loop_statement(
        &mut self,
        condition: Option<ExprId>,
        step: Option<ExprId>,
        body: StmtId,
        test_first: bool,
    ) -> Built<()> {
        let function = self.function();
        let test_block = self.context.append_basic_block(function, "test");
        let body_block = self.context.append_basic_block(function, "body");
        let step_block = self.context.append_basic_block(function, "step");
        let end = self.context.append_basic_block(function, "end");

        let first = if test_first { test_block } else { body_block };
        self.builder.build_unconditional_branch(first)?;

        self.builder.position_at_end(test_block);
        match condition {
            Some(condition) => {
                let condition = self.boolean(condition)?;
                self.builder
                    .build_conditional_branch(condition, body_block, end)?;
            }
            None => {
                self.builder.build_unconditional_branch(body_block)?;
            }
        }

        self.builder.position_at_end(body_block);
        self.loops.push(Loop {
            next: step_block,
            end,
            depth: self.scopes.len(),
        });
        self.scoped(body)?;
        self.loops.pop();
        if !self.ended() {
            self.builder.build_unconditional_branch(step_block)?;
        }

        self.builder.position_at_end(step_block);
        if let Some(step) = step {
            self.discard(step)?;
        }
        self.builder.build_unconditional_branch(test_block)?;

        self.builder.position_at_end(end);
        Ok(())
    }
}
